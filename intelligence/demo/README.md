# Demo: the translator on live Sessions

Eight everyday terminal situations, each run in its own Sentinal Session, with
`sentinal_intelligence watch` following them and printing what the fine-tuned
FunctionGemma 270M proposes. Proposals only: nothing is typed, run, stored in
Sentinal or notified.

## Run it

1. Serve the model (GGUF from `eval/finetune/functiongemma_colab.ipynb`):
   ```sh
   llama-server -m sentinal-functiongemma-270m.gguf --jinja --host 127.0.0.1 --port 8346 \
     --alias sentinal-functiongemma -c 16384 -np 4
   ```
2. Start the isolated dev instance (its own data in `~/.local/share/sentinal-dev`,
   daemon on port 7520, no link to any control). **Never run the demo on the
   installed `sentinal`: its Sessions reach your production control.**
   ```sh
   just dev
   ```
3. Start the watcher against the dev daemon (read-only, with the dev token):
   ```sh
   cd intelligence && python3 -m sentinal_intelligence watch \
     --daemon http://$(tailscale ip -4 | head -1):7520 \
     --config-dir ~/.local/share/sentinal-dev/config --log /tmp/proposals.jsonl
   ```
4. Start the cases, one terminal each, from the folder in the table, with the
   dev CLI (`DEV` below is `bash <repo>/scripts/dev-cli.sh`; closing a window
   only detaches, the Session keeps running):

| Case | Folder | Command (`DEV watch -t TITLE -- …`) |
|---|---|---|
| Failing test | `demo/pytest` | `DEV watch -t "python3 -m pytest -q" -- python3 -m pytest -q` |
| Build error | `demo/crate` | `DEV watch -t "cargo build" -- cargo build` |
| Training run | `demo/bin` | `DEV watch -t "python3 train.py" -- python3 train.py` |
| Dev server | `demo` | `DEV watch -t "python3 -m http.server 8765" -- python3 -m http.server 8765 --bind 127.0.0.1` |
| Question | `demo/bin` | `DEV watch -t "./cleanup.sh" -- ./cleanup.sh` (leave it unanswered) |
| Download | `demo/bin` | `DEV watch -t "python3 download.py" -- python3 download.py` |
| `unittest` | `demo/bin` | `DEV watch -t "python3 unittest_demo.py" -- python3 unittest_demo.py` |
| German log | `demo/bin` | `DEV watch -t "python3 train_de.py" -- python3 train_de.py` |

The daemon's HTTP API does not carry a Session's command line, so the watcher
uses the Session's title as the command: give each Session its command as title.

## What happened (2026-12-14, dev instance on a Mac mini M4, model at 0.2–0.9 s per screen)

| Case | Proposed | Verdict |
|---|---|---|
| Training run | epoch 1/3 → 2/3, loss every 10 s (2.27 → 0.80), lr 0.0003, `checkpoint runs/demo/epoch_1.pt` | Right, live |
| Dev server | `server_started 8765 http://127.0.0.1:8765/` within 10 s | Right |
| Build error | `error_detected build_error` | Right (no summary: the model is not trained to write one) |
| German log | epoch 2/5 → 5/5, loss, accuracy | Right, though non-English was a weak held-out family |
| `unittest` | `tests_summary passed=3 failed=1` | Wrong: 3 ran, so 2 passed |
| Failing test | `warning_detected` (the pytest deprecation warning) | Missed `1 failed, 2 passed` |
| Download | `progress 0.7 / 100 %`, `1.03 / 100 %` … | Wrong: gigabytes read as percent (it was 26 %) |
| Question | `checkpoint_created runs/old/epoch_3.pt` | Wrong twice: missed `Delete them? [y/N]`, and a listed file is not a written checkpoint. Sentinal's own rules had it right (the Session showed WAITING) |

## What this says

- Training, servers, build errors and progress in familiar shapes: ready to
  show beside the deterministic watcher.
- Questions: leave them to the rules (`screen_prompt.rs`), which read the
  screen exactly; the model should not override them.
- Test counts, size-versus-percent bars and listed-versus-written files need
  more training examples (`eval/gen/`), then a new run of the Colab notebook.
