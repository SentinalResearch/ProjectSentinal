"""Run the failing programs for real and keep what they printed (JSONL)."""

import argparse
import json
import os
import re
import shutil
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import failures

ENV = {"RUSTUP_HOME": os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup")), "PATH": os.environ["PATH"], "HOME": tempfile.gettempdir(), "LANG": "C.UTF-8", "GOCACHE": tempfile.gettempdir() + "/sentinal-gocache",
       "GOFLAGS": "-mod=mod", "GO111MODULE": "off", "PYTHONDONTWRITEBYTECODE": "1", "TERM": "dumb"}


def run_one(name, seed):
    folder = Path(tempfile.mkdtemp(prefix="sfail-"))
    try:
        command, proof, why, extra = failures.make(name, seed, folder)
        try:
            done = subprocess.run(["bash", "-c", command], cwd=folder, env=ENV, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, timeout=40, text=True, errors="replace")
        except subprocess.TimeoutExpired:
            return None
        text = done.stdout.replace(str(folder), "/home/user/work").replace("/private/home/user", "/home/user")
        lines = [line[:300] for line in text.splitlines()][-80:]
        hits = [i for i, line in enumerate(lines) if re.search(proof, line)]
        if done.returncode == 0 or not hits:
            return {"family": name, "bad": True, "code": done.returncode, "lines": lines[:6]}
        also = [i for i, line in enumerate(lines) if any(re.search(e, line) for e in extra)] + hits
        return {"family": name, "tool": failures.FAMILIES[name][0], "heldout": name in failures.HELDOUT, "seed": seed, "command": command[:300].replace("torchpy", "python"),
                "code": done.returncode, "lines": lines, "proof": hits[0], "accept": sorted(set(also)), "why": why}
    finally:
        subprocess.run(["chmod", "-R", "u+rwx", str(folder)], check=False)
        shutil.rmtree(folder, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--each", type=int, default=40)
    parser.add_argument("--workers", type=int, default=6)
    parser.add_argument("--only", default="", help="only families starting with this")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    names = [n for n, (tool, _) in failures.FAMILIES.items() if shutil.which(tool) and n.startswith(args.only)]
    jobs = [(n, s) for n in names for s in range(args.each)]
    good, bad = 0, {}
    with ThreadPoolExecutor(args.workers) as pool, args.output.open("w") as out:
        for i, row in enumerate(pool.map(lambda job: run_one(*job), jobs), 1):
            if row and not row.get("bad"):
                out.write(json.dumps(row) + "\n")
                good += 1
            elif row:
                bad.setdefault(row["family"], (row["code"], row["lines"]))
            if i % 100 == 0 or i == len(jobs):
                print(f"::sentinal progress current={i} total={len(jobs)} unit=failure", flush=True)
    print(f"kept {good} of {len(jobs)} from {len(names)} families")
    for name, detail in bad.items():
        print("NO PROOF", name, detail)


if __name__ == "__main__":
    main()
