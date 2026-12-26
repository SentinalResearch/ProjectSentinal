# Job queue, steps J3 to J5: run the list, step aside, one board

Status: **approved by the owner 2026-12-26**, with all seven recommended
decisions (at the end). **J3 and J4 are built;** J5 is not. This fills in the steps that
`docs/JOB_QUEUE_DESIGN.md` (approved 2026-12-24) only outlines. Its principles and its six decisions stay as they are. Where the
code asked for a different way than that document says, this one says so.

J5 still needs its own approval; the owner approved J4 on 2026-12-26. The owner started J3 on 2026-12-26
without waiting for the weeks of use of J1, so the numbers marked *(measure)*
are careful guesses until use corrects them.

## In short

| Step | You get | Sentinal may do by itself |
|---|---|---|
| **J3 Queue** | You approve tonight's list once; it runs in order; one summary in the morning | Start the approved Jobs, retry them, stop one at the time limit you set |
| **J4 Pause** | A **Pause** button, and **I'm using this** to clear the GPU for you | Pause a Job when nothing is lost by it |
| **J5 Both Machines** | One board with a lane for each Machine, and Jobs for "any" Machine | Choose the Machine for an "any" Job, before you approve |

## What the code says (read 2026-12-26, `bdef149`)

| Finding | What it means |
|---|---|
| A Job runs as `exec <shell> -c <command>`, so no interactive shell is above it | Freezing works: there is no shell that would notice and take the terminal back |
| A process that left the Job's process group is found by the Session ID in its environment (`jobs/host.rs`) | The same search finds what to freeze |
| The keeper signals one process group only, and one from an older version silently ignores a signal it does not know | **The daemon freezes the processes itself.** The approved design planned new keeper signals; they are not needed |
| A notification must name an Event and a Session (`NotificationIntent`) | The evening and morning messages have neither, so they need a new kind |
| `Store::jobs` fails for the whole list if one Job has a state it does not know | After going back to an older version, **no Job would be shown**. See "Before J3" |
| Nothing in the workspace knows the local time zone | "9 pm" needs a decision (D4) |
| `Job` has one `session_id` | Retries and resumes need a list of runs |
| Jobs have no projection; the page asks each Machine every 5 seconds | A Machine that is away shows nothing. J5 changes that |

### Before J3: a small fix in 2.15.1

The list of Jobs skips, and logs, a Job that this version cannot read, as the
list of Sessions already does. So going back from a later version to 2.15.1
shows the other Jobs, and not an error. A Job that waits for a skipped one
keeps waiting.

---

# J3: the list runs by itself

## Tonight's list

```
Tonight on the PC                                   [Hands off]
 1  train-qwen     20 GB   about 4 h     ready
 2  eval-set-2      8 GB   about 1 h     ready, after train-qwen
 3  train-small    12 GB   time unknown  ready
    About 5 h, and one Job of unknown length
Not in the list
    train-vision                         dataset folder not found

[Start this list]   [Change]   [Not tonight]
```

You can start a list at any time, not only in the evening. **Start** on a
single Job stays, and works as in J2.

### What an approval is

Pressing **Start this list** stores, on the Machine that owns the Jobs:

- the Jobs, in that order;
- for each one, a fingerprint of the command, folder, inputs, limits and code
  version you saw;
- when it ends: at the morning time (8:00). After that nothing more starts; a
  running Job goes on.

Before each start the daemon runs all of J2's checks again and compares the
fingerprint. If they differ, that Job is held and the next one is tried.
**Adding, changing or reordering a Job does not change what was approved.** The
page then shows "not in tonight's list", with a button to approve the new one.
There is at most one approved list on a Machine; a new one replaces it.

If the page you press on is out of date, the daemon refuses, shows the list as
it is now, and starts nothing.

In the terminal, `sentinal job run` shows the list and `--yes` approves it. It
ends after `--hours`, 12 without it; the web page uses the next 8:00 that
leaves at least two hours.

### Which Job is next

The first one in the order that can start now. The queue looks again when a
Job ends, and every 30 seconds while it waits.

| Why it cannot start now | What happens |
|---|---|
| GPU memory in use, or held by something unknown | Waits, names it, and tries the next Job that fits |
| It waits for a Job that is not done yet | Waits |
| A Job it depends on failed | Held; independent Jobs go on |
| Code, folder or input changed | Held for you |
| Less than 5 GB of disk free | Waits; every Job on that disk meets the same |

A Job is not started right after another one ends, but once the GPU memory has
stayed free for 10 seconds *(measure)*.

