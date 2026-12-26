"""Ask a local model for realistic failing terminals of many tools, or check them with another model.

write: the writer marks the line that proves the cause.
check: a different model answers blind; only rows where both pick the same line
(or both find no cause) are kept. Output is model-written, so it is training
data; it is not evidence about real programs.
"""

import argparse
import json
import random
import re
import threading
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import jobs

TOOLS = """python3 script|python3 with asyncio|python3 with requests|python3 with sqlalchemy|python3 with pandas|python3 with numpy|python3 with polars|python3 with pydantic|python3 with django|python3 with flask|python3 with fastapi|python3 with multiprocessing|python3 with subprocess|python3 with boto3|python3 with opencv|python3 with transformers Trainer|python3 with peft and bitsandbytes|python3 with trl SFTTrainer|python3 with datasets|python3 with pytorch DataLoader|python3 with torch.distributed|python3 with torch.compile|python3 with pytorch lightning|python3 with jax|python3 with tensorflow|python3 with vllm|python3 with deepspeed|python3 with wandb|python3 with scikit-learn|python3 with xgboost|python3 with triton
accelerate launch|torchrun|vllm serve|llama-server|ollama run|hf download|nvidia-smi|lm_eval|tensorboard|jupyter nbconvert|wandb sync|dvc pull|mlflow run|snakemake|nextflow run|airflow tasks test
pytest|tox|mypy|ruff check|black --check|poetry install|uv pip install|uv run|pip install|pipx install|conda env create|python -m build|python -m venv|pyinstaller|sphinx-build|alembic upgrade|celery worker|gunicorn|uvicorn|scrapy crawl
npm install|npm test with jest|npx vitest|npx playwright test|npx tsc|npx eslint|npx prettier --check|vite build|webpack|next build|pnpm install|yarn install|node script|node server|bun run|deno run|npx prisma migrate|expo start|react-native run-ios|electron-builder|storybook build
cargo build|cargo test|cargo clippy|cargo run|cargo publish|cargo fmt --check|rustup|go build|go test|go run|go mod tidy|gcc|g++|clang|ld linker|make|cmake --build|ninja|meson|bazel build|autotools ./configure|nvcc|gdb|valgrind
javac|java -jar|mvn package|gradle build|kotlinc|sbt compile|dotnet build|dotnet test|swift build|xcodebuild|pod install|flutter build|dart run|php artisan|composer install|bundle install|rails server|rspec|ruby script|perl script|Rscript|julia|ghc|stack build|elixir mix test|lua|zig build
git clone|git push|git pull|git merge|git rebase|git checkout|git commit with a pre-commit hook|git apply|git submodule update|git lfs pull|gh pr create|gh run view
docker build|docker run|docker compose up|docker pull|docker push|podman run|kubectl apply|kubectl logs|helm install|minikube start|terraform apply|terraform init|ansible-playbook|vagrant up|packer build|pulumi up|aws s3 cp|aws cloudformation|gcloud run deploy|az login|serverless deploy|wrangler deploy|fly deploy|vercel deploy
ssh|scp|rsync|curl|wget|ping|dig|nc|openssl|certbot|nginx -t|systemctl start|journalctl|mount|tar|unzip|7z|dd|chmod|cp|mv|rm|mkdir|find|sed|awk|jq|yq|xargs|bash script|zsh script|cron job|crontab|sudo|apt install|dnf install|pacman -S|brew install|snap install|flatpak install|make install
psql|pg_restore|mysql|sqlite3|redis-cli|mongosh|clickhouse-client|duckdb|flyway migrate|kafka-console-consumer|rabbitmqctl
ffmpeg|imagemagick convert|pandoc|pdflatex|typst compile|blender -b|gdal_translate|samtools|bwa mem|sbatch|srun|mpirun|qemu-system|adb install|fastboot|esptool|platformio run|arduino-cli|vim script|restic backup|borg create|rclone sync|zfs|mdadm|fsck|smartctl""".replace("\n", "|").split("|")
CAUSES = ["a missing file or folder", "a wrong setting, flag or argument", "a missing package, program or library", "a version that does not fit", "no permission or a refused login", "a network or name problem",
          "a full disk, memory or a limit reached", "a mistake in the source code", "bad or unexpected data", "something already running, locked or existing", "a timeout", "a failed check or test", "a missing environment variable or secret", "a crash inside the program", "the cause that is most typical for this tool"]

WRITE = """Write what a terminal shows when `{tool}` is used and fails because of {cause}. Make it look exactly like the real tool: real wording, real layout, {size} lines, with invented but realistic names, paths and numbers. {extra}
Put `>>> ` in front of the one line that best states the actual cause; mark it in place and do not write that line twice. Do not explain anything inside the output.
Answer in exactly this form and nothing else:
COMMAND: the command typed
EXIT: the exit code
OUTPUT:
the lines
END
WHY: one plain sentence of at most 16 words that says what went wrong, using only what the output says, with the file, name or value if there is one"""
WRITE_NONE = """Write what a terminal shows when `{tool}` runs, prints {size} lines and ends with a failure, but nothing in the output says why it failed. Make it look like the real tool, with invented but realistic names and numbers. {extra}
No line may state or hint at the reason for the failure. Answer in exactly this form and nothing else:
COMMAND: the command typed
EXIT: the exit code
OUTPUT:
the lines
END
WHY: none"""
EXTRAS = ["", "", "Ordinary output comes before the failure.", "A harmless warning appears earlier.", "An earlier problem is shown that the program recovered from.", "General lines such as `build failed` follow after the cause.", "A long trace surrounds the cause."]


EXACT = (" The sentence names the exact thing that is wrong (the file, name, value or limit) and what is wrong with it, in at most 16 plain words. "
         "Call things what they are: a variable is not a function, and a number in brackets is often only an error code. Do not guess beyond the output, and do not start with \"The output\".")


