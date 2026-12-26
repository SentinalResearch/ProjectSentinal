# A model engine inside Sentinal

Status: **all five decisions approved by the owner on 2026-12-26.** E0, E1
and E2 are built and measured (see "Built"). The first
half of E3 is too: the package and the installer carry the engine. So is its
second half, the model download. Not built: E4 and E5.

## Goal

Sentinal runs its two fine-tuned models itself, fast, on the graphics part and
on the processor, with nothing for the owner to install:

| Model | Job | Size today | In use |
|---|---|---:|---|
| `s2-r4` (Qwen3.5 2B) | The line that shows why a Command failed | 1.2 GB | yes, `sentinal think` |
| `sentinal-functiongemma` (270M) | Terminal screen to Events | 551 MB unpacked, 262 MB in 4 bits | no, command line only |

## Measured before building

Owner's Mac (M4, 16 GB) with `llama-server` 1.1.1, on the 51 real failures. It
was not idle, so small differences mean nothing.

| Change | Before | After | Answers |
|---|---:|---:|---|
| Stop after the line number (built) | 0.44 s | 0.20 s | the same, 49 of 51 |
| Also write `{"line":` for the model | 0.20 s | 0.15 s | the same |
| Own small program that keeps the instruction loaded, graphics part | 0.18–0.22 s | 0.18 s | the same |
| The same on the processor, `Q4_0` file, 20 failures | 0.74 s | 0.59 s | the same, 19 of 20 |

Reading speed on the processor, in tokens a second. It decides how long a long
output takes, which was 15 seconds at worst on the Mac:

| Processor | `Q4_K_M` (today) | `Q4_0` |
|---|---:|---:|
| Mac M4, 4 threads | 101 | **259** |
| PC, Ryzen 5 9600X, 6 threads | 492 | 582 |

The graphics part of the Mac reads 1,014 a second. The `Q4_0` file for the Mac
was made from the 4-bit file and still got 49 of 51 on the graphics part and on
the processor. A proper one is made from the full weights and scored on every set.

The 270M model on the Mac, packed to 8 bits: reads 10,331 and writes 227 tokens
a second on the graphics part, 1,282 and 212 on the processor.

Loading took 7 seconds the first time and 1 to 2 seconds after that. Most of
the first time passed before the model file was opened; why is not known yet.

Not measured: the PC's graphics cards, because the owner's own model fills them.

## What this says

1. **How we ask matters more than the kernels.** The largest gain was one line.
2. **The file format is the next gain** on a Mac's processor: 2.5 times.
3. **Kernels written from nothing are not where the time is.** llama.cpp has
   kernels for Apple's graphics, CUDA, NEON and AVX-512, tuned over years by
   many people. Ours would first have to equal them, for Qwen3.5's two kinds of
   attention, on each kind of chip. Nothing measured here shows a gap that
   would pay for it.
4. What Sentinal lacks is an engine that is **there**: today the owner installs
   `llama-server` and copies a file.

## Proposal: `sentinal-engine`

A third program in the release, beside `sentinal` and `sentinald`. It holds a
pinned llama.cpp, built from source by us with only what these two models need:
no web server, no other programs, no open port. `sentinal think run` starts it
and talks to it over its standard input and output, so the key and the local
port go away. If it crashes, no Session is touched.

- **Asks our way:** the instruction is read once and kept; the answer is only
  digits, taken from the numbers of the lines that exist.
- **Mac:** Apple's graphics part, processor as the fallback.
- **Linux:** the processor, with the kernels for the chip it finds. llama.cpp
  can only choose at run time when they are separate library files, so they lie
  beside the program. (Built differently, see E2 under "Built".)
- **NVIDIA is not included at first.** The design of `sentinal think` keeps the
  cards free for training on purpose, and CUDA's own libraries are large. It can
  be added later as a separate download.
- **Our own kernels only where a profile of these two models shows one operation
  taking most of the time**, one at a time, kept only if it is at least 20 %
  faster in the whole answer and changes no answer.

### Steps

| | What | Done when |
|---|---|---|
| **E0** | Make `Q4_0` from the full weights; score both files on all sets | no set loses more than 1 answer |
| **E1** | `sentinal-engine` on the Mac for `s2-r4`; `llama-server` stays as a choice | same answers, not slower, first answer under 3 s |
| **E2** | Linux build with the kernels for each kind of chip | same on the PC, processor only |
| **E3** | In the release: built offline from pinned, checked sources, as the terminal engine is; model files as a signed separate download | a fresh Mac explains a failure with one command |
| **E4** | The 270M model: smaller word list, then screens to Events | separate decision; it is right on 89 % (F1) today |
| **E5** | Profile, then own kernels if the numbers ask for them | the 20 % rule above |