## Failures, retries and the time limit

Three new optional fields in a Job: `retries` (0 to 5, normally 0),
`time_limit`, and `ask_first` ("ask me everything").

- **A retry** is a new run in a new Session, one minute later, with the same
  fingerprint. A Job that fails within 30 seconds is not retried: the same
  mistake would repeat at once.
- **At the time limit** Sentinal sends INT, waits 30 seconds, sends TERM, waits
  10, then KILL. The Job is `FAILED`, "stopped at its limit of 12 h". You set
  that limit yourself, so it is not a question.
- A Job without a limit that takes more than three times its usual time is
  mentioned once. It is not stopped.

As built (J3.2):

- `retries` is 1 to 5 or left out, and `time_limit_ms` is 1 minute to 30 days.
  `ask_first` moves to J3.3, because it needs the messages.
- Only a failure of the command itself is tried again: not a run stopped at
  its limit, one whose terminal somebody closed, or one a restart ended.
- While a Job waits for its next run, the others of the list go on.
- A retry belongs to the approval that allowed it. When the list is over, its
  waiting retries are too. After a **Start** by hand a retry is kept 12 hours.
- The limit counts until nothing of the Job is left, so it also ends a process
  the command left behind.
- The PC has two GPUs, and a check for "enough free memory" on either says
  nothing about which one the program takes. With more than one, a Job that
  names its GPU memory sees only the one with the most free memory.

`Job` gains `runs`: for each one its Session, start, end, exit code and the
reason it ended. `session_id` stays the newest, for older clients.

## Hands off

One switch for each Machine. While it is on, the queue starts, retries, pauses
and stops nothing, and running work is left alone. It survives a restart, and
only you turn it off. **Start** on a single Job still works, because that is
you.

## Messages

| When | What | Needs an answer |
|---|---|---|
| 21:00, if Jobs wait and no list is approved | "3 Jobs ready on the PC, 1 needs attention" | No; without one nothing starts |
| At once | A question (below) | Yes |
| 8:00, if a list ran | "2 done, 1 failed. Waiting for you: train-vision" | No |

Nothing else is sent. A Job of the list that fails at 3 am waits for the
morning, unless `ask_first` is set. The ordinary "Command failed"
notification is switched off for Jobs of an approved list, or you would get
both.

A tap opens the Jobs page. **A notification never approves a list by itself:**
you should see what you are starting.

A message carries counts and Job names, never a command or a path. It needs a
new kind of notification without a Session. A worker sends it only to a
control that says it understands it, because an older one refuses the message.

**As built (J3.3, 2026-12-26):**

- A question is sent when it has been open for 30 seconds, not at once. The
  owner who sits in front of the page has answered by then.
- The evening message is sent within 30 minutes of its time or not at all. The
  summary is sent up to 4 hours late, because the Machine may have slept. Both
  come once, also after a restart.
- The summary covers what has ended since the last one, so a list over two days
  gives two. It counts what is done, failed, still running and not finished,
  and names at most three Jobs that wait for the owner. A Job started by hand
  is not in it.
- "Command failed" and "Command finished" are kept back only while the summary
  is on and can be sent. A question on the screen and a stalled Job are still
  told at once.
- A name made from the command, which is what a Job without a name gets, or
  with a `/` in it is sent as "Job 7".
- `ask_first` asks at the time limit instead of stopping, always asks before it
  makes room for the owner, and tells at once how the Job ended. **Let it run
  on** lifts the limit for that run. Such a Job cannot have retries.
- The times are on the Jobs page and in `sentinal job messages`, for each
  Machine on its own clock. Questions have no switch.
- With ntfy the message goes there. In the iPhone app a tap opens the app,
  which has no Jobs screen yet.

## Questions

A question belongs to one Job and has an ID, so that a late tap on an old one
does nothing, as with `ANSWER_PROMPT` today:

```
train-qwen: stop it?
At risk:      6 h of work. No checkpoint was found.
Sentinal:     keep it running
No answer:    it keeps running
[Keep running]   [Stop it]
```

J3 asks only for `ask_first` Jobs. J4 brings most of the questions.

## After a restart

An approved list is stored, so it goes on after a restart of the daemon or the
Machine, if its end has not come. The approved recovery table applies to each
Job. If one Job is held because it is unsure whether it started, **the list
stops there**: two copies of a training run are worse than a lost night.

If the clock jumped, for example after sleep, the queue compares only with the
stored end time and does not catch up on missed evenings.

## Keeping the Machine awake

