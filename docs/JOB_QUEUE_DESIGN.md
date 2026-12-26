# Job queue: decide what runs next, and step aside when you need the Machine

Status: **approved 2026-12-24** with the six recommended decisions (at the
end). **J1, J2, J3.1, J3.2 and J4 are built** and wait for daily use on the owner's PC;
nothing else is. J3 to J5 in detail (approved 2026-12-26):
`docs/JOB_QUEUE_J3_J5_DESIGN.md`.
Milestone 4.J in `docs/ROADMAP.md`. Points
marked *(agreed)* came from the owner directly in the design conversation.

## The idea in one paragraph

You have a PC and a Mac. You list the work you want done, and Sentinal runs
it one Job after another, overnight if you like. When you sit down to use the
PC, you press **I'm using this**: Sentinal pauses the training safely and
loads your coding model. When you press **I'm done**, it unloads the model
and the training continues. Around 9 pm it asks which Jobs go next and shows
which ones are ready and which need attention.

It schedules work. It does not track experiments: a Job keeps its state, exit
code, duration and logs, and nothing about how good its results were
*(agreed)*.

## Principles

1. **See before acting.** The first step only watches. Observability is the
   top priority *(agreed)*.
2. **Every state has a reason.** "Waiting: needs 20 GB, `llama-server` holds
   14 GB", never only "Waiting".
3. **Unknown is shown as unknown.** Sentinal does not guess that a checkpoint
   is complete or that a GPU is free.
4. **Rules decide, a model explains, the owner approves risk.** The queue
   works with no model running (`AGENTS.md`, golden rule).
5. **No answer means the safe choice:** keep the Job, delete nothing, start
   nothing new.
6. **Your action always wins** *(agreed)*.

## What the code does today (read 2026-12-24, `56ce2a3`)

| Need | Today |
|---|---|
| Start a Command and get its exit code | `sentinal watch --exit -- COMMAND`: the Command replaces the shell and the Session ends `COMPLETED` or `FAILED` |
| Reusable commands | Recipes, optionally tied to one Machine; `RUN_RECIPE` |
| Know a Command ended in a shell | OSC 133 hooks: start, end, exit code, prompt |
| Progress, time left, errors, stalls | Watcher Events and Health |
| Checkpoints | `CHECKPOINT_CREATED`, only from a printed "saving checkpoint" line with a path. It does not check the file |
| GPU memory by process | `nvidia-smi` or NVML, NVIDIA only. The UI does not show it by process yet (`docs/TASKS.md` F5) |
| Survive a daemon restart | Keepers hold the terminal. They do not survive a reboot |
| Signals to a Session | The keeper sends HUP, INT, TERM and KILL to the process group. **There is no stop or continue** |
| Several Machines | Workers own their Sessions; the control routes requests and shows a projection |
| Queue, pause, resume | **None** |

## A Job

The naming rule in `AGENTS.md` forbade `Job`, `Task` and `Run` as synonyms
for existing words. A Job here is a new thing and not a synonym: **one piece of
work that may span several Sessions**, because every resume after a stop is a
new process in a new Session. The owner approved the word (D1).

```toml
name        = "train-qwen"
machine     = "pc"                 # a Machine, or "any"
cwd         = "~/work/qwen"
start       = "python train.py"
resume      = "python train.py --resume latest"   # optional
checkpoints = "./checkpoints"                     # optional
gpu_memory  = "20GB"
after       = ["prepare-data"]     # optional: Jobs that must be DONE first
proof       = "out/model.safetensors"             # optional
retries     = 0
time_limit  = "12h"                # optional
```

This is a sketch, not a wire format. **The program never imports or calls
Sentinal.** A program that saves checkpoints and can resume needs no change.

Two things are fixed when a Job is added:

- **The command.** Changing it makes a new Job that needs approval again.
- **The code version.** The git commit and whether there were uncommitted
  changes. If either differs at start, the Job is held and says so.

### Checks before a Job is accepted

The folder exists, the program is found, named inputs exist, and there is
enough disk space. These run when the Job is added and again before the
evening check-in. An optional trial starts the Job for one minute and stops
it, to catch a crash at startup.

