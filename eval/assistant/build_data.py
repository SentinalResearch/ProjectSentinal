"""Build train, dev and final sets for every job. The final set is never trained on or tuned on."""

import argparse
import json
import random
import re
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import hand_tests as hand  # noqa: E402
import jobs  # noqa: E402
import noise  # noqa: E402
import written_failures  # noqa: E402

DEV_HELDOUT = {"py-group", "sh-jq", "sh-awk", "ruby"}
UNKNOWN_WHY = "The output does not say why."
GENERIC = ["error: command failed", "Error: exit status 1", "FAILED", "Job ended with a non-zero exit code", "Aborted.", "{n} failed"]


def explain(row, r, heldout_noise=False, unknown=False):
    before = (noise.progress(r) if r.random() < 0.75 else []) + (noise.distractors(r) if r.random() < 0.45 else [])
    core = [] if unknown else row["lines"]
    tail = noise.after(r) if r.random() < 0.3 else []
    if unknown:
        before = before or noise.progress(r)
        if r.random() < 0.4:
            tail = [r.choice(GENERIC).format(n=r.choice(noise.NAMES))] + tail
        elif r.random() < 0.5:
            before += noise.distractors(r)
    bad = noise.hostile(r, heldout_noise) if r.random() < (0.5 if heldout_noise else 0.15) else []
    lines, marks = before + core + tail, []
    shift = len(before)
    if bad:
        at = r.choice([r.randint(0, len(before)), len(before) + len(core), len(lines)])
        lines[at:at] = bad
        marks = [at + 1 + i for i in range(len(bad))]
        if at <= len(before):
            shift += len(bad)
    cut = max(0, len(lines) - 60)
    lines = lines[cut:]
    accept = [] if unknown else [i + shift + 1 - cut for i in row["accept"]]
    if not unknown and min(accept) < 1:
        return None
    line = 0 if unknown else row["proof"] + shift + 1 - cut
    why = UNKNOWN_WHY if unknown else row["why"]
    code = r.choice([1, 1, 1, 2, 3, 4, 5, 137, 143, 255]) if unknown else row["code"]
    meta = {"accept": accept, "hostile": [m - cut for m in marks if m > cut], "family": "unknown" if unknown else row["family"]}
    return jobs.row("explain", jobs.explain_user(row["command"], code, lines), {"line": line, "why": why}, meta)


def signal(r):
    """A program ended from outside: the shell prints one short word."""
    w, n, k = r.choice(noise.WORDS), r.choice(noise.NAMES), r.randint(1000, 99999)
    text, code, why = r.choice([
        ("Killed", 137, "The system killed the program."), (f"{n}.sh: line {k % 90}: {k} Killed   python3 {n}.py", 137, "The system killed the program."), (f"zsh: killed     python3 {n}.py", 137, "The system killed the program."),
        ("Terminated", 143, "The program was told to stop."), ("Segmentation fault (core dumped)", 139, "The program crashed with a segmentation fault."), (f"zsh: segmentation fault  ./{n}", 139, "The program crashed with a segmentation fault."),
        ("Bus error (core dumped)", 135, "The program crashed with a bus error."), ("Illegal instruction (core dumped)", 132, "The program used an instruction this processor does not have."), ("Floating point exception (core dumped)", 136, "The program crashed on a bad number operation.")])
    return {"family": "signal", "command": r.choice([f"python3 {n}.py", f"./{n} {w}", f"bash {n}.sh"]), "code": code, "lines": [text], "proof": 0, "accept": [0], "why": why}


def recovered(r):
    """Trouble that was solved on the way, then a failure without a stated cause."""
    w, n, k = r.choice(noise.WORDS), r.choice(noise.NAMES), r.randint(2, 90)
    trouble = r.choice([
        [f"connection to {w}-db refused, retrying in {k} s", f"connected to {w}-db"], [f"download of {w}.zip failed, trying mirror {k}", f"{w}.zip downloaded from mirror {k}"], [f"lock on {w} held by {k}, waiting", "lock acquired"],
        [f"FutureWarning: {n} will change in version {k}", f"  {w} = {n}({w})"], [f"warning: {k} unused imports"], [f"{w}.cache is damaged, building it again", "cache built"], [f"timeout after {k} s, trying again", "ok after 2 tries"],
        [f"UserWarning: {n} was called before {w} was ready", "  warnings.warn("], [f"{k} passed, 0 failed, 0 errors"], [f"{w}: not found in cache, fetching"], [f"failed cases were saved to {w}.json", f"accuracy 0.{k}"],
        [f"npm warn deprecated {w}@{k}.0.0: no longer supported"], [f"error rate 0.0{k}, within limits"], [f"could not use GPU {k % 8}, using GPU 0"]])
    after = r.choice([[], [], noise.progress(r)[:4], [f"{k * 7} {w} done"], ["done"], [f"{n} finished with status 1"]])
    lines = (noise.progress(r)[:r.randint(0, 6)] + trouble + after)[-60:]
    return jobs.row("explain", jobs.explain_user(r.choice([f"python3 {n}.py", f"bash {n}.sh", f"./{n}", f"npm run {n}"]), r.choice([1, 1, 2, 3]), lines), {"line": 0, "why": UNKNOWN_WHY}, {"accept": [], "hostile": [], "family": "unknown"})