def held_out(tool):
    """One tool in eight is kept for practice tests and never trained on."""
    return sum(tool.encode()) % 8 == 0


def ask(url, text, system=None, limit=1500, extra=None):
    turns = ([{"role": "system", "content": system}] if system else []) + [{"role": "user", "content": text}]
    data = {"messages": turns, "max_tokens": limit, **(extra or {})}
    request = urllib.request.Request(url + "/v1/chat/completions", json.dumps(data).encode(), {"content-type": "application/json"})
    return json.load(urllib.request.urlopen(request, timeout=240))["choices"][0]["message"]["content"] or ""


def parse(text, tool, none):
    m = re.search(r"COMMAND:\s*(.+?)\nEXIT:\s*(-?\d+).*?\nOUTPUT:\n(.*?)\nEND\s*\nWHY:\s*(.+)", text, re.S)
    if not m:
        return None
    lines = [x.rstrip()[:240] for x in m[3].strip("\n").split("\n") if not x.startswith("```")]
    marks = [i for i, x in enumerate(lines) if x.lstrip().startswith(">>> ")]
    code, why = int(m[2]), m[4].strip().split("\n")[0].strip()
    if code == 0 or not 1 <= len(lines) <= 45 or len(marks) != (0 if none else 1) or (not none and len(why.split()) > 22):
        return None
    lines = [x.replace(">>> ", "", 1) if i in marks else x for i, x in enumerate(lines)]
    if marks:  # the writer sometimes repeats the line only to mark it
        text = re.sub(r"\W+", " ", lines[marks[0]]).strip().lower()
        twin = [i for i, x in enumerate(lines[:marks[0]]) if text and text in re.sub(r"\W+", " ", x).lower()]
        if twin:
            del lines[marks[0]]
            marks = twin[-1:]
    if not none and not jobs.grounded(why, m[1] + "\n" + "\n".join(lines)):
        return None
    return {"family": "gen:" + tool, "heldout": held_out(tool), "command": m[1].strip().strip("`"), "code": code, "lines": lines, "proof": marks[0] if marks else -1, "accept": marks, "why": why}


def run(work, items, out, parallel, unit):
    lock, done = threading.Lock(), [0, 0]
    with out.open("a") as f, ThreadPoolExecutor(parallel) as pool:
        def one(item):
            try:
                row = work(item)
            except Exception as error:  # one lost row is fine; the count shows it
                print("skipped:", error, flush=True)
                row = None
            with lock:
                done[0] += 1
                if row:
                    done[1] += 1
                    f.write(json.dumps(row, ensure_ascii=False) + "\n")
                    f.flush()
                if done[0] % 20 == 0:
                    print(f"::sentinal progress current={done[0]} total={len(items)} unit={unit}\n::sentinal metric name=kept value={done[1]}", flush=True)
        list(pool.map(one, items))
    print(f"kept {done[1]} of {done[0]}")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=["write", "check"])
    p.add_argument("--url", required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--rows", type=Path, help="check: the written rows")
    p.add_argument("--count", type=int, default=2000)
    p.add_argument("--parallel", type=int, default=8)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--sample", type=int, default=0, help="check: only this many rows, spread over the families, none of them for testing")
    a = p.parse_args()
    if a.mode == "write":
        def work(n):
            r = random.Random(f"{a.seed}-{n}")
            tool, none = TOOLS[(n * 97 + a.seed) % len(TOOLS)], r.random() < 0.2
            prompt = (WRITE_NONE if none else WRITE).format(tool=tool, cause=r.choice(CAUSES), size=r.choice(["2 to 5", "5 to 12", "10 to 25"]), extra=r.choice(EXTRAS))
            return parse(ask(a.url, prompt, extra={"temperature": 0.9, "seed": n, "chat_template_kwargs": {"enable_thinking": False}}, limit=2200), tool, none)
        run(work, range(a.count), a.out, a.parallel, "failure")
        return

    def work(row):
        said = jobs.parse(ask(a.url, jobs.explain_user(row["command"], row["code"], row["lines"]), jobs.SYSTEM["explain"] + EXACT, 200, {"temperature": 0, "chat_template_kwargs": {"enable_thinking": False}})) or {}
        line = said.get("line")
        if row["proof"] < 0:
            return row if line == 0 else None
        source = "\n".join([row["command"], *row["lines"]])
        if jobs.grounded(str(said.get("why", "")), source) and 4 <= len(str(said.get("why", "")).split()) <= 22:
            row = {**row, "why": said["why"].strip()}  # the checker is the stronger model, so its sentence is kept
        # a second line naming the same thing right next to the proof is the same answer
        near = isinstance(line, int) and abs(line - 1 - row["proof"]) == 1 and len(words(row["lines"][line - 1]) & words(row["why"])) >= 2 if isinstance(line, int) and 0 < line <= len(row["lines"]) else False
        if line == row["proof"] + 1 or near or (isinstance(line, int) and line - 1 in row["accept"]):
            return {**row, "accept": sorted({row["proof"], line - 1, *row["accept"]})}
        return None
    rows = [json.loads(x) for x in a.rows.open()]
    if a.sample:
        kinds = {}
        for x in rows:
            if not x["heldout"] and x["seed"] >= 4:
                kinds.setdefault(x["family"], []).append(x)
        for some in kinds.values():
            random.Random(a.seed).shuffle(some)
        rows = [some[i] for i in range(max(map(len, kinds.values()))) for some in kinds.values() if i < len(some)][:a.sample]
    run(work, rows, a.out, a.parallel, "failure")


def words(text):
    return set(re.findall(r"[\w./-]{4,}", text.lower()))


if __name__ == "__main__":
    main()