### States

```
QUEUED ──▶ STARTING ──▶ RUNNING ──▶ FINISHING ──▶ DONE
  ▲ │                    │   ▲          └───────▶ FAILED
  │ ▼                    ▼   │
BLOCKED              PAUSING  RESUMING
                         ▼   │
                         PAUSED

CANCELLED: from any state that is not finished, by the owner only.
```

| State | Meaning |
|---|---|
| `QUEUED` | Ready; waiting for its turn |
| `BLOCKED` | Cannot start; always carries the reason |
| `STARTING`, `PAUSING`, `RESUMING` | Sentinal is partway through a step |
| `RUNNING` | Its Session has a live process |
| `PAUSED` | Stopped on purpose; says how, and what it still holds |
| `FINISHING` | The command ended; checking for leftover processes and the proof file |
| `DONE`, `FAILED`, `CANCELLED` | Finished |

"Needs you" is a mark on any state, not a state of its own. A paused Job must
not raise `POSSIBLY_STALLED`, and paused time does not count in its estimate
or its time limit.

### When a Job is done

A Job is `DONE` when its command exits with code 0, no process it started is
left, and the proof file exists if one was named. Any other exit code is
`FAILED`. The terminal gives us this today, with two traps:

- **Pipelines.** `python train.py | tee log.txt` normally returns the exit code
  of `tee`, so a crash looks like success. In bash and zsh the queue turns on
  `pipefail`. For other shells it refuses the pipeline and explains why.
- **Background work.** A command can exit while a process it started still
  runs. `FINISHING` waits for those processes, and shows their names.

A crash is never restarted forever: `retries` defaults to 0, and a Job that
keeps failing is held for the owner. Jobs that depend on it become `BLOCKED`;
independent Jobs go on.

## Who holds the GPU

The first version runs **one Job at a time on one GPU**.

Work started by hand does not go through the queue, so the queue must look
before it starts anything. The Machine page shows each GPU, every process that
holds its memory, and which Session or Job each one belongs to.

- The queue starts a Job only if the free memory covers `gpu_memory`.
- It never stops a process it did not start.
- If GPU memory is in use and no process explains it, the holder is
  **unknown**, and the queue waits and says so.
- On a Mac, the CPU and GPU share memory and there is no per-process GPU
  figure here. The queue uses free system memory, and says that it does.

## Pausing

| Method | Frees GPU memory | Survives a reboot | Needs | First version |
|---|---|---|---|---|
| **A. Stop after a checkpoint** | yes | yes | A `resume` command and checkpoints | **yes** |
| **B. Freeze** (`SIGSTOP`, later `SIGCONT`) | **no** | no | Nothing | **yes** |
| **C. Freeze with GPU memory moved to RAM** | yes | no | Linux, NVIDIA driver 550 or newer | experiment |
| **D. Snapshot to disk** | yes | yes, if the restore works | Linux, NVIDIA, CRIU | experiment |

**A** is the preferred method. Sentinal waits for the next complete checkpoint,
sends the stop signal, waits for the process to end, and checks that the GPU
memory is free. The owner can choose "stop now and lose N minutes" instead of
waiting. A checkpoint counts as complete only when its files have stopped
changing and no process has them open for writing; otherwise its state is
unknown and Sentinal asks.

**B** works for any program, but the Job keeps its GPU memory, so a coding
model may still not fit. The board says "Paused, still holding 20 GB". Every
process of the Job must be frozen, including data loaders that left the
process group. Network connections may time out during a long freeze.

If neither works, Sentinal warns before stopping: "This Job has no checkpoint.
Stopping it loses 6 h of work." **It never stops such a Job by itself.**

### C and D: experiments, not promises

NVIDIA's `cuda-checkpoint` moves a process's GPU memory into RAM and releases
the GPU. CRIU 4.0 or newer with driver 570 or newer can then write the whole
process tree to disk. Reading their documentation (2026-12-24) changed the
plan in one important way:

> **A failed suspend can damage the Job.** NVIDIA's README says the tool does
> not try to keep the process in a good state if an error happens during a
> checkpoint or restore. So "if it fails, wake the Job up and nothing is lost"
> cannot be promised.