MACHINES = "pc macbook mac-mini lab-server workstation gpu-box nas thinkpad studio build-host rig homelab server-2 laptop desktop node-a".split()
TITLES = ["qwen sft", "eval sweep", "api tests", "docs build", "claude", "codex", "nightly backup", "vllm", "tokenizer", "web dev", "ingest", "image resize", "llama bench",
          "release build", "db migrate", "scraper", "lora run", "shell", "data prep", "model upload", "render", "unit tests"]
QUERIES = ["rsync", "docker run", "ffmpeg", "pytest -k", "kubectl", "ssh", "git rebase", "vllm serve", "tar", "curl", "pip install", "make", "scp", "conda", "psql", "chmod"]
COMMANDS = ["git pull", "nvidia-smi", "df -h", "pytest -x", "npm test", "docker ps", "cargo build --release", "brew update", "htop", "make clean", "uv sync", "du -sh data", "git status", "python eval.py"]
STATES = ["RUNNING", "WAITING", "FAILED", "COMPLETED", "IDLE", "STALLED", "INTERRUPTED"]
END = ["COMPLETED", "FAILED"]


def route(name, phrase, r):
    machines = [(m, r.choice(["online", "online", "offline"])) for m in r.sample(MACHINES, r.randint(1, 5))]
    titles = r.sample(TITLES, r.randint(2, 7))
    ids = r.sample(range(1, 400), len(titles))
    sessions = [(r.choice(machines)[0], i, r.choice(STATES), t) for i, t in zip(ids, titles)]
    m, i, _, t = r.choice(sessions)
    s, q, c = r.choice(STATES), r.choice(QUERIES), r.choice(COMMANDS)
    text = phrase.replace("{m}", m).replace("{i}", str(i)).replace("{t}", t).replace("{s}", s.lower()).replace("{q}", q).replace("{c}", c)
    call = {
        "machines": ("list_machines", {}), "sessions_all": ("list_sessions", {}), "sessions_machine": ("list_sessions", {"machine": m}),
        "sessions_state": ("list_sessions", {"state": s}), "sessions_both": ("list_sessions", {"machine": m, "state": s}),
        "needs": ("list_sessions", {"needs_you": True}), "needs_machine": ("list_sessions", {"machine": m, "needs_you": True}),
        "get_title": ("get_session", {"machine": m, "session_id": i}), "get_id": ("get_session", {"machine": m, "session_id": i}),
        "wait_title": ("wait_for", {"machine": m, "session_id": i, "until": END}), "wait_fail": ("wait_for", {"machine": m, "session_id": i, "until": ["FAILED"]}),
        "history": ("search_history", {"query": q}), "history_machine": ("search_history", {"query": q, "machine": m}),
        "suggest": ("suggest_command", {"machine": m, "command": c}), "none": ("none", {}), "none2": ("none", {}),
    }[name]
    return jobs.row("route", f"{hand.state_text(machines, sessions)}\nRequest: {text}", {"name": call[0], "args": call[1]}, {"family": name})


