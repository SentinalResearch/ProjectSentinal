# Explain failures, step 2: a small local model

Status: **all six decisions approved by the owner on 2026-12-26, and built.**
Marked as a trial until there are 30 of the owner's own answers. Step 1
(`docs/EXPLAIN_FAILURES_DESIGN.md`) works without any of this. What was built
differently is under "Changed while building".

## The idea in one paragraph

Fixed rules explain a failure only when they recognise it. For the rest, the
Session page says "The output does not say why". With this, a small model on
the same Machine reads those last lines and points at the one that shows the
cause, or says there is none. It is off until you turn it on for a Machine, no
output leaves that Machine, and Sentinal works the same without it.

```
✗ ./sync.sh                                          exit 4 · 12 s
  ◌ Sentinal thinks this line shows why
  │ remote: quota for team "vision" reached, push refused
  Was this right?  [ Yes ] [ No ]
```

## What we measured (2026-12-26)

Right answers: the right line, or rightly "no cause". Same saved answers of the
2B model, now combined with the rules built in step 1:

| Real failures | Rules alone | Model alone | Model first | **Rules first** |
|---|---:|---:|---:|---:|
| 51 on the Mac, not used to write the rules | 39 | 49 | 49 | **51** |
| 35 from the trial | 31 | 34 | 34 | **34** |
| 33 on the PC | 28 | 30 | 30 | **31** |
| 40 that state no cause | 39 | 38 | 37 | **37** |

- **Rules first, then the model.** This replaces the earlier finding that the
  model should answer first: that was measured with the trial's simpler rules.
- The one rule mistake ("make: *** Waiting for unfinished jobs") is fixed since,
  which makes the last row 40 and, rules first, 38.
- Limits: the rules were written with the 35 and the 33 in view, and the 51
  were used to compare model rounds. None of these came from the owner's work.

The packed model (1.2 GB file) on the owner's Mac (M4, 16 GB), 51 failures:

| | Right | Typical answer | Slowest | Memory while loaded | Loading |
|---|---:|---:|---:|---:|---:|
| Graphics part | 49 | 0.4 s | 2.0 s | about 2 GB | 6 s |
| Processor only | 50 | 1.2 s | 13.4 s | about 3 GB | 1 s |

On the PC's processor it took 1.0 to 1.4 seconds.

## How it works

1. A Command fails and no rule names the cause. The daemon saves and shows the
   failure at once, exactly as today. It never waits for the model.
2. A separate program, `intelligence/`, asks the daemon **on the same Machine**
   for such failures. It connects through the local socket, which only your own
   user can open.
3. The daemon gives it the Command, the exit code and the kept lines, secrets
   hidden. The program asks the model, which answers with a **line number**.
4. The daemon checks the number, copies that line itself, and marks the
   failure `source: MODEL`. The page updates.

If the program is missing, stopped, slow (over 20 s) or wrong in form, nothing
happens and the page keeps saying "The output does not say why".

### Changed from the first sketch

- **No agent token.** The sketch used a level 1 token and a new permission to
  read output over the network. The local socket needs neither, so agents still
  cannot read your output, and it never crosses the Tailnet.
- **No sentence from the model, only the line.** A made-up sentence is the
  easiest way to be wrong (one of 28 graded was judged wrong, and another was
  missed by the judge). The program's own words are enough.
- **Early errors are kept too.** The model's worst mistakes came when the real
  error had scrolled away. The daemon would also keep up to five early lines
  that look like errors, next to the last 80.

### Protocol and data

- `FailureSource` gains `MODEL`. Older clients already read it as `OTHER` and
  show the line without the "Sentinal thinks" label.
- `reason` stays `UNKNOWN` for these, so **notifications and the dashboard do not
  change**: a guess never reaches your lock screen.
- Two new local socket requests: wait for the next unexplained failure, and
  answer one. A late answer for a Command that already has a proof is refused.
- No new store column.

### Running the model

- One command per Machine: `sentinal think on --model FILE`, `off`, `status`.
- It needed `llama-server` (llama.cpp) and a model file copied by hand. Since
  `docs/MODEL_ENGINE_DESIGN.md` (E3) Sentinal brings its own program, and `on`
  without `--model` asks and downloads the signed model. `on` checks the file against a known SHA-256.
- The model loads for the first unexplained failure and unloads after five quiet
  minutes, so the 2 GB are used only while failures come in.
- On a Machine with an NVIDIA card it uses the processor, so it never takes GPU
  memory from a training run.

### Changed while building

- **The program is `sentinal think run`, not Python in `intelligence/`.** The
  installer ships two programs and no Python, and the owner's Machines have
  three Python versions. It is still a separate process that nothing needs.
