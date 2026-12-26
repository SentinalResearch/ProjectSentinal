#!/usr/bin/env python3
"""Fuse the deterministic rules (`watcher`) with the model, per Event type.

The rules are exact when they fire (metric values, servers, checkpoints,
questions, test counts) but miss most formats; the model reads most formats
but misreads some numbers ("[100%]" as 100 passed). So, per Event type:

- tests_summary: passed/failed from the rules, skipped from the model
  (the rules do not count skipped tests);
- metric_reported: one per name, the rules' value wins;
- server_started, waiting_for_input: the rules' call if they have one;
- checkpoint_created: both, once per path;
- warning_detected: the larger count, the rules' summaries first;
- every model metric first takes the known label printed right before its
  value (`canon.relabel_metrics`): the model reads `reward 17.11` as loss;
  likewise a progress unit printed next to `current/total` (`第 1/5 轮`);
- progress_updated, error_detected, propose_recipe: the model only. On dev the
  rules' progress and errors added 6 and 15 false Events and nothing right
  when the model had none (loading bars; lines that merely say "error").

    python3 eval/fusion.py eval/data/dev.jsonl rules.jsonl model.jsonl > fused.jsonl
"""

from __future__ import annotations

import json
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

from canon import relabel_metrics, relabel_progress  # noqa: E402

Call = dict[str, Any]


def _by_name(calls: list[Call]) -> dict[str, list[Call]]:
    grouped: dict[str, list[Call]] = defaultdict(list)
    for call in calls:
        grouped[call["name"]].append(call)
    return grouped


def _tests(rules: list[Call], model: list[Call]) -> list[Call]:
    if not rules:
        return model
    if not model:
        return rules
    args = dict(rules[0]["args"])
    args["skipped"] = model[0]["args"].get("skipped", args.get("skipped", 0))
    return [{"name": "tests_summary", "args": args}]


def _metrics(rules: list[Call], model: list[Call]) -> list[Call]:
    chosen: dict[str, Call] = {}
    for call in model + rules:  # rules last: their value wins
        chosen[call["args"].get("name")] = call
    return list(chosen.values())


def _checkpoints(rules: list[Call], model: list[Call]) -> list[Call]:
    seen, out = set(), []
    for call in rules + model:
        path = call["args"].get("path")
        if path not in seen:
            seen.add(path)
            out.append(call)
    return out


def _warnings(rules: list[Call], model: list[Call]) -> list[Call]:
    return rules + model[len(rules):]


def fuse(rules: list[Call], model: list[Call], screen: str | None = None) -> list[Call]:
    if screen:
        model = relabel_progress(relabel_metrics(model, screen), screen)
    r, m = _by_name(rules), _by_name(model)
    out: list[Call] = []
    for name in list(dict.fromkeys([c["name"] for c in model] + [c["name"] for c in rules])):
        rs, ms = r.get(name, []), m.get(name, [])
        if name == "tests_summary":
            out += _tests(rs, ms)
        elif name == "metric_reported":
            out += _metrics(rs, ms)
        elif name in ("server_started", "waiting_for_input"):
            out += rs or ms
        elif name == "checkpoint_created":
            out += _checkpoints(rs, ms)
        elif name == "warning_detected":
            out += _warnings(rs, ms)
        else:
            out += ms
    return out


def _read(path: str) -> dict[str, dict[str, Any]]:
    return {row["id"]: row for row in (json.loads(line) for line in open(path, encoding="utf-8") if line.strip())}


def main(argv: list[str]) -> int:
    if len(argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    dataset, rules, model = (_read(p) for p in argv[1:])
    for record_id in dataset:
        r, m = rules.get(record_id, {}), model.get(record_id, {})
        screen = dataset[record_id].get("input", {}).get("screen")
        calls = fuse(r.get("calls", []), m.get("calls", []), screen)
        print(json.dumps({"id": record_id, "calls": calls, "latency_ms": m.get("latency_ms")}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
