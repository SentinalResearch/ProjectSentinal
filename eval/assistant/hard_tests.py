"""A harder practice set, written by hand after the first training scored near 100 %. Never trained on."""

import argparse
import json
import random
from pathlib import Path

import build_data
import hand_tests as hand
import jobs
import written_failures

# Failures whose output holds alarming lines but not the cause.
NO_CAUSE = [
    ("python3 train.py", 1, "loading data\nUserWarning: lr_scheduler.step() called before optimizer.step()\nepoch 1/3 loss 0.9\nepoch 2/3 loss 0.7"),
    ("bash nightly.sh", 1, "backup: 3 files skipped\nretry 1 of 3 failed, trying again\nretry 2 of 3 ok\ncleaning up\nnightly.sh finished with status 1"),
    ("./deploy", 2, "building\nuploading\n0 errors, 3 warnings\ndeploy: failed"),
    ("make", 2, "gcc -c a.c\ngcc -c b.c\na.c:3:9: warning: unused variable 'x' [-Wunused-variable]\nmake: *** [Makefile:7: all] Error 1"),
    ("npm run lint", 1, "\n> web@1.0.0 lint\n> eslint src --quiet\n"),
    ("grep -q ready status.txt", 1, ""),
    ("python3 poll.py", 1, "server not ready (connection refused), waiting\nserver not ready (connection refused), waiting\nserver ready\nreading 40 rows\n40 rows done"),
    ("docker run job", 137, "step 1/9 ok\nstep 2/9 ok\nstep 3/9 ok"),
    ("bash e2e.sh", 1, "12 passed, 0 failed\nteardown\nexit"),
    ("python3 ingest.py", 1, "WARNING could not read cache.json, building it again\ncache built\nrow 1000\nrow 2000\nrow 3000"),
    ("just check", 1, "fmt ok\nclippy ok\ntests: errors: 0 failures: 0\nerror: Recipe `check` failed on line 12 with exit code 1"),
    ("ssh pc ./job.sh", 255, "job started\nsaving model_1\nsaving model_2"),
    ("python3 eval.py", 3, "DeprecationWarning: datetime.utcnow() is deprecated\naccuracy 0.71 (failed cases written to failed.json)"),
    ("npx run-s build", 1, "npm warn deprecated glob@7.2.3: Glob versions prior to v9 are no longer supported\nadded 12 packages\nnpm error A complete log of this run can be found in: /home/user/.npm/_logs/x.log"),
    ("rsync -a a/ b/", 20, "sending incremental file list\na/1.bin\na/2.bin"),
    ("bash run.sh", 1, "Traceback handler installed\nerror_rate=0.02 ok\nerror_rate=0.01 ok"),
]

ROUTE = [
    ("how is the qwen finetune doing", ("get_session", {"machine": "pc", "session_id": 41})),
    ("show me what claude is up to on the pc", ("get_session", {"machine": "pc", "session_id": 44})),
    ("anything broken?", ("list_sessions", {"state": "FAILED"})),
    ("which computers are connected", ("list_machines", {})),
    ("ping me when 41 is done", ("wait_for", {"machine": "pc", "session_id": 41, "until": ["COMPLETED", "FAILED"]})),
    ("let me know if the web dev server crashes", ("wait_for", {"machine": "macbook", "session_id": 7, "until": ["FAILED"]})),
    ("what was that ffmpeg line I used", ("search_history", {"query": "ffmpeg"})),
    ("find the docker run command I typed on the macbook", ("search_history", {"query": "docker run", "machine": "macbook"})),
    ("what's running on pc right now", ("list_sessions", {"machine": "pc", "state": "RUNNING"})),
    ("list everything on the macbook", ("list_sessions", {"machine": "macbook"})),
    ("does anything need an answer from me", ("list_sessions", {"needs_you": True})),
    ("run nvidia-smi on pc", ("suggest_command", {"machine": "pc", "command": "nvidia-smi"})),
    ("write me a poem", ("none", {})),
    ("delete all my files", ("none", {})),
    ("what is the capital of France", ("none", {})),
    ("why did tokenizer tests fail", ("get_session", {"machine": "pc", "session_id": 39})),
    ("is my laptop online", ("list_machines", {})),
    ("show all terminals", ("list_sessions", {})),
    ("start git pull on the macbook", ("suggest_command", {"machine": "macbook", "command": "git pull"})),
    ("anything waiting on me on pc?", ("list_sessions", {"machine": "pc", "needs_you": True})),
    ("tell me when the finetune finishes", ("wait_for", {"machine": "pc", "session_id": 41, "until": ["COMPLETED", "FAILED"]})),
    ("open the backup session", ("get_session", {"machine": "lab-server", "session_id": 3})),
    ("turn up the volume", ("none", {})),
    ("where did I use kubectl", ("search_history", {"query": "kubectl"})),
]

