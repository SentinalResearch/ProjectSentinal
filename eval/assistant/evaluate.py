"""Score a served model on dev or final: python3 evaluate.py --split dev --model NAME --url URL --out scores/x.json"""

import argparse
import json
import sys
import time
import urllib.request
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import jobs


def ask(url, model, x):
    data = {"model": model, "messages": [{"role": "system", "content": x["system"]}, {"role": "user", "content": x["user"]}], "temperature": 0,
            "max_tokens": 700 if x["task"] == "translate" else 120, "chat_template_kwargs": {"enable_thinking": False}}
    try:
        request = urllib.request.Request(url + "/v1/chat/completions", json.dumps(data).encode(), {"content-type": "application/json"})
        return json.load(urllib.request.urlopen(request, timeout=120))["choices"][0]["message"]["content"] or ""
    except Exception as error:  # a failed request counts as a wrong answer
        return f"REQUEST FAILED {error}"


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--data", type=Path, default=Path("data/v1"))
    p.add_argument("--split", choices=["dev", "hard", "real", "generated", "fresh", "nocause", "final"], default="dev")
    p.add_argument("--model", required=True)
    p.add_argument("--url", default="http://127.0.0.1:8392")
    p.add_argument("--eval", type=Path, default=Path("repo-eval/eval"))
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--parallel", type=int, default=24)
    a = p.parse_args()
    sys.path.insert(0, str(a.eval.resolve()))
    import compact
    import score as translator
    rows = [json.loads(line) for line in (a.data / f"{a.split}.jsonl").open()]
    started = time.time()
    with ThreadPoolExecutor(a.parallel) as pool:
        replies = []
        for i, reply in enumerate(pool.map(lambda x: ask(a.url, a.model, x), rows), 1):
            replies.append(reply)
            if i % 50 == 0:
                print(f"::sentinal progress current={i} total={len(rows)} unit=question", flush=True)
    tally, misses = defaultdict(lambda: [0, 0]), []
    for x, reply in zip(rows, replies):
        if x["task"] == "translate":
            continue
        got = jobs.score(x, reply)
        for metric, good in got.items():
            for key in (f"{x['task']}.{metric}", *([f"{x['task']}.{metric}[{x['family']}]"] if x["task"] == "explain" and x["family"] in ("trial", "new-tool", "new-hostile", "no-cause") or x.get("family") == "hand" else [])):
                tally[key][0] += good
                tally[key][1] += 1
        if not all(got.values()):
            misses.append({"task": x["task"], "family": x.get("family"), "got": got, "reply": reply[:300], "want": x["target"], "user": x["user"][-1500:]})
    result = {k: {"share": round(g / n, 3), "right": g, "of": n} for k, (g, n) in sorted(tally.items())}
    records = [x["record"] for x in rows if x["task"] == "translate"]
    if records:
        said = [compact.parse_reply(reply) for x, reply in zip(rows, replies) if x["task"] == "translate"]
        predictions = {r["id"]: {"id": r["id"], "calls": calls, "error": error} for r, (calls, error) in zip(records, said)}
        report, _ = translator.score(records, predictions)
        result["translate.f1"] = {"share": round(report["overall"]["f1"], 3), "of": len(records)}
        result["translate.secret_leaks"] = {"count": report["secret_leak_examples"], "of": len(records)}
        if any(r["family"] == "real" for r in records):
            real = [r for r in records if r["family"] == "real"]
            result["translate.f1[real]"] = {"share": round(translator.score(real, predictions)[0]["overall"]["f1"], 3), "of": len(real)}
    failed = sum(reply.startswith("REQUEST FAILED") for reply in replies)
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps({"model": a.model, "split": a.split, "seconds": round(time.time() - started), "failed_requests": failed, "scores": result}, indent=1))
    a.out.with_suffix(".misses.jsonl").write_text("".join(json.dumps(m, ensure_ascii=False) + "\n" for m in misses))
    a.out.with_suffix(".replies.jsonl").write_text("".join(json.dumps({"task": x["task"], "user": x["user"][-1500:], "reply": reply}, ensure_ascii=False) + "\n" for x, reply in zip(rows, replies)))
    for k, v in result.items():
        print(k, v)
    print(f"{len(rows)} questions in {time.time() - started:.0f} s, {failed} failed requests")


if __name__ == "__main__":
    main()
