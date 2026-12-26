"""Follow the live Sessions on this Machine and propose Events for them (level 1).

Read-only: Sessions are listed and their saved output is read through the
daemon's owner API (`GET /api/v1/sessions`, `GET /api/v1/sessions/{id}/output`),
the same routes the web app uses. Nothing is typed, run, stored in Sentinal
or notified: proposals are printed (and optionally appended to a JSONL file).
Terminal output goes only to the configured model server.

The daemon's HTTP API does not carry a Session's command line, so the
Session's title (or its shell) stands in for the command.
"""

from __future__ import annotations

import json
import re
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen

PAGE_BYTES = 1 << 20
LIVE_STATES = {"RUNNING", "WAITING", "IDLE"}  # IDLE: a finished command's result is still on screen
TAIL_BYTES = 64 * 1024


def daemon_url(explicit: str | None, config: Path) -> str:
    """The daemon's HTTP address: an explicit URL, else `bind` from daemon.toml."""
    if explicit:
        return explicit.rstrip("/")
    match = re.search(r'^\s*bind\s*=\s*"([^"]+)"', config.read_text(encoding="utf-8"), re.MULTILINE)
    if not match:
        raise SystemExit(f"no bind address in {config}; pass --daemon http://HOST:PORT")
    return f"http://{match.group(1)}"


class DaemonReader:
    """The two read-only owner routes, with this Machine's token."""

    def __init__(self, base_url: str, token: str, timeout: float = 10.0, opener: Any = urlopen):
        self.base, self._token, self.timeout, self.opener = base_url, token, timeout, opener

    def _get(self, path: str):
        request = Request(self.base + path, headers={"Authorization": f"Bearer {self._token}"})
        with self.opener(request, timeout=self.timeout) as response:
            return response.headers, response.read()

    def sessions(self) -> list[dict[str, Any]]:
        body = json.loads(self._get("/api/v1/sessions")[1])
        payload = body.get("payload", body)
        return payload.get("sessions", []) if isinstance(payload, dict) else payload

    def output(self, session_id: int, offset: int, limit: int) -> tuple[bytes, int, bool]:
        headers, data = self._get(f"/api/v1/sessions/{session_id}/output?offset={offset}&limit={limit}")
        next_offset = int(headers.get("x-sentinal-output-next-offset", offset + len(data)))
        return data, next_offset, headers.get("x-sentinal-output-complete") == "true"


class LiveWatcher:
    """Polls live (running, waiting or idle) FULL Sessions; emits each new proposed Event once per Session."""

    def __init__(self, reader, translator, emit: Callable[[dict[str, Any]], None], tail_bytes: int = TAIL_BYTES,
                 clock: Callable[[], float] = time.time):
        self.reader, self.translator, self.emit, self.tail_bytes, self.clock = reader, translator, emit, tail_bytes, clock
        self.offsets: dict[int, int] = {}
        self.buffers: dict[int, bytes] = {}
        self.seen: dict[int, set[str]] = {}

    def _read_new(self, session_id: int) -> None:
        offset, buffer = self.offsets.get(session_id, 0), self.buffers.get(session_id, b"")
        while True:
            data, offset, complete = self.reader.output(session_id, offset, PAGE_BYTES)
            buffer = (buffer + data)[-self.tail_bytes:]
            if complete or not data:
                break
        self.offsets[session_id], self.buffers[session_id] = offset, buffer

    def poll_once(self) -> None:
        running = [s for s in self.reader.sessions() if s.get("state") in LIVE_STATES and s.get("capture") == "FULL"]
        live_ids = {s["id"] for s in running}
        for gone in set(self.buffers) - live_ids:
            self.offsets.pop(gone, None), self.buffers.pop(gone, None), self.seen.pop(gone, None)
        for session in running:
            sid = session["id"]
            self._read_new(sid)
            command = session.get("title") or session.get("shell") or ""
            proposal = self.translator.propose(str(sid), command, self.buffers[sid].decode("utf-8", errors="replace"))
            if proposal is None:
                continue
            seen = self.seen.setdefault(sid, set())
            for event in proposal.events:
                key = json.dumps(event, sort_keys=True)
                if key in seen:
                    continue
                seen.add(key)
                self.emit({"at": self.clock(), "session_id": sid, "title": command, "event": event,
                           "latency_ms": proposal.latency_ms, "rejected": len(proposal.rejected)})
            if proposal.error and not proposal.events:
                self.emit({"at": self.clock(), "session_id": sid, "title": command, "error": proposal.error,
                           "latency_ms": proposal.latency_ms, "rejected": len(proposal.rejected)})

    def run(self, interval: float, sleep: Callable[[float], None] = time.sleep,
            note: Callable[[str], None] = lambda text: print(text, flush=True)) -> None:
        """Poll until interrupted. A daemon that restarts is waited for, not fatal."""
        lost = False
        while True:
            try:
                self.poll_once()
                if lost:
                    note("The daemon answers again.")
                lost = False
            except OSError as error:  # URLError, refused, timeout
                if not lost:
                    note(f"The daemon does not answer ({error}); trying again every {interval:g} s.")
                lost = True
            sleep(interval)


def format_line(item: dict[str, Any]) -> str:
    stamp = time.strftime("%H:%M:%S", time.localtime(item["at"]))
    head = f"{stamp}  #{item['session_id']} {item['title'][:28]:<28}"
    if "event" not in item:
        return f"{head}  (model: {item['error']})"
    event = item["event"]
    args = " ".join(f"{k}={json.dumps(v, ensure_ascii=False)}" for k, v in event["args"].items())
    extra = f"  [{item['rejected']} rejected]" if item.get("rejected") else ""
    return f"{head}  {event['function']} {args}  ({item.get('latency_ms')} ms){extra}"