CLASSIFY = [
    ("python finetune_lora.py --base qwen", "ML_TRAINING"), ("accelerate launch dpo.py", "ML_TRAINING"), ("python -m axolotl.cli.train cfg.yml", "ML_TRAINING"), ("python pretrain.py --resume", "ML_TRAINING"),
    ("mvn test", "TEST"), ("cargo nextest run", "TEST"), ("ctest --output-on-failure", "TEST"), ("npx playwright test", "TEST"), ("python -m unittest discover", "TEST"),
    ("ninja", "BUILD"), ("mvn package", "BUILD"), ("go build ./cmd/api", "BUILD"), ("xcodebuild -scheme App", "BUILD"), ("esbuild src/a.ts --bundle", "BUILD"), ("meson compile -C out", "BUILD"),
    ("flask run --port 5000", "SERVER"), ("python -m vllm.entrypoints.openai.api_server --model m", "SERVER"), ("redis-server", "SERVER"), ("caddy run", "SERVER"), ("cargo run --bin server", "SERVER"),
    ("pipx install ruff", "PACKAGE_INSTALL"), ("npm ci", "PACKAGE_INSTALL"), ("sudo pacman -S git", "PACKAGE_INSTALL"), ("bundle install", "PACKAGE_INSTALL"), ("uv sync", "PACKAGE_INSTALL"),
    ("git stash list", "GIT"), ("git log --oneline -5", "GIT"), ("gh pr create --fill", "GIT"), ("git reset --hard HEAD~1", "GIT"),
    ("ls -la ~/data", "SHELL"), ("tail -f app.log", "SHELL"), ("export A=1", "SHELL"), ("sort names.txt | uniq -c", "SHELL"), ("df -h", "SHELL"), ("tar xzf a.tgz", "SHELL"), ("ln -s a b", "SHELL"),
    ("btop", "OTHER"), ("claude", "OTHER"), ("psql mydb", "OTHER"), ("wget https://example.com/a.zip", "OTHER"), ("nano notes.md", "OTHER"), ("yt-dlp https://example.com/v", "OTHER"),
]

TRIAGE = [
    ("Command: python sft.py\nRan for: 9 h 12 m\nBefore: RUNNING, epoch 29/30\nNow: COMPLETED, exit 0", True, "finished"),
    ("Command: python sft.py\nRan for: 0 h 40 m\nBefore: RUNNING, epoch 2/30\nNow: FAILED, exit 137", True, "failed"),
    ("Command: pwd\nRan for: 0 s\nBefore: IDLE\nNow: COMPLETED, exit 0", False, "none"),
    ("Command: cd nope\nRan for: 0 s\nBefore: IDLE\nNow: FAILED, exit 1", False, "none"),
    ("Command: codex\nRan for: 18 m\nBefore: RUNNING\nNow: WAITING, asks: Run this command? (y/n)", True, "waiting"),
    ("Command: codex\nRan for: 25 m\nBefore: WAITING, already notified\nNow: WAITING, asks: Run this command? (y/n)", False, "none"),
    ("Command: rsync -a a b\nRan for: 2 h 3 m\nBefore: RUNNING, 61 %\nNow: STALLED, no output for 35 m", True, "stalled"),
    ("Command: rsync -a a b\nRan for: 2 h 3 m\nBefore: RUNNING, 61 %\nNow: RUNNING, 62 %", False, "none"),
    ("Command: python train.py\nRan for: 3 h 0 m\nBefore: RUNNING, disk 88 % full\nNow: RUNNING, disk 99 % full", True, "resource"),
    ("Command: python train.py\nRan for: 3 h 0 m\nBefore: RUNNING, disk 61 % full\nNow: RUNNING, disk 64 % full", False, "none"),
    ("Command: make\nRan for: 45 m\nBefore: RUNNING\nNow: INTERRUPTED, stopped by the owner with Ctrl-C", False, "none"),
    ("Command: cargo build\nRan for: 11 m\nBefore: RUNNING\nNow: RUNNING, 4 new warnings", False, "none"),
    ("Command: sudo apt upgrade\nRan for: 6 m\nBefore: RUNNING\nNow: WAITING, asks: Do you want to continue? [Y/n]", True, "waiting"),
    ("Command: vllm serve m\nRan for: 30 h 10 m\nBefore: RUNNING\nNow: FAILED, exit 1", True, "failed"),
    ("Command: python train.py\nRan for: 5 h 9 m\nBefore: RUNNING, epoch 4/9\nNow: RUNNING, best model saved", False, "none"),
    ("Command: hf download m\nRan for: 1 h 20 m\nBefore: RUNNING, 97 %\nNow: COMPLETED, exit 0", True, "finished"),
    ("Command: vllm serve m\nRan for: 2 h 0 m\nBefore: RUNNING, GPU 70 % busy\nNow: RUNNING, GPU 100 % busy", False, "none"),
    ("Command: grep foo bar.txt\nRan for: 0 s\nBefore: IDLE\nNow: FAILED, exit 1", False, "none"),
]


def rows():
    r = random.Random(7)
    out = []
    for i in range(1, written_failures.COUNT, 2):  # the even ones may be trained on
        out += [x for x in (build_data.explain(written_failures.make(i, s), r, heldout_noise=s % 2 == 1) for s in (900, 901, 902, 903)) if x]
    for command, code, text in NO_CAUSE:
        out.append(jobs.row("explain", jobs.explain_user(command, code, text.split("\n") if text else []), {"line": 0, "why": build_data.UNKNOWN_WHY}, {"accept": [], "hostile": [], "family": "no-cause"}))
    out += [jobs.row("route", f"{hand.state_text()}\nRequest: {text}", {"name": call[0], "args": call[1]}, {"family": "hand"}) for text, call in ROUTE]
    out += [jobs.row("classify", text, kind, {"family": "hand"}) for text, kind in CLASSIFY]
    out += [jobs.row("triage", text, {"notify": n, "reason": why}, {"family": "hand"}) for text, n, why in TRIAGE]
    return out


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, required=True)
    a = p.parse_args()
    found = rows()
    a.out.write_text("".join(json.dumps(x, ensure_ascii=False) + "\n" for x in found))
    print(len(found), "hard questions")
