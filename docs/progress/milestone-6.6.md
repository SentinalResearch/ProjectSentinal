# Milestone 6.6, step 1: explain failures by fixed rules

Date: 2026-12-26. Design: `docs/EXPLAIN_FAILURES_DESIGN.md`. No model is used.

## What it does

When a Command in a FULL Session ends with an error, the daemon names one of
eleven reasons, or says that the output does not say why. It saves the reason,
the output line that proves it and the options that changed since the Command
last worked. The Session page and History show all of it on desktop and phone,
`sentinal why` prints it, and the dashboard and push get the reason only.

## How often it is right

| Set | Failures with a cause | Named | Right line |
|---|---:|---:|---:|
| Seen while writing the rules | 60 | 51 | 51 |
| Not used while writing them | 44 | 32 | 32 |

The goal was 95 % of at least 50 failures, 30 of them unseen. Two limits: the
author had met the second set in earlier work, so "not used" is weaker than
"never seen", and the logs were made for testing rather than taken from the
owner's work. On the 21 it did not name, it gave no reason instead of a wrong one.

## Tried for real

A throwaway daemon with a real zsh, 13 Commands: GPU memory (a script printing
the CUDA message) with the changed batch size, a missing Python module, a
missing file, a C compiler error, an unknown program, `kill -9`, `git push`
outside a repository, an exit 4 with no output, and `grep` with no match and
Ctrl-C, which are rightly not explained. All as expected.

## Worth knowing

- A quick Command's last lines arrive together with its end. `OscParser` now
  says where in the output each shell signal was, so they are not lost.
- Migration `021`. J3's branch (`e4b77b9`) also adds a `021`; it lands later, so
  its approved Job lists must become `022`. Git shows a conflict in
  `MIGRATIONS` when the two meet.
- `ShellSignal` offsets, `Command.failure`, `reason` on Command-finished Events
  and `RATE_FAILURE` are all optional for older clients; the protocol version
  stays 1.

## Not done

- The owner has not yet seen a real failure explained on the PC.
- Step 2 is not yet judged on the owner's own answers.

## Step 2: a local model for the rest

Design, changes and numbers: `docs/EXPLAIN_FAILURES_MODEL_DESIGN.md`.

- `sentinal think on --model FILE`, `off`, `status`, per Machine; off by default.
- The model only returns a line number. The page shows that line as a guess, with
  a dashed ring; notifications and the dashboard never show it.
- The daemon also keeps up to five early lines that look like errors.
- New on the local socket only: `SET_THINK`, `GET_THINK`, `NEXT_FAILURE`,
  `ANSWER_FAILURE`. `FailureSource` gains `MODEL`, which older clients read as
  `OTHER`. No migration.
- Tried for real with the packed model on the Mac, also with `kill -9` on the
  daemon while the model was loaded: nothing was left running.
- Not tried on the PC or another Linux Machine.

## Found on the way: a second start touched the database

`sentinald --help` used to start the daemon, and a second daemon opened and
migrated the database before it noticed the running one. Now the local socket is
taken before anything is opened, and only a call without arguments starts the
daemon (`crates/daemon/tests/second_start.rs`). Migrations `020` and `021` are
already on the owner's Mac this way, so neither file may change.