- UVM (managed) memory is not supported, and causes exactly such an error.
  Some GPU sharing between processes also is not supported, depending on the
  driver version.
- CRIU's CUDA plugin lists forked processes that never call CUDA as a known
  failure. PyTorch data loaders on Linux often work that way, so the test must
  include them.
- The order is: suspend the GPU side first, then freeze the CPU side. Resume
  reverses it.
- CRIU needs elevated rights, and `sentinald` runs as the user. That needs its
  own security design before any code.
- We know of no equivalent for the Mac.

**What D would need**

| Resource | Estimate |
|---|---|
| Free RAM | The Job's GPU memory, because it passes through RAM |
| Free disk | The Job's RAM + its GPU memory + 20% |
| Time | That size ÷ disk write speed |

A Job with 20 GB of GPU memory and 12 GB of RAM needs about 20 GB of free RAM
and 39 GB of free disk. Shared memory is counted once.

- **Compression:** `zstd`, which the daemon already uses for output logs; no new
  file format. Trained weights may shrink very little, so the space check
  always assumes no compression.
- **Manifest:** Machine, GPU, driver, kernel, a checksum for each part, and the
  files the Job had open. If any of these differ at resume, Sentinal blocks the
  resume, names what changed, and deletes nothing. This is stricter than CRIU
  requires, on purpose.
- **Privacy:** a snapshot holds everything in the Job's memory, including
  keys. It is readable only by the owner and never leaves the Machine.
- **Order of use:** the frozen Job in RAM first, the disk copy only after a
  reboot. The disk copy is kept until the watcher sees new progress.

**Gate.** C and D are offered on a Machine only after a small test Job there
passes: train, pause, resume, compare the loss with an uninterrupted run, and
for D also a reboot in between. A new driver or kernel closes the gate until
the test passes again. If the test fails, we do not build them.

## I'm using this

1. The owner presses the button on the Machine, from any device.
2. The queue starts nothing new, and pauses the running Job by its best
   method. If that would lose progress, it asks first.
3. It checks that the GPU memory is really free.
4. It starts the owner's coding model from a Recipe.
5. On **I'm done**, the model finishes its current request, unloads, and the
   GPU memory is checked again *(agreed)*. Only then does the Job resume.

If the owner forgets to press **I'm done**, Sentinal sends one reminder. It
never resumes by itself in the first version.

**Hands off** is a separate switch: the queue takes no action at all, and
leaves running work alone. If the owner kills, stops or resumes something by
hand, the queue records it and does not undo it.

## The evening check-in *(agreed)*

Around 9 pm, in the Machine's time, if the queue is not empty:

```
Tonight on the PC
Ready            1 train-qwen     about 4 h
                 2 eval-set-2     about 1 h
                 3 train-small    time unknown
Needs attention    train-vision   dataset folder not found
Running now        finetune-a     about 40 min left

[Start this order]   [Change order]   [Not tonight]
```

- **One approval covers that exact list for that night.** A changed or new Job
  is not covered.
- A failed Job is held, and the next independent one starts.
- **No answer: nothing new starts.** A setting can change this to "run the
  ready ones".
- In the morning, one summary: finished, failed, and waiting for you.
- The time can be changed, and an empty queue sends nothing.
- A Job without an earlier duration says "time unknown".

## What it asks, and what it just does

| Decision | Default |
|---|---|
| Start the next Job on an approved list | does it, reports it |
| Pause for **I'm using this**, with no progress lost | does it, reports it |
| Retry a failed Job | follows that Job's `retries` |
| Stop a Job that has no checkpoint | **asks** |
| Resume after something changed | **asks** |
| Delete a checkpoint or snapshot | **asks** |
| Anything, for a Job marked "ask me everything" | **asks** |

A question shows what is at risk, what Sentinal recommends, and what happens
with no answer. Questions are sent at once; routine news waits for the morning
summary *(agreed)*.

