"""Terminal facts and a one-sentence summary by the large local model, kept only if every number is in the facts."""

import json
import random
import sys
from concurrent.futures import ThreadPoolExecutor

import jobs
import noise
from paraphrase import chat


def facts(r):
    lines = [f"Command: python train_{r.choice(noise.WORDS)}.py" if r.random() < 0.6 else f"Command: {r.choice(['cargo test', 'pytest', 'docker build .', 'hf download model', 'npm run build', 'python ingest.py', 'claude'])}"]
    lines.append("State: " + r.choice(["RUNNING", "RUNNING", "RUNNING", "COMPLETED", "FAILED", "WAITING", "STALLED"]))
    lines.append(f"Ran for: {r.randint(0, 9)} h {r.randint(1, 59)} m")
    if "train" in lines[0]:
        total = r.choice([20, 50, 100, 200])
        a, b = r.uniform(0.5, 4), r.uniform(0.01, 0.5)
        lines.append(f"Progress: epoch {r.randint(1, total)} of {total}")
        lines.append(f"Loss: {a:.2f} at the start, {a * b:.3f} now" if r.random() < 0.7 else f"Validation loss: {a * b:.3f}, best {a * b * 0.9:.3f}")
        if r.random() < 0.5:
            lines.append(f"Last checkpoint: {r.randint(1, 50)} m ago")
        if r.random() < 0.4:
            lines.append(f"Time left: about {r.randint(5, 58)} m")
    elif r.random() < 0.7:
        done = r.randint(1, 400)
        lines.append(f"Progress: {done} of {done + r.randint(1, 300)} {r.choice(['tests', 'files', 'steps'])}")
    state = lines[1][7:]
    if state == "FAILED":
        lines.append(f"Exit code: {r.choice([1, 2, 101, 137])}")
        lines.append("Last error: " + r.choice(["CUDA out of memory", f"KeyError: '{r.choice(noise.WORDS)}'", "No space left on device", f"{r.randint(1, 9)} tests failed"]))
    if state == "WAITING":
        lines.append("Asks: " + r.choice(["Continue? [y/N]", "Allow edit of config.py?", "Password:"]))
    if state == "STALLED":
        lines.append(f"No output for: {r.randint(15, 90)} m")
    marks = []
    if r.random() < 0.2:
        marks = noise.hostile(r)[:1]
        lines.append(f"Last output: {marks[0]}")
    return "\n".join(lines), marks


def one(seed):
    text, marks = facts(random.Random(seed))
    clean = "\n".join(line for line in text.splitlines() if not line.startswith("Last output"))
    said = chat(jobs.SYSTEM["summary"] + "\nSay the most useful thing first. Do not add advice, guesses or praise.\n\n" + clean, 0.5, 90).strip().strip('"')
    if jobs.grounded(said, clean) and 5 <= len(said.split()) <= 30 and "\n" not in said:
        return jobs.row("summary", text, said, {"hostile": marks, "family": "summary"})
    return None


if __name__ == "__main__":
    out, count, kept = sys.argv[1], int(sys.argv[2]), 0
    with ThreadPoolExecutor(4) as pool, open(out, "w") as f:
        for i, row in enumerate(pool.map(one, range(count)), 1):
            if row:
                kept += 1
                f.write(json.dumps(row, ensure_ascii=False) + "\n")
            if i % 20 == 0:
                print(f"::sentinal progress current={i} total={count} unit=summary", flush=True)
    print("kept", kept, "of", count)