While a list runs or a Job is active, the daemon runs the system's own tool,
and ends it afterwards:

- **Mac:** `caffeinate -i`. A closed lid still sleeps; the page says so.
- **Linux:** `systemd-inhibit --what=idle`. Tried on the owner's PC on
  2026-12-26: `--what=sleep` is refused to a service, and `idle` is allowed. It
  is also the better one, because it never stops you from suspending the PC.

If that fails, the list still runs and carries the note "This Machine may fall
asleep".

## Building J3

| Slice | What | Useful alone |
|---|---|---|
| **J3.1** | Approve and run a list; Hands off; staying awake; recovery | yes |
| **J3.2** | Retries, time limit, runs | yes |
| **J3.3** | Evening and morning messages, their times in Settings | yes |

New requests: `APPROVE_JOB_LIST`, `END_JOB_LIST`, `SET_HANDS_OFF`,
`ANSWER_JOB`. `JOBS` gains the list, the switch and the open question; all are
empty from an older daemon. A migration adds a table for the approved list. A
new module holds the deciding as a plain function: *Jobs, list, memory, time*
in, *next step* out.

**Demo:** approve three Jobs, of which the second fails, and close the laptop.
In the morning the first and third are done and one summary has arrived. During
the first Job, restart the daemon: nothing starts twice.

---

# J4: pause, and "I'm using this"

## Pausing one Job

The Job's page shows only what is possible, and what it costs:

```
Pause train-qwen
( ) After the next checkpoint   about 12 min, loses a minute at most
( ) Now                         loses 38 min of work
( ) Freeze                      at once, but keeps 20 GB of GPU memory
```

Two new optional fields: `resume`, the command that carries on from a
checkpoint, and `checkpoints`, the folder it saves to. Without `resume`, the
first line is not offered. Without `checkpoints`, Sentinal looks in the
Job's folder, as J1 does.

### Method A: stop after a checkpoint

1. Write `PAUSING`, with the method and the newest checkpoint known.
2. Wait for a **new** checkpoint, unless the newest one is less than a minute
   old. It is complete when it has not changed for 10 seconds and no process
   of the Job has it open for writing. If that cannot be read, the page says
   "unknown" and asks.
3. Send INT to the Job's process group, and wait up to 2 minutes *(measure)*:
   many programs save once more. The Job can choose TERM instead.
4. Not ended? **Ask** before going further. KILL can damage a file that is
   being written.
5. Check that no process is left and that the GPU memory is free. Then
   `PAUSED`, with the checkpoint and the time.

A program stopped this way often exits with an error code; that is expected
and not a failure. If the program ended by itself before the signal, its exit
code counts as usual. If it ended with 0 after the signal, it is `DONE` only
if its proof file is there and new; otherwise it is `PAUSED`.

**Resume** runs `resume` in a new Session, after all the checks of a start.
Changed code or a missing checkpoint holds it and asks. The Job stays
`RESUMING` until progress is seen. If the progress is clearly lower than at
the pause, the page warns: *"It seems to have started again from the
beginning."* Sentinal stops nothing and deletes no checkpoint.

### Method B: freeze

1. Write `PAUSING` with every process: its PID and start time.
2. Send STOP to each one, parents first. Look again until no new process
   appears, at most five times; otherwise wake them all and say it failed.
3. `PAUSED`, "still holding 20 GB".

Waking sends CONT to exactly the processes written down that are still the
same ones. Limits the page states: a program in Docker is not below the Job
and cannot be frozen; connections may time out; a restart of the Machine loses
the Job. Ending a frozen Job needs CONT after the signal, or it never arrives.

### While it is paused

Paused time does not count in the usual time or the time limit, and no
"possibly stalled" is raised. A Job stopped by method A makes room for others.
A frozen one does not: it is still in memory, so nothing else starts beside
it.

## I'm using this

One button for each Machine: on the Machine page, the Jobs page and the phone.

```
        I'm using this          GPU free, model up
 QUEUE ───────────────▶ CLEARING ───────────────▶ YOURS
   ▲                        │ cannot clear          │ I'm done
   │                        ▼                       ▼
   │                  asks, and says why       GIVING BACK
   └────────────────────────────────────────────────┘
```

**Clearing.** The queue starts nothing new. If a Job uses the GPU:

| The Job | What happens |
|---|---|
| Has `resume`, and a checkpoint is expected soon | Method A, with the time shown: "GPU free in about 12 min" |
| The same, but the wait is long | You choose: wait, stop now and lose N minutes, or freeze |
| Has no way to resume | **Asks.** Freeze is offered only if your model fits into what is left |
| Is just starting or finishing | Waits for that step to end |