- **The daemon starts it** when a failure waits, so no second service has to be
  installed. It asks for work once a second and ends after five quiet minutes;
  the model ends with it, also when the daemon is killed.
- **Only that process may ask.** The daemon compares the caller's process ID, as
  the OS reports it, with the program it started. The socket alone would have
  let any of your programs, an agent too, ask for the output.
- **If it cannot run**, the waiting failures are dropped, and `sentinal think
  status` says why. It is tried again at the next unexplained failure.
- On a Mac it uses the graphics part; everywhere else only the processor.
- Since 2026-12-26 Sentinal's own `sentinal-engine` can run the model instead of
  `llama-server` (`docs/MODEL_ENGINE_DESIGN.md`). It has no port and no key.
- The model stops after the line number. It was trained to add a sentence, which
  Sentinal never shows. On the 51 failures on the Mac the answers stayed the
  same, 49 right, and the typical answer went from 0.44 to 0.20 seconds.
- **Settings → Local model chooses it too** (2026-12-26). Until then only the
  local socket could. A signed-in browser may turn it on or off, and choose
  between the known model files in `~/.local/share/sentinal-models` (or in
  `$XDG_DATA_HOME`), the file in use, and the engines on that Machine. It sends a SHA-256 and `SENTINAL`
  or `LLAMA_SERVER`, never a path, and sees file names but no folders. No agent
  can ask this. Each change is written to `model-audit.jsonl` with who made it,
  and `sentinal think` shows the same state. It never downloads a model: only
  `sentinal think on` does.
- **Test questions** come from that page: five real failures with known answers,
  or pasted output. They wait behind real failures, stay in memory, are never
  logged or saved, and are gone when the model changes or the daemon restarts.
- **Full test** (2026-12-26). The page also starts a test of the 120 labelled
  failures with output in `eval/assistant` (`real_`, `fresh_` and
  `nocause_failures.jsonl`; four more have no output, and Sentinal never asks
  the model about those). They are part of `sentinald` and never used for
  training. They are asked one by one behind real failures and the owner's own
  questions. `model-tests.json` keeps the numbers of the last 30 tests: right
  answers, each kind of mistake, middle and longest answer time, loading time
  and memory. A test ends without a result when it is stopped, the model is
  changed, or the program that asks the model ends.
- One question holds at most 16,000 characters of output; older lines go first.

## Safety

- Output is data. The model can only return a number, so hostile text cannot
  make it say or run anything; the worst case is a wrong line, shown as plain
  text with a label and "Was this right?".
- Hiding secrets is best effort, as in step 1. The lines go to a server on
  `127.0.0.1` only.
- No suggestion or button ever comes from the model.

## Repeated through the real path (2026-12-26)

The same 159 failures, printed in a real zsh Session of a throwaway daemon on
the Mac, explained by the daemon, `sentinal think run` and the packed model:

| Set | Right | Before, by the scripts |
|---|---:|---:|
| 51 on the Mac | 51 | 51 |
| 35 from the trial | 34 | 34 |
| 33 on the PC | 31 | 31 |
| 40 that state no cause | 39 | 38 |

17 Commands were typed as `replay`, because their own text has pipes or quotes.
The model named a line for 22 of these; 19 were right. Rules decided the rest. It used
1.7 GB, and checking the model file took 2 seconds.

## Done when

- With no model, every step 1 test still passes unchanged.
- Tests cover a wrong line number, a late answer, a dead program, hostile text,
  and a Machine with it turned off (nothing is handed out).
- The numbers above are repeated through the real path, not only the scripts.
- **On your own "Was this right?" answers:** at least 90 % right with the rules,
  and an invented cause for at most 1 in 20 failures that state none. Until
  there are 30 answers it stays marked as a trial. The model alone is at 43 of
  46 on no-cause tests, just short, so this can still fail.

## Not included

Sentences or fixes from the model, the other seven jobs it was trained for,
sending output to another Machine, downloading models from the app, iPhone.

## Decisions for the owner

1. **Rules first, the model only for what they miss.** Recommended: yes.
2. **Same Machine only, through the local socket, no agent token.**
   Recommended: yes.
3. **Show only the line, no sentence.** Recommended: yes.
4. **Never put a model answer in notifications or on the dashboard.**
   Recommended: yes.
5. **Off by default; you turn it on per Machine and copy the model yourself.**
   Recommended: yes, starting with the PC and this Mac.
6. **Start now, or first use step 1 for a week or two?** Recommended: build it
   now but judge it on your own answers, which step 1 starts collecting as soon
   as you install it.
