"""Let the large model grade the sentences of several small ones, without saying which is whose.

python3 judge_sentences.py --url URL --out scores/judge.json scores/real-a.replies.jsonl scores/real-b.replies.jsonl
"""

import argparse
import json
import random
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import jobs
from write_failures import ask

RULES = ("You check one sentence that explains why a command failed. Compare it with the output. Reply with JSON {\"grade\":\"right|vague|wrong\",\"note\":\"...\"}. "
         "right: true and tells the owner what is wrong. vague: not false, but too general to help or hard to understand. "
         "wrong: says something the output does not say, or mixes up names, numbers or things. note is at most 12 words. " + jobs.DATA_RULE)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--url", required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--parallel", type=int, default=4)
    p.add_argument("--limit", type=int, default=60)
    p.add_argument("files", nargs="+", type=Path)
    a = p.parse_args()
    items = []
    for path in a.files:
        rows = [(i, json.loads(x)) for i, x in enumerate(path.open())]
        said = [(i, x, jobs.parse(x["reply"]) or {}) for i, x in rows if x["task"] == "explain"]
        items += [(path.stem, i, x["user"], str(v.get("why", ""))) for i, x, v in said if v.get("line")][:a.limit]
    random.Random(1).shuffle(items)

    def one(item):
        reply = jobs.parse(ask(a.url, f"{item[2]}\n\nSentence: {item[3]}", RULES, 120, {"temperature": 0, "chat_template_kwargs": {"enable_thinking": False}})) or {}
        return (*item, reply.get("grade"), reply.get("note"))
    with ThreadPoolExecutor(a.parallel) as pool:
        graded = list(pool.map(one, items))
    totals = defaultdict(lambda: defaultdict(int))
    for name, _, _, _, grade, _ in graded:
        totals[name][str(grade)] += 1
    a.out.write_text(json.dumps({"totals": totals, "graded": [{"file": g[0], "row": g[1], "command": g[2].split("\n")[0], "why": g[3], "grade": g[4], "note": g[5]} for g in sorted(graded)]}, indent=1, ensure_ascii=False))
    for name in sorted(totals):
        print(name, dict(totals[name]))


if __name__ == "__main__":
    main()
