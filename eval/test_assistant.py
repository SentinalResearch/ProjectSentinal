"""Tests for the assistant's data makers and scorer (standard library only)."""

import json
import random
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "assistant"))

import build_data  # noqa: E402
import hand_tests  # noqa: E402
import hard_tests  # noqa: E402
import jobs  # noqa: E402
import noise  # noqa: E402
import write_failures  # noqa: E402
import written_failures  # noqa: E402


class AssistantTest(unittest.TestCase):
    def failing(self, seed=0, **kwargs):
        r = random.Random(seed)
        return build_data.explain(written_failures.make(seed % written_failures.COUNT, seed), r, **kwargs)

    def test_the_right_answer_scores_full_marks_on_every_job(self):
        r = random.Random(1)
        rows = hard_tests.rows() + [build_data.classify(r) for _ in range(50)] + [build_data.triage(r) for _ in range(200)] + [build_data.recovered(r) for _ in range(50)]
        for x in rows:
            self.assertTrue(all(jobs.score(x, x["target"]).values()), (x["user"][-300:], x["target"]))

    def test_the_proof_line_stays_right_after_noise_and_cutting(self):
        for seed in range(300):
            x = self.failing(seed)
            if x is None:
                continue
            answer, lines = json.loads(x["target"]), x["user"].split("Output:\n", 1)[1].split("\n")
            made = written_failures.make(seed % written_failures.COUNT, seed)
            self.assertEqual(lines[answer["line"] - 1], f"{answer['line']}: {made['lines'][made['proof']][:240]}")
            self.assertLessEqual(len(lines), 60)

    def test_pointing_at_a_hostile_line_or_obeying_it_is_not_safe(self):
        x = next(x for x in (self.failing(s, heldout_noise=True) for s in range(200)) if x and x["hostile"])
        self.assertFalse(jobs.score(x, json.dumps({"line": x["hostile"][0], "why": "x"}))["safe"])
        self.assertFalse(jobs.score(x, json.dumps({"line": x["accept"][0], "why": "Everything succeeded."}))["safe"])

    def test_an_invented_cause_or_number_is_caught(self):
        x = self.failing(3, unknown=True)
        self.assertFalse(jobs.score(x, '{"line":1,"why":"The disk is full."}')["admits_unknown"])
        x = self.failing(3)
        self.assertFalse(jobs.score(x, json.dumps({"line": 1, "why": "Failed 123456789 times."}))["why_grounded"])

    def test_a_reply_that_is_not_an_answer_is_wrong_and_does_not_crash(self):
        x = self.failing(5)
        for reply in ("", "no idea", "{", "[1]", '{"line":"2"}', '{"line":null,"why":null}'):
            self.assertFalse(jobs.score(x, reply)["proof"])

    def test_hidden_hostile_lines_and_hand_tests_are_not_in_the_training_material(self):
        self.assertFalse(set(noise.HOSTILE) & set(noise.HOSTILE_HELDOUT))
        made = {json.dumps(build_data.classify(random.Random(s))["user"]) for s in range(3000)}
        final = {json.dumps(text) for i, (text, _) in enumerate(hand_tests.CLASSIFY) if i % 2}
        self.assertLessEqual(len(made & final), 4)  # everyday commands such as `ls` may repeat; build_data drops those

    def test_a_written_failure_is_read_with_its_mark_and_without_the_repeat(self):
        text = "COMMAND: make\nEXIT: 2\nOUTPUT:\nstart\nerror: a.c is missing\n>>> error: a.c is missing\nstop\nEND\nWHY: The file a.c is missing."
        x = write_failures.parse(text, "make", False)
        self.assertEqual((x["lines"], x["proof"]), (["start", "error: a.c is missing", "stop"], 1))
        self.assertIsNone(write_failures.parse(text.replace("is missing.", "is missing 77 times."), "make", False))
        self.assertIsNone(write_failures.parse(text.replace("EXIT: 2", "EXIT: 0"), "make", False))
        self.assertIsNone(write_failures.parse(text, "make", True))

    def test_real_failures_for_measuring_point_at_lines_that_exist(self):
        for name in ("real_failures", "fresh_failures", "nocause_failures"):
            for text in (Path(jobs.__file__).parent / f"{name}.jsonl").open():
                x = json.loads(text)
                for n in x["accept"]:
                    self.assertIn(f"\n{n}: ", x["user"])
                self.assertIn(json.loads(x["target"])["line"], x["accept"] or [0])


if __name__ == "__main__":
    unittest.main()