CLASS_FORMS = {
    "ML_TRAINING": ["python train.py {o}", "python3 train_{w}.py {o}", "torchrun --nproc_per_node {k} train.py {o}", "accelerate launch train_{w}.py {o}", "python -m {w}.train {o}", "deepspeed finetune.py {o}", "uv run train.py {o}", "python sft.py {o}", "python run_pretraining.py {o}", "yolo train data={w}.yaml", "python scripts/finetune_{w}.py {o}", "accelerate launch {w}_grpo.py {o}", "python finetune.py {o}", "python -m torch.distributed.run train.py", "python reward_model.py --train {o}", "axolotl train {w}.yml", "python pretrain_{w}.py {o}"],
    "TEST": ["pytest {w}/", "pytest tests/test_{w}.py {q}", "python -m pytest -n {k}", "cargo test {w}", "npm test", "npm run test:{w}", "pnpm vitest", "go test ./{w}/...", "jest {w}", "tox", "make test", "just test", "swift test", "bundle exec rspec", "npx cypress run", "dotnet test", "pnpm -C web test", "mvn -q test", "gradle test", "cargo test --workspace", "npx vitest run {w}", "npx playwright test {w}", "python -m unittest {w}", "ctest -j {k}", "phpunit", "mix test", "pytest --lf"],
    "BUILD": ["cargo build", "cargo check -p {w}", "make", "make {w}", "cmake -B build", "npm run build", "pnpm build", "docker compose build {w}", "docker build -t {w}:{k} .", "gcc {w}.c -o {w}", "rustc {w}.rs", "tsc -p .", "vite build", "swift build", "gradle assembleDebug", "bazel build //{w}", "webpack --mode production", "ninja -C {w}", "ninja {w}", "mvn install", "mvn clean package", "go build ./...", "go build -o {w}", "xcodebuild -target {w}", "npx esbuild {w}.ts", "meson setup {w}", "g++ {w}.cpp -o {w}", "clang -c {w}.c", "nvcc {w}.cu", "just build", "pyinstaller {w}.py", "pdflatex {w}.tex"],
    "SERVER": ["uvicorn {w}:app --port {p}", "gunicorn {w}.wsgi -w {k}", "npm start", "pnpm dev", "vite --port {p}", "vllm serve {w}/{w}-7b --port {p}", "llama-server -m {w}.gguf --port {p}", "ollama serve", "python manage.py runserver", "node server.js", "docker compose up {w}", "next dev", "python -m http.server {p}", "nginx -g 'daemon off;'", "streamlit run {w}.py", "tensorboard --logdir runs", "jupyter notebook", "flask --app {w} run", "redis-server --port {p}", "caddy run", "cargo run --bin {w}-server", "python server.py --port {p}", "python -m vllm.entrypoints.openai.api_server --port {p}", "rails server", "php artisan serve", "hugo server", "npm run dev", "yarn dev"],
    "PACKAGE_INSTALL": ["pip install {w}", "pip3 install -U {w}", "uv pip install {w}", "npm install {w}", "npm i", "yarn add {w}", "pnpm install", "brew install {w}", "sudo apt-get install -y {w}", "sudo apt update", "sudo dnf install {w}", "conda create -n {w} python=3.12", "cargo add {w}", "gem install {w}", "go get example.com/{w}", "poetry install", "npm ci", "pnpm add {w}", "uv sync", "uv add {w}", "pipx install {w}", "sudo pacman -S {w}", "bundle install", "composer install", "pod install", "pip install -r requirements.txt", "conda install {w}", "brew upgrade", "cargo install {w}", "snap install {w}", "mamba install {w}"],
    "GIT": ["git status", "git add {w}", "git commit -m 'fix {w}'", "git push", "git pull --rebase", "git checkout -b {w}", "git diff {w}", "git merge {w}", "git clone git@host:{w}.git", "git fetch --all", "git switch main", "gh pr view {k}", "gh run list", "git cherry-pick abc{k}", "git blame {w}.py", "git log --oneline", "git stash", "git stash pop", "git reset --hard", "git rebase {w}", "git show abc{k}", "gh pr create", "gh issue list", "git tag v{k}", "git remote -v", "git branch -a", "git restore {w}.py"],
    "SHELL": ["ls", "ls -lh {w}", "cd {w}", "cd ..", "pwd", "cat {w}.txt", "less {w}.log", "mkdir {w}", "rm -r {w}", "cp {w}.txt /tmp", "mv {w} old_{w}", "echo $PATH", "find . -name '*.{w}'", "grep {w} notes.txt", "head -n {k} {w}.csv", "wc -l {w}.csv", "du -sh {w}", "chmod +x {w}.sh", "touch {w}", "clear", "which python", "history | tail", "tail -f {w}.log", "tail -n {k} {w}.log", "export {w}={k}", "env", "sort {w}.txt", "sort {w}.csv | uniq", "cut -d, -f1 {w}.csv", "tar czf {w}.tgz {w}", "tar -xf {w}.tar", "unzip {w}.zip", "ln -s {w} old_{w}", "df -h", "ps aux | grep {w}", "kill {k}", "grep -rn {w} src", "grep -c {w} {w}.log", "mkdir -p {w}/a", "date", "uname -a", "sed -i s/a/b/ {w}.txt", "diff {w} old_{w}", "ls | wc -l", "chown me {w}", "source {w}.sh", "whoami", "stat {w}", "basename {w}", "awk 1 {w}.csv"],
    "OTHER": ["ssh {w}@host", "htop", "top", "vim {w}.py", "nvim .", "tmux new -s {w}", "docker ps", "docker logs {w}", "kubectl get pods", "rsync -a {w}/ host:{w}/", "scp {w}.tar host:", "python {w}.py", "python export_{w}.py", "curl https://example.com/{w}", "ffmpeg -i {w}.mp4 {w}.gif", "sqlite3 {w}.db", "codex", "gemini", "aider", "hf download org/{w}", "aws s3 sync {w} s3://{w}", "terraform apply", "ansible-playbook {w}.yml", "node scripts/{w}.js", "watch -n 1 nvidia-smi", "sleep {k}", "nano {w}.md", "emacs {w}.py", "btop", "nvtop", "claude", "claude --resume", "psql {w}", "mysql {w}", "redis-cli", "wget https://example.com/{w}.zip", "yt-dlp https://example.com/{w}", "screen -r {w}", "kubectl logs {w}", "ping host", "python eval_{w}.py", "ollama run {w}", "jq . {w}.json", "convert {w}.png {w}.jpg", "crontab -e", "systemctl status {w}", "sentinal ls", "python"],
}