**The intelligence layer** may explain and suggest ("Loss has been flat for
2 h. Stop it?"), as Events marked as inferred. It never starts, pauses, stops
or approves anything. This keeps `docs/PLAN_V2_AI.md` §3 and §4 as they are.

## Which Machine decides

**Each Machine owns its own Jobs**, as it owns its Sessions today. The queue
runs in `sentinald`. The control only sends the owner's requests and shows the
result.

- If the link drops, a Machine keeps running its approved list. No Job can
  start twice, because only its owning Machine can start it.
- "any" is resolved to one Machine when the owner approves the list, and stays
  there.
- A Job that has started never moves to another Machine.
- The projection to the control carries the Job name, state and reason
  category. It never carries the command, folder or output, as for Sessions.

## Surviving a crash or a reboot

Every step is written to SQLite **before** it is done, then marked finished.
On start, the daemon compares what it wrote with what is really running:

| It finds | It does |
|---|---|
| `RUNNING`, process alive (a keeper held it) | carries on |
| `RUNNING`, process gone, has a checkpoint and `resume` | `PAUSED`; offers to resume |
| `RUNNING`, process gone, no checkpoint | `FAILED`, "the Machine restarted" |
| `STARTING`, no process | back to `QUEUED` |
| `STARTING`, unsure whether it started | held for the owner; never started twice |
| `PAUSING`, process alive | `RUNNING` if it was not stopped yet; otherwise finishes the step |
| `PAUSED` by freeze, process gone | `FAILED`, "lost in the restart" |
| `RESUMING`, process alive | `RUNNING` once progress is seen |

A process is matched by PID, owner and start time, as adopted Sessions are.
The Machine must stay awake while a Job runs; how to do that on each system is
an open question.

## Security

Adding a Job means running a command later, when nobody may be watching. It
is as powerful as opening a terminal.

- Adding, approving, pausing and cancelling need the owner's sign-in and are
  enforced in the daemon.
- What was approved is stored with the Job, and the daemon refuses to start
  anything that differs.
- Every action is audited: when, what, why, and whether the owner or a rule
  decided it. The command text stays out of the audit log.
- Program output can move a Job's progress. It can never add, start or approve
  a Job.
- Coding agents may at most *propose* a Job, which waits for the owner (D3).

## Build order

Each step is useful alone, and each needs its own approval.

| Step | What | Controls anything? |
|---|---|---|
| **J1 Watch** | GPU holders by process (F5); checkpoints seen; for each running Command, "can this be paused safely?" with the reason | no |
| **J2 List** | Jobs, checks before accepting, order, the evening list. The owner presses start for each Job | only on a press |
| **J3 Queue** | Approved lists run by themselves; states, recovery, retries, morning summary, **Hands off** | starts Jobs |
| **J4 Pause** | Methods A and B, **I'm using this** | pauses Jobs |
| **J5 Both Machines** | One board with a lane for each Machine; "any" | same as J4 |
| **JX** | Test of C and D on the owner's PC, at any time | a test Job only |

**What J1 does (2026-12-24).** The Machine page has two new cards:

- *GPU memory*: each GPU, the processes using it with their command lines
  (secrets hidden), their Session if any, and memory that no visible process
  explains. NVIDIA only.
- *Can it be paused safely?*, for running Commands that use a GPU or look like
  training. Every 15 s it looks below the Command's folder for model files
  (`.pt`, `.pth`, `.ckpt`, `.safetensors`, `.keras`) changed since the Command
  started. Files in a `checkpoint-N` folder are one checkpoint, and one is
  called saved after 10 s without a change.

Its limits, to watch for during the trial: checkpoints saved outside the
Command's folder are not found and read as "No"; a model file that is not a
checkpoint counts as one; a Command started in the home folder is "Unknown";
and it never knows whether a program can resume, so the best answer is
"Probably".

**What J2 does (2026-12-25).** The Jobs page (`/app/jobs`) lists each online
Machine's Jobs under *Running now*, *Ready*, *Needs attention* and *Finished*.
That page is the evening list. Nothing starts without a press on Start.

- A Job is a command, a folder, and if wanted: GPU memory, files it needs, a
  file that proves it worked, and Jobs that must be done first.
- Checked when added, on *Check again*, and once more at Start: the folder,
  the program, the inputs, 5 GB of free disk, and the git commit. Changed
  code holds a Job until the owner accepts it.
- At Start its GPU memory must be free, or the holder is named. One Job runs
  at a time on each Machine.
- It runs in an ordinary Session. It is `STARTING` until the shell reports
  that the command began, `FINISHING` while a process it left still runs, and
  `DONE` only with exit code 0 and its proof file. In a pipeline any failure
  counts.
- A start cut short by a restart is held and never repeated by itself. A
  running Job survives a restart, as its Session does.

**From the terminal:** `sentinal job` does the same on this Machine, or with
`--machine` on another one through the control (`docs/CLI.md`, *job*). Without
a terminal it only reads, so a coding agent does not add or start a Job by
mistake (D3). That is a guard, not a security boundary: a program running as
the owner can open a terminal of its own.

Its limits:

- No 9 pm reminder and no automatic start; both belong to J3. `retries`,
  `time_limit`, `resume` and `checkpoints` are left out until something uses
  them, and so is the optional one-minute trial.
- A program found only by the interactive shell (conda, an alias) is a note,
  not a stop: Sentinal cannot know before running it.
- Changes in untracked files are not seen as changed code.
- On a Mac, one of Apple's own programs that also left its terminal session
  is not seen as still running.
- fish Jobs cannot use a pipeline, because fish hides an early failure in it.

After J1, use it for one to two weeks before building J3. It should answer:

- How long do real Jobs run, and how much GPU memory do they use?
- How many save checkpoints, how often, and can they resume?
- How often is the GPU needed while a Job is running?
- How often is the GPU holder unknown?

**What would change:** new wire types and fixtures in `crates/protocol`, a new
migration in `crates/store`, a queue module in `crates/daemon`, and stop and
continue signals in the keeper protocol (J4). No new dependency is expected
for J1 to J5.

## Testing

The queue takes its clock, its GPU reading and its process control as inputs,
so its tests are fast and need no GPU. It must pass these before J3 or J4 is
called done:

- A Job that crashes at once, hangs, or ignores the stop signal.
- A Job that exits 0 but leaves a process behind, or has no proof file.
- A failing command hidden by a pipeline.
- A full disk, and a checkpoint that is only half written.
- The daemon killed between every pair of steps in starting, pausing and
  resuming: no Job lost and none started twice.
- GPU memory taken by another process just before a start.
- The link to the control lost during an approved list.
- The owner killing a Job by hand while the queue is pausing it.
- A Job edited after it was approved: refused.

## Left out on purpose

Sprints and story points, comparing results, automatic idle detection, several
GPUs, sharing one GPU between Jobs, moving a started Job, priorities beyond
the order of the list, and cost tracking.

## Decisions

Approved by the owner on 2026-12-24, all six as recommended.

1. **D1 The word "Job"** is in the vocabulary in `AGENTS.md`: one piece of work
   over several Sessions.
2. **D2 J1 comes first.** It controls nothing.
3. **D3 Coding agents** may propose Jobs for the owner to approve, and only
   once J3 works. They never start one.
4. **D4 No answer at 9 pm** means nothing new starts.
5. **D5 Snapshots** (C and D) stay an experiment behind the test, because a
   failed suspend can damage the Job.
6. **D6 Roadmap:** Milestone 4.J. J1 is next; the native iOS app (4.N) stays
   open beside it.

## Open questions

- **The PC's operating system and GPU.** C and D need Linux with an NVIDIA
  card. Under Windows or WSL, even GPU memory by process may be missing.
- **One typical training command**, and whether it saves checkpoints and can
  resume.
- Which coding model and server are used, and can the server finish its
  current request before it stops?
- How to keep each Machine awake during a Job.
- Which stop signal suits most training programs, `INT` or `TERM`? It is
  probably a setting for each Job.

## Sources

- NVIDIA `cuda-checkpoint` README: <https://github.com/NVIDIA/cuda-checkpoint>
- CRIU CUDA plugin README:
  <https://github.com/checkpoint-restore/criu/tree/criu-dev/plugins/cuda>