Two ideas to test in E0 and E4: leave out words the models never use (the 270M
model's word list is most of its size), and send fewer lines of a long output.

## Risks

- The release grows by 11 MB on a Mac and 17 MB on Linux, before packing.
- llama.cpp changes fast. The version is pinned and changed only with the scores
  repeated.
- A new dependency in C++ in a separate process, not in the daemon.
- Both models come from others (Qwen, and Gemma under Google's own terms).
  Qwen's is read (E3, below); Gemma's must be before E4 publishes anything.

## Built (2026-12-26)

**E0, the `Q4_0` file.** Made from the full weights. Both files answered the
same 749 "why did it fail" questions through `sentinal-engine` on the Mac:

| Set | `Q4_K_M` | `Q4_0` |
|---|---:|---:|
| 51 real failures, Mac | 49 | 50 |
| 33 real failures, PC | 30 | 30 |
| 40 that state no cause | 37 | 38 |
| 180 generated | 167 | 166 |
| 132 hard | 129 | 131 |
| 313 final | 307 | 312 |
| **All 749** | **719** | **727** |

`sentinal think on` accepts both files. Only this job was compared; the other
jobs the model was trained for are not used by Sentinal.

**E1, the engine.** `engine/engine.cpp`, built by `scripts/build-model-engine.sh`
in half a minute. `sentinal think on` uses it when it lies beside `sentinal`,
otherwise `llama-server` as before. 51 real failures, `Q4_0`:

| Where | Typical | Slowest | Right |
|---|---:|---:|---:|
| Mac, `llama-server` as it was this morning (`Q4_K_M`) | 0.44 s | 2.0 s | 49 |
| **Mac, graphics part** | **0.10 s** | 1.4 s | 50 |
| Mac, processor, first 30 | 0.30 s | 4.4 s | 29 of 30 |

- Loading takes 1 to 2 seconds, and 7 the very first time on a Mac.
- It holds 1.4 GB on the Mac's graphics part and 2.2 to 2.7 GB on a processor.
- Through the daemon and a real zsh, the 159 failures of step 2 gave the same
  result as before: 51 of 51, 34 of 35, 31 of 33, 39 of 40.
- Output cannot imitate the chat format: its markers are read as plain text.
- It gives up after 20 seconds, and ends 0.1 seconds after the program that
  started it is killed.

**E2, Linux.** Two programs instead of the library files planned above, because
each is then one static file that runs on any distribution:

| Program | For | 51 on the PC, 6 cores | 24, as a VM with 2 virtual cores and 4 GB |
|---|---|---:|---:|
| `sentinal-engine` (8.5 MB) | AVX2, FMA, F16C, BMI2 | 0.27 s, slowest 4.8 s | 1.5 s, one over 20 s |
| `sentinal-engine-avx512` (8.7 MB) | also AVX-512 with VNNI | **0.14 s**, slowest 2.4 s | **0.7 s**, slowest 10.7 s |

- Answers are the same in both. `sentinal think` asks the processor and takes
  the faster one when it is installed. Also using BF16, VBMI and AVX-VNNI was
  not faster, so they are not required.
- On an older processor it is not started, with the reason.
- It is not started when less memory is free than the model file and 1.8 GB,
  3 GB for `Q4_0`. `sentinal think status` now shows the program's own reason.
- Tried on the PC with a throwaway daemon, bash and the installed layout: it
  picked the AVX-512 program, showed the right line for a made-up failure, and
  refused a file too large for the memory. Of three made-up failures it answered
  two well; for the third it said that the output gives no cause, though a line did.
- **Not tried:** Linux on ARM. The script has a build for it, never run.
- The static file held parts of the GNU C library (LGPL); E3 replaced it.

**E3, first half: the package.** The release workflow builds the engine on each
platform, `scripts/build-worker-release.sh --engine-dir` packs it with
llama.cpp's licence, and the installer puts it beside `sentinal`. Going back to
a release without an engine removes it. 
**E3, second half: the licences and the download (2026-12-26).**

- **The model may be shared.** Qwen3.5-2B is under the Apache License 2.0
  without further terms and has no NOTICE file; so is Qwen3.8-27B, which wrote
  part of the examples. The licence asks for its text and a note of what was
  changed: `packaging/model/LICENSE` and `NOTICE.txt`, published with the file.
  The training examples were searched for private data: no e-mail or Tailnet
  addresses of ours; keys in them come from a random generator; the owner's
  first name stands in some `ls -l` listings, as it does in the public commits.
- **No glibc.** The Linux programs were linked with glibc (LGPL) and now with
  musl, by the pinned Zig. Same answers. Median on the PC with 6 threads:
  268 ms instead of 278 (AVX2), 151 instead of 141 (AVX-512).
- **Linux on ARM did not compile with Zig's names for processors;** it does now.
  Nobody has run it.
- **`sentinal think on`** asks, downloads from the release `model-1` of the
  public repository, goes on after an interruption, and accepts only the file in
  `packaging/model/SHA256SUMS`, which is compiled into the signed `sentinal`.
  The owner signs the same list and publishes with `just ship-model FILE`.
- **Tried as a new user** (2026-12-26, after publishing): the 2.16.0 package in
  empty folders on a Mac, the download cut off at 150 MB and continued, then a
  failure no rule knows: the right line.

## With the control on a small cloud VM

The owner plans one VM with about 4 GB as the control.

- **The control does not need the model.** It serves the website, connects the
  Machines, passes terminals and Job requests on, and sends notifications. It
  used 18 to 22 MB when last measured (`docs/progress/milestone-4h.md`).
- **Each Machine explains its own failures.** Its output stays there (decision 2
  of `docs/EXPLAIN_FAILURES_MODEL_DESIGN.md`), only the explained result is
  shown through the control. The Mac and the PC are also the fast ones.
- **For failures in the VM's own terminals** the fixed rules are enough at
  first. The model can run there, but takes 2.2 of the 4 GB while loaded. The
  cores tried were the PC's; rented ones are probably slower, so a long output
  can run out of time. With less than 3 GB free it is not loaded.

If the VM is off, the Machines keep working: Sessions, Jobs and explanations
belong to them. Missing until it is back are the website, notifications from
the control and reaching one Machine from another.

## Decisions for the owner

1. **Build on llama.cpp's kernels and write our own only where a profile asks
   for it?** Recommended: yes.
2. **A separate program, not inside the daemon?** Recommended: yes.
3. **Model files as a signed separate download, not in every release?**
   Recommended: yes; the 1.2 GB would be downloaded again with each update.
4. **No CUDA at first?** Recommended: yes.
5. **Allow downloading the llama.cpp source (pinned) for the build?** Needed
   for E1. Recommended: yes.