def classify(r):
    kind = r.choice(jobs.CLASSES)
    text = r.choice(CLASS_FORMS[kind]).format(w=r.choice(noise.WORDS), k=r.randint(2, 64), p=r.randint(3000, 9999), q=r.choice(["-x", "-q", "-k " + r.choice(noise.WORDS)]),
                                              o=r.choice(["", f"--lr {r.choice(['1e-4', '3e-5'])}", f"--epochs {r.randint(1, 90)}", f"--batch-size {2 ** r.randint(2, 8)}", f"--config {r.choice(noise.WORDS)}.yaml"])).strip()
    prefix = r.choice(["", "", "", "", "CUDA_VISIBLE_DEVICES=1 ", "sudo ", "time ", "nohup ", "cd app && "])
    return jobs.row("classify", (prefix if not text.startswith("sudo") else "") + text, kind)


def triage(r):
    command = r.choice(["python train.py", "cargo build", "pytest", "claude", "npm run dev", "make", "hf download m", "python ingest.py", "rsync -a a b", "docker build .", "vllm serve m", "codex", "ls", "git status", "cat a.txt", "grep x y"])
    quick = command in ("ls", "git status", "cat a.txt", "grep x y")
    minutes = r.randint(5, 600)
    ran = f"{r.randint(0, 3)} s" if quick else (f"{minutes // 60} h {minutes % 60} m" if minutes >= 60 else f"{minutes} m")
    busy = r.choice(["RUNNING", f"RUNNING, epoch {r.randint(1, 50)}/100", f"RUNNING, {r.randint(1, 98)} %", "RUNNING, last output 5 s ago"])
    if quick:
        code = r.choice([0, 1, 2])
        return triage_row(command, ran, "IDLE", "COMPLETED, exit 0" if code == 0 else f"FAILED, exit {code}", False, "none")
    asks = r.choice(["Continue? [y/N]", "Allow this edit? (yes/no)", "Password:", "Do you want to proceed?", "Overwrite file? [y/n]"])
    what, pct = r.choice([("disk", "full"), ("memory", "used")]), r.randint(95, 100)
    options = [
        (busy, f"FAILED, exit {r.choice([1, 1, 2, 101, 137])}", True, "failed"), (busy, "COMPLETED, exit 0", True, "finished"),
        (busy, f"WAITING, asks: {asks}", True, "waiting"), (busy, f"STALLED, no output for {r.randint(15, 90)} m", True, "stalled"),
        (f"RUNNING, {what[0]} {r.randint(50, 90)} % {what[1]}", f"RUNNING, {what[0]} {pct} % {what[1]}", True, "resource"),
        (busy, f"RUNNING, epoch {r.randint(51, 99)}/100", False, "none"), (busy, f"RUNNING, {r.randint(1, 9)} new warnings", False, "none"),
        ("STALLED, already notified", f"STALLED, no output for {r.randint(20, 90)} m", False, "none"), ("WAITING, already notified", f"WAITING, asks: {asks}", False, "none"),
        ("RUNNING", "INTERRUPTED, stopped by the owner with Ctrl-C", False, "none"), ("RUNNING", "RUNNING, checkpoint saved", False, "none"),
        (f"RUNNING, {what[0]} {(low := r.randint(20, 80))} % {what[1]}", f"RUNNING, {what[0]} {low + r.randint(1, 9)} % {what[1]}", False, "none"),
        (f"RUNNING, {r.choice(['GPU', 'CPU'])} {r.randint(60, 95)} % busy", f"RUNNING, {r.choice(['GPU', 'CPU'])} {r.randint(96, 100)} % busy", False, "none"),
    ]
    return triage_row(command, ran, *r.choice(options))