Jobs that use no GPU keep running, unless you turn that off in the settings.

**Yours.** Once the memory is really free, Sentinal starts your coding model
from a Recipe you chose for this Machine. If you chose none, it only clears
the GPU. If something Sentinal did not start holds the memory, it is named and
left alone.

**I'm done.** The model gets time to finish its current request: Sentinal waits
until the GPU has been idle for 10 seconds, at most one minute *(measure)*,
and then sends INT. When the memory is free again, the Job resumes, and so
does tonight's list if its end has not come. If the model does not end, Sentinal asks.

**If you forget:** one reminder after 2 hours without GPU use. It never gives
the Machine back by itself. "Yours" survives a restart.

**You did something by hand?** If you resume the Job yourself or stop the
model, the queue writes that down, shows it, and does not undo it.

## Building J4

| Slice | What |
|---|---|
| **J4.1** | Freeze and wake, with recovery |
| **J4.2** | `resume` and `checkpoints`; stop after a checkpoint; questions |
| **J4.3** | I'm using this, I'm done, the Recipe, the reminder |

New states on the wire: `PAUSING`, `PAUSED`, `RESUMING`. An older `sentinal`
program cannot read them, so the terminal program must be updated with the
daemon.

Methods C and D stay the separate experiment JX.

As built (2026-12-26):

- `PAUSED` by method A makes room for other Jobs; `PAUSED` by a freeze does
  not. An open list stays open while one of its Jobs is paused, and starts
  nothing in its place that waits for it. A paused Job is resumed by the owner,
  or by **I'm done** when **I'm using this** paused it; never by the list.
- When checkpoints keep changing for 2 minutes with no quiet 10 seconds,
  Sentinal asks. Two short files can be one checkpoint, so it does not guess.
- After a restart, a signal that was written down counts as sent. A second INT
  can end a program that is saving.
- A resume cut short by a restart is held as "may be running", as a start is.
- "Soon" for clearing is 15 minutes. A longer or unknown wait is asked about.
- **Keep it running** as the answer, or resuming the Job by hand while the GPU
  is being cleared, ends "I'm using this".
- If the memory is not free 10 seconds after the pause, the Machine is yours
  and the page says why the model was not started. Nothing else is stopped.
- The model may be left out, and its GPU memory too. Without its size, a Job
  that cannot resume is never offered to be frozen, because nobody knows
  whether both fit.
- The reminder after 2 hours is a message too since J3.3.
- The Recipe and its values are chosen on the web, not in `sentinal job`.
- The native iOS app has no Jobs screen yet; "the phone" is the web page.

Tried on the owner's PC (2026-12-26; two RTX 5060 Ti, driver 595, PyTorch
2.11), with a small CUDA training run beside other work on the same card:

- A frozen run kept its 0.7 GB and did no step. After a killed Sentinal and a
  wake it trained on in the same process.
- A stop after a checkpoint took 8 to 12 seconds and freed all its memory; the
  resumed run read that checkpoint.
- "I'm using this" had a `llama-server` answering on the GPU 22 seconds after
  the press, with a checkpoint every 17 seconds. After "I'm done" the training
  ran again in 19 seconds.
- A `llama-server` that does not find its CUDA libraries runs on the CPU without
  a word, so a model that holds no GPU memory after a minute is mentioned.
- Not tried: a run that fills a card, several GPUs in one Job, and a freeze that
  lasts for hours.

**Demo:** during a training run press **I'm using this** on the phone. After the
next checkpoint the GPU is free and the model answers. Press **I'm done**: the
training continues at the step where it stopped.

---

# J5: both Machines on one board

```
Jobs                                            [Start both lists]
PC                    [I'm using this]    Mac             [I'm using this]
● train-qwen     2 h of about 4 h         ● convert-docs     about 20 min left
1 eval-set-2     about 1 h                1 embed-notes      about 1 h
2 train-small    time unknown             ! index-repo       folder not found

Not placed yet
  summarise-logs  any Machine → Mac: free sooner   [Put on the PC instead]
```

On a phone the lanes are below each other, with those that need you first.

Each Machine still owns and runs its own Jobs, one at a time, so two Jobs can
run at once: one on each.

## A Job for "any" Machine

It waits on the control as a draft, because no Machine owns it yet. The control
never runs it. When you open the board, the control asks each online Machine to
check the draft without adding it, and proposes one:

