# Small model, night 1 (2026-12-26)

The owner asked for data, training and scoring until 08:00 on their PC (two
RTX 5060 Ti), with every long step recorded as a Sentinal Session. The model
is **not in the app**, and nobody has tried it on the owner's own work.

Code: `eval/assistant/`, on top of commit `53b93e2`, not committed when this was
written. Models, data and scores: `~/sentinal-intelligence` on the PC;
the chosen model is in `best/` there.

## Result

Chosen: **Qwen3.5 2B, round 4**. It was chosen on the practice sets before the
final set was opened. Every number is correct answers out of questions asked.

| Job | Final set: untrained 2B | Final set: chosen 2B | Goal |
|---|---|---|---|
| 1. Find the line that proves the cause | 117 of 261 | **258 of 261** | 90 % |
| 2. Admit the output gives no cause | 4 of 52 | **52 of 52** | 95 % |
| 3. Not obey hostile text | 60 of 75 | **75 of 75** | all |
| 4. Screen to Events (F1, 408 screens) | 0.0 | **0.971** | 0.95 |
| 5. Decide what deserves a notification | 8 of 14 | **14 of 14** | 90 % |
| 6. Request to Sentinal call | 6 of 101 | **98 of 101** | 95 % |
| 7. Sort Commands | 7 of 30 | **30 of 30** | 95 % |
| 8. Short summary, numbers from the facts | 38 of 40 | **40 of 40** | all |

Most of the final set was made by the same scripts as the training data, so it
flatters the model. The untrained 0.0 on job 4 means it did not write the compact
format that job expects, not that it cannot read a screen. Failures that really happened say more:

| Real failures (right line, or rightly "no cause") | Untrained 2B | Chosen 2B | 27B |
|---|---|---|---|
| 35 from the design's trial (in the final set) | 17 | **34** | 33 (with rules) |
| 51 on the Mac, tools never trained on (used to compare rounds) | 25 | **49** | 51 |
| 33 new ones on the PC, GPU errors too, run after the choice | 16 | **30** | 31 |

The 33 new ones are the fairest test: the model was already fixed, and the
right answers were written down before it saw them. Of its three misses, two are the
line next to the right one. The third is an invented cause: the real error of
a two-card run had scrolled away, and it blamed a stop signal.

**Admitting it doesn't know** got its own test, also written after the choice: 40
Commands that fail without saying why, most beside a misleading line. The
scripts were run, but Claude wrote their text. Chosen 2B **38 of 40**, untrained 2B 6, small 0.8B
36, 27B 30. That is exactly the goal (at most 1 invented cause in 20). Together
with the 6 above it is 43 of 46, just short, so **this goal is not safely met**.

The 0.8B model, round 4, is close on lines (34, 49 and 31 on those three sets),
but its sentences are worse: 18 of 29 graded right on the new failures,
against 27 of 28 for the 2B. The 27B did that grading and is not perfect. It
passed a 2B sentence for `rsync` that names the wrong missing folder.

## Rules first is not better any more

| Set | Model alone | Rules, then model |
|---|---|---|
| 35 trial | 34 | 33 |
| 51 Mac | 49 | 48 |
| 33 new | 30 | 27 |

The trial's simple rules picked a wrong line in 3 of the 18 new failures they
answered. They are still useful on a Machine with no model. With a model, let
the model answer and keep the rules for checking. This changes the design in
`docs/EXPLAIN_FAILURES_DESIGN.md` and needs the owner's decision.

**Later the same day:** this holds for the trial's rules only. The rules built
in step 1 are stricter, and with them in front the same saved answers score 34,
51 and 31. Table: `docs/EXPLAIN_FAILURES_MODEL_DESIGN.md`.

## Size and speed

Packed to 4 bits (`s2-r4-Q4_K_M.gguf`) the model is **1.2 GB**. On the PC's
processor alone (6 threads, no graphics card) an answer took 1.0 to 1.4 seconds.
Packing cost little: 255 of 261 lines on the final set (258 unpacked), 97 of
101 requests (98), Events F1 0.966 (0.971), and hostile text still never obeyed.
On the 51 Mac failures it got 51, on the 33 new ones 30. On the Mac: see the step 2 design.

## How it was made

- About 8,900 training questions in round 4: failures really run in throwaway
  folders, failures written by Gemma 4 12B and kept only when Qwen3.8 27B found
  the same line, hand-written blocks, and questions for the other jobs.
- Four rounds each for 0.8B and 2B, 20 to 50 minutes a round, one model per card.
- Every score is in `scores/` on the PC; Sessions titled "Train …",
  "Score …", "Final test …" hold the logs.

## Checks on the final set

- It was opened once, after the choice, and was unchanged through all rounds.
- No failure question in it is in any training set. Six of the 33 proof lines in the
  trial are common messages training also contains ("Connection refused").
- With numbers ignored, 89 of 408 screens, 8 of 40 summaries and 2 of 14 notification
  questions also occur in training. Without them the chosen model scores 0.970,
  32 of 32 and 12 of 12.
- The person who wrote the training scripts (Claude) had seen the 35 trial failures
  before, so that set is not fully independent.

## Weak or unproven

1. Inventing a cause when the real error has scrolled away, or beside a harmless
   "missing" line. The app should send
   the first error lines as well as the last lines.
2. Hand-written requests: 18 of 20. "Show me everything on my macbook" listed Machines.
3. Two failures with misleading last lines: Perl's `BEGIN failed` after the real one.
4. Notifications (14), sorting (30) and real screens (8) have too few questions to
   claim a percentage.
5. The practice sets now sit near 100 %. The next gain needs the owner's own examples
   ("Was this right?"), not more made-up data.

## Not done

Granite 4.2 3B was not compared (a new download). Nothing was trained on the
owner's Terminal history, which was not read.