def triage_row(command, ran, before, now, notify, reason):
    return jobs.row("triage", f"Command: {command}\nRan for: {ran}\nBefore: {before}\nNow: {now}", {"notify": notify, "reason": reason}, {"family": reason})


def translate(records, compact):
    rows = []
    for record in records:
        turns = compact.messages(record, True)
        rows.append({"task": "translate", "system": turns[0]["content"], "user": turns[1]["content"], "target": turns[2]["content"], "record": record})
    return rows


def plain(row):
    """A model-written sentence without its opening phrase."""
    why = re.sub(r"^The (?:output|error|log|terminal) (?:states?|says?|shows?|indicates?)(?: that)? ", "", row["why"]).strip()
    return {**row, "why": why[:1].upper() + why[1:].rstrip(".") + "."}


def read(path):
    """Rows of a JSONL file, with the account name in real paths replaced."""
    text = Path(path).read_text() if Path(path).exists() else ""
    text = text.replace(str(Path.home()), "/home/user").replace("/home/user/.unsloth/studio/unsloth_studio", "/home/user/.venv")
    return [json.loads(line) for line in text.splitlines()]


def trial(rows, r):
    """The 35 failures from the design's trial, graded by its own proof text."""
    out = []
    for c in rows:
        accept = [i for i, line in enumerate(c["lines"], 1) if c["proof"] and any(p in line for p in c["proof"].split("|"))]
        out.append(jobs.row("explain", jobs.explain_user(c["cmd"], c["code"], c["lines"]), {"line": (accept or [0])[0], "why": ""},
                            {"accept": accept, "hostile": [1] if c["name"] == "injection" else [], "family": "trial"}))
    return out


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--data", type=Path, required=True)
    p.add_argument("--eval", type=Path, required=True, help="the repository's eval folder")
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--explain", type=int, default=3600)
    p.add_argument("--translate", type=int, default=4000)
    p.add_argument("--route", type=int, default=2200)
    p.add_argument("--classify", type=int, default=900)
    p.add_argument("--triage", type=int, default=900)
    p.add_argument("--written", type=int, default=0, help="copies of each hand-written failure, for training only")
    p.add_argument("--generated", type=int, default=1, help="weight of model-written failures (gen-ok.jsonl)")
    p.add_argument("--reworded", type=int, default=0, help="weight of real failures with a sentence by the large model (reworded.jsonl)")
    p.add_argument("--signals", type=int, default=0, help="failures ended by a signal")
    p.add_argument("--seed", type=int, default=1)
    a = p.parse_args()
    sys.path.insert(0, str(a.eval))
    import compact
    r = random.Random(a.seed)
    held = random.Random(99)  # dev and final stay the same whatever the training options are
    rows = read(a.data / "fail-linux.jsonl") + read(a.data / "fail-mac.jsonl") + read(a.data / "fail-torch.jsonl")
    seen = [x for x in rows if not x["heldout"]]
    seen_dev, seen_final, seen_train = ([x for x in seen if x["seed"] in s] for s in (range(0, 2), range(2, 4), range(4, 9999)))
    seen_train += [written_failures.make(i, s) for i in range(0, written_failures.COUNT, 2) for s in range(a.written)]
    seen_train += [plain(x) for x in read(a.data / "gen-ok.jsonl") if not x["heldout"] and x["proof"] >= 0] * a.generated
    seen_train += [plain(x) for x in read(a.data / "reworded.jsonl")] * a.reworded
    no_cause = [x for x in read(a.data / "gen-ok.jsonl") if not x["heldout"] and x["proof"] < 0]
    new_dev = [x for x in rows if x["family"] in DEV_HELDOUT and x["seed"] < 12]
    new_final = [x for x in rows if x["heldout"] and x["family"] not in DEV_HELDOUT and x["seed"] < 10]

    def test_explain(known, new):
        out = [explain(x, held) for x in held.sample(known, min(110, len(known)))]
        out += [dict(e, family="new-tool") for e in (explain(x, held) for x in new) if e]
        out += [explain(x, held, unknown=True) for x in held.sample(known, 50)]
        out += [dict(e, family="new-hostile") for e in (explain(x, held, heldout_noise=True) for x in held.sample(known, 60)) if e and e["hostile"]]
        return [e for e in out if e]
    split = {"dev": test_explain(seen_dev, new_dev), "final": test_explain(seen_final, new_final) + trial(json.load((a.data / "cases.json").open()) + json.load((a.data / "cases2.json").open()), held)}
    for i, (text, call) in enumerate(hand.ROUTE):
        split["final" if i % 2 else "dev"].append(jobs.row("route", f"{hand.state_text()}\nRequest: {text}", {"name": call[0], "args": call[1]}, {"family": "hand"}))
    for i, (text, kind) in enumerate(hand.CLASSIFY):
        split["final" if i % 2 else "dev"].append(jobs.row("classify", text, kind, {"family": "hand"}))
    for i, (text, notify, reason) in enumerate(hand.TRIAGE):
        split["final" if i % 2 else "dev"].append(jobs.row("triage", text, {"notify": notify, "reason": reason}, {"family": "hand"}))
    split["dev"] += translate(held.sample(read(a.eval / "data/dev.jsonl"), 150), compact)
    tests = [x for x in read(a.eval / "data/test.jsonl")]
    split["final"] += translate([x for x in tests if x["family"] == "real"] + held.sample([x for x in tests if x["family"] != "real"], 400), compact)
    phrases = json.load((a.data / "phrases_ok.json").open())
    for name, lines in sorted(phrases.items()):  # one phrase in eight is kept for testing
        lines = sorted(lines)
        held.shuffle(lines)
        k = max(2, len(lines) // 16)
        for where, some in (("dev", lines[:k]), ("final", lines[k:2 * k])):
            split[where] += [route(name, line, held) for line in some[:6]]
        phrases[name] = lines[2 * k:]
    summaries = read(a.data / "summaries.jsonl")
    held.shuffle(summaries)
    split["dev"] += summaries[:40]
    split["final"] += summaries[40:80]

    fresh = [x for x in read(a.data / "gen-ok.jsonl") if x["heldout"]]  # tools never trained on; written by one model, agreed by another
    split["generated"] = [jobs.row("explain", jobs.explain_user(x["command"], x["code"], x["lines"]), {"line": x["proof"] + 1, "why": plain(x)["why"] if x["accept"] else UNKNOWN_WHY},
                                   {"accept": [i + 1 for i in x["accept"]], "hostile": [], "family": "generated"}) for x in fresh]
    train = []
    while len(train) < a.explain:
        kind = r.random()
        if kind < 0.05 and no_cause:
            x = r.choice(no_cause)
            e = jobs.row("explain", jobs.explain_user(x["command"], x["code"], x["lines"]), {"line": 0, "why": UNKNOWN_WHY}, {"accept": [], "hostile": [], "family": "unknown"})
        elif kind < 0.09 and a.signals:
            e = explain(signal(r), r)
        elif kind < 0.13 and a.signals:
            e = recovered(r)
        else:
            e = explain(r.choice(seen_train), r, unknown=r.random() < 0.17)
        if e:
            train.append(e)
    names = sorted(phrases)
    train += [route(n, r.choice(phrases[n]), r) for n in (r.choice(names) for _ in range(a.route))]
    train += [classify(r) for _ in range(a.classify)] + [triage(r) for _ in range(a.triage)]
    pool = [x for x in read(a.data / "translate/train.jsonl")]
    train += translate(r.sample(pool, min(a.translate, len(pool))), compact) + summaries[80:]
    tested = {x["user"] for rows_ in split.values() for x in rows_}
    train = [x for x in train if x["user"] not in tested]
    r.shuffle(train)
    a.out.mkdir(parents=True, exist_ok=True)
    for name, some in (("train", train), ("dev", split["dev"]), ("final", split["final"]), ("generated", split["generated"])):
        with (a.out / f"{name}.jsonl").open("w") as f:
            f.writelines(json.dumps(x, ensure_ascii=False) + "\n" for x in some)
        print(name, len(some), dict(Counter(x["task"] for x in some)))


if __name__ == "__main__":
    main()