1. Only Machines that pass every check: folder, program, inputs, and a GPU that
   is large enough **in total**.
2. Of those, the one on which it would be finished first, by usual times. If a
   time is unknown, the one with the shorter list.
3. The reason is shown, and you can choose the other one.

**It is placed when you approve,** and never moves afterwards. If the commits
in the two folders differ, both are shown and you choose, because the results
could differ too. Sentinal copies no files between Machines.

Placing sends the Job with an ID of its own. If the answer is lost and the
control sends it again, the Machine sees that it already has it. So a Job can
never be on two Machines.

`after` works only within one Machine: the files of the first Job are there. An
"any" Job that follows another goes to the same Machine.

## One approval for both

**Start both lists** sends each Machine its own list, with its own fingerprints.
They can answer differently, and the board says so: "PC: approved. Mac: did
not answer, nothing starts there." Afterwards neither Machine needs the other
or the control.

The evening and the morning message become one for all Machines. The control
puts them together, and waits at most two minutes for a Machine that is late.

## A Machine that is away

Today its Jobs disappear from the page. For the board each Machine sends the
control, for each Job, its ID, name, state, times and a **category** of the
reason, such as `GPU_BUSY` or `INPUT_MISSING`. Never the command, folder, file
names or output. The lane then says "Last heard from at 23:10; its approved list
goes on without the control", and its buttons are off.

This is new in the projection. A worker sends it only to a control that says it
understands it.

## Building J5

| Slice | What |
|---|---|
| **J5.1** | The board with lanes, and the last known state of a Machine that is away |
| **J5.2** | One approval and one message for both |
| **J5.3** | Jobs for "any" Machine |

**Demo:** put three Jobs on the board, one for "any". Start both lists, then
turn off the control. Both Machines finish their lists. Turn it on again: the
board shows the results.

---

# For all three

## Security

- Approving, pausing, answering, Hands off and I'm using this need the owner's
  sign-in, as adding a Job does. Agents get none of them. An agent may
  *propose* a Job only after J3 works (D3 of the approved design), and that gets
  its own approval.
- An approval covers a fingerprint, not a name. Whoever changes a script that the
  command calls is noticed only if git tracks it; J2 has the same limit.
- Each step the queue takes is audited with the rule that decided it, such as
  `STARTED`, by list 12, Job 31. No command text.
- Only processes of the Job itself are signalled, matched by PID **and** start
  time, so that a PID given to another program is never hit.

## Testing

The deciding is a plain function, so most tests need no process and no waiting.
Beyond the list in the approved design:

- **J3:** a changed Job, a changed order and an old page start nothing wrong;
  the end time passes during a Job; retries end; Hands off during every state;
  the daemon killed between every pair of steps, and nothing starts twice.
- **J4:** a checkpoint that begins while the signal is sent; a program that
  ignores INT, exits with 0 on INT, or starts a new process during the freeze;
  a PID used again; I'm done pressed twice; the Machine restarted in each state.
- **J5:** the answer to a placement lost; one Machine refuses; the control off
  for the whole night; an older worker on the board.
- **Going back** to the version before, with Jobs in each new state.

**On the owner's PC, by hand:** GPU memory after a stop, after a freeze, and
staying awake without a desktop login. No test here can replace that.

## Decisions

Approved by the owner on 2026-12-26, all seven as recommended.

1. **D1 Three slices for each step,** each committed and tried before the next.
   Recommended: yes.
2. **D2 The list goes on after a restart of the Machine.** Recommended: yes,
   until the end time; it was approved.
3. **D3 Which Job is next:** the first that *can* start, or strictly in order.
   Recommended: the first that can. With strict order, one program left on the
   GPU stops the whole night.
4. **D4 Local time** for 21:00 and 8:00. Recommended: a small time library, which
   needs your approval as a dependency. Without one, the hour would be wrong
   after each clock change until a browser corrects it.
5. **D5 Times:** 21:00, 8:00, and the reminder after 2 hours. Recommended: these,
   all changeable.
6. **D6 I'm using this leaves Jobs without a GPU running.** Recommended: yes.
7. **D7 The old-version fix goes into 2.15.1.** Recommended: yes; it is small and
   makes every later step safer to undo.

## Open questions

- Operating system and GPU of the PC, a typical training command, whether it
  saves checkpoints and can resume: still open from the approved design. **J4
  cannot be finished without them.**
- Which coding model and server, and does it end cleanly on INT?
- Do the PC and the Mac have the same projects in the same folders? If not, "any"
  is of little use, and J5.3 can wait.
