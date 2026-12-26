"""Following live Sessions on a Machine: read-only, new Events only, running FULL Sessions only."""

import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "intelligence"))
sys.path.insert(0, str(ROOT / "intelligence" / "tests"))

from sentinal_intelligence import live  # noqa: E402
from sentinal_intelligence.translator import Translator  # noqa: E402
from test_translator import FakeModel  # noqa: E402


class FakeReader:
    """Stands in for the daemon: Sessions and their saved output, served by offset."""

    def __init__(self, sessions, outputs):
        self.list, self.outputs, self.requests = sessions, outputs, []

    def sessions(self):
        return self.list

    def output(self, session_id, offset, limit):
        self.requests.append((session_id, offset))
        data = self.outputs.get(session_id, b"")
        page = data[offset:offset + limit]
        return page, offset + len(page), offset + len(page) >= len(data)


def session(id_, title, state="RUNNING", capture="FULL"):
    return {"id": id_, "title": title, "shell": "/bin/zsh", "state": state, "capture": capture}


SUMMARY = {"name": "tests_summary", "args": {"passed": 2, "failed": 1, "skipped": 0}}


class LiveWatcherTest(unittest.TestCase):
    def setUp(self):
        self.model = FakeModel([SUMMARY])
        self.reader = FakeReader(
            [session(5, "pytest -q"), session(6, "done", state="COMPLETED"), session(7, "hooked", capture="COMMANDS"),
             session(8, "./cleanup.sh", state="WAITING"), session(9, "cargo build", state="IDLE")],
            {5: b"\x1b[31m1 failed\x1b[0m, 2 passed in 0.10s\n", 6: b"old", 7: b"none", 8: b"", 9: b""},
        )
        self.emitted = []
        self.watcher = live.LiveWatcher(self.reader, Translator(self.model, min_interval=0), self.emitted.append)

    def test_only_live_full_sessions_are_read_and_their_events_emitted(self):
        # A finished command leaves its Session IDLE with the result on screen; a question leaves it WAITING.
        self.watcher.poll_once()
        self.assertEqual({sid for sid, _ in self.reader.requests}, {5, 8, 9})
        self.assertEqual([(item["session_id"], item["event"]["function"]) for item in self.emitted], [(5, "tests_summary")])
        self.assertEqual(self.model.seen[0]["input"]["command"], "pytest -q")
        self.assertEqual(self.emitted[0]["event"]["source"], "INFERRED")

    def test_an_unchanged_screen_is_not_sent_again_and_an_event_is_reported_once(self):
        self.watcher.poll_once()
        self.watcher.poll_once()
        self.assertEqual(len(self.model.seen), 1)
        self.reader.outputs[5] += b"rerun: 1 failed, 2 passed in 0.12s\n"
        self.watcher.poll_once()
        self.assertEqual(len(self.model.seen), 2)
        self.assertEqual(len(self.emitted), 1)

    def test_reading_continues_from_the_last_offset(self):
        self.watcher.poll_once()
        self.reader.outputs[5] += b"more\n"
        self.watcher.poll_once()
        offsets = [offset for sid, offset in self.reader.requests if sid == 5]
        self.assertEqual(offsets[-1], len(b"\x1b[31m1 failed\x1b[0m, 2 passed in 0.10s\n"))

    def test_only_the_tail_of_a_long_output_is_kept(self):
        self.reader.outputs[5] = b"x" * 200_000 + b"\n1 failed, 2 passed in 0.10s\n"
        watcher = live.LiveWatcher(self.reader, Translator(self.model, min_interval=0), self.emitted.append, tail_bytes=1000)
        watcher.poll_once()
        self.assertLessEqual(len(watcher.buffers[5]), 1000)
        self.assertIn("2 passed", self.model.seen[-1]["input"]["screen"])

    def test_a_session_that_stops_running_is_forgotten(self):
        self.watcher.poll_once()
        self.reader.list[0]["state"] = "INTERRUPTED"
        self.watcher.poll_once()
        self.assertNotIn(5, self.watcher.buffers)

    def test_a_daemon_that_goes_away_is_waited_for(self):
        # Seen live: restarting the daemon ended the watcher with a traceback.
        polls, notes = [], []

        def poll():
            polls.append(1)
            if len(polls) < 3:
                raise ConnectionRefusedError("refused")

        def sleep(_seconds):
            if len(polls) >= 4:
                raise KeyboardInterrupt

        self.watcher.poll_once = poll
        with self.assertRaises(KeyboardInterrupt):
            self.watcher.run(1, sleep=sleep, note=notes.append)
        self.assertEqual(len(polls), 4)
        self.assertEqual(len(notes), 2)  # lost once, back once

    def test_a_line_names_the_session_and_never_the_screen(self):
        self.watcher.poll_once()
        line = live.format_line(self.emitted[0])
        self.assertIn("#5", line)
        self.assertIn("tests_summary", line)
        self.assertNotIn("\x1b", line)


class DaemonAddressTest(unittest.TestCase):
    def test_the_address_comes_from_the_daemon_config(self):
        with tempfile.TemporaryDirectory() as folder:
            config = Path(folder) / "daemon.toml"
            config.write_text('[daemon]\nbind = "100.64.0.7:7420"\n')
            self.assertEqual(live.daemon_url(None, config), "http://100.64.0.7:7420")
            self.assertEqual(live.daemon_url("http://127.0.0.1:9000/", config), "http://127.0.0.1:9000")


if __name__ == "__main__":
    unittest.main()
