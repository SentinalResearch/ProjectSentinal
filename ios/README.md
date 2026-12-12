# Sentinal for iPhone

The native iOS app (ROADMAP milestone 4.N, design `docs/NATIVE_APP_DESIGN.md`).

- `SentinalKit/` — wire types and screen rules, no UI and no network.
  `swift test` runs on a Mac and decodes the JSON fixtures in
  `crates/protocol/tests/fixtures`, so a wire change fails here too.
- `Sentinal/` — the SwiftUI app. Files in this folder are picked up by the
  Xcode project automatically.
- `Sentinal.xcodeproj` — open it in Xcode 27 or later; the target is iOS 26.

```
just ios-check
```

runs both: the package tests, then a simulator build.

## Connecting

On first run the app asks for the control's Tailnet address
(`https://<control>.<tailnet>.ts.net`) and the owner password, like
`sentinal login`. The password is sent once and never stored; the control's
24-hour sign-in token is kept in the Keychain for this device only. Then:

- one `GET /api/v1/control/snapshot`, then the ordered `/api/v1/control/live`
  stream; a gap or `SNAPSHOT_REQUIRED` loads a new snapshot, a dropped
  connection retries with backoff, an ended sign-in returns to the connect
  screen;
- the words of a waiting question come from the owning Machine
  (`GET_EVENTS` for that one Event over its Session socket), never from the
  control's store;
- y / n and ^C go to the owning Machine as terminal frames, which the daemon
  audit-logs before the PTY sees them.

"Look around with demo data" uses the same Machines and Sessions as the PWA's
mock adapter; there answers and ^C change only the demo.

## Overview, Terminals and Machines

Each screen has one job, so the app stays short with many Machines:

- **Overview**: what needs you and what is running. The count, **Needs you**,
  **Running** as one list across all Machines (the first 5, then Show all),
  and **Machines** as one line each (status, CPU · GPU · RAM, how many run).
- **Terminals**: find a terminal. One flat list of every Session, searchable
  by name, Machine or command, narrowed to one Machine from the filter menu;
  finished ones fold into "Finished (N)". Tap opens the terminal (watch-only
  and finished ones open their details); swipe or long-press for Details and
  **End terminal…** (`KILL`, after a confirmation). **+** starts a terminal
  (`CREATE_SESSION`, origin `UI`, the owner's shell) on a chosen Machine.
- **Machine page** (tap a Machine): its live CPU, RAM, GPU and VRAM, **New
  terminal here**, and its terminals.

A Machine whose worker uploads no projection (an older one), or whose
Sessions the bounded snapshot left out, is asked directly with
`LIST_SESSIONS` every 10 s, as the PWA does. Settings → Machines says which.

## The terminal

Open terminal attaches to the Session on its owning Machine, as the PWA does:
`ATTACH` with history and this screen's box, then `SESSION_SIZE`, the
scrollback and screen, and live output. The screen is SwiftTerm on solid black.

- **Direct** (default): typing goes straight to the terminal, as on a
  desktop; the keyboard belongs to the Session's screen and stays up after
  Return. A full-screen program (vim, htop, less) always gets direct keys.
- **Compose** (the pencil): a local field for a long or pasted command,
  written in peace and sent once. Return sends and the keyboard stays.
- **The keyboard button** closes the keyboard to see the whole screen and
  opens it again; a tap on the terminal opens it too.
- **Fewer keys** (the chevron): one slim row with only keyboard, compose,
  esc, ctrl, tab and the arrows, for more rows of terminal; remembered.
- **Landscape**: the navigation bar goes and the key row is always one slim
  row, carrying back, paste, commands and find.
- **An ended terminal** (finished, or one its Machine no longer knows, as
  after a daemon restart) opens read only on what it printed, from the saved
  output log, with **New terminal** on the same Machine. A Machine's refusal
  is shown as what it said, never as a network problem.
- The key row works in both: esc, ctrl (a named grid; ^C on a job running
  30 s or more is hold-to-send), tab, an arrow stick you drag, `| ~ / -`, plus
  Paste and shell snippets.
- A waiting `[y/N]` gets an answer bar above the keys.
- Typing makes this the active screen, which sets the Session's size (T3).
  A new size is reported only once it has held still for 0.4 s, and never
  while a sheet (the Ctrl grid) hides the keyboard, so a running program is
  not resized back and forth. Pinch changes the font size.
- Find (magnifier in the bar): matches highlighted, "3 of 41", next and
  previous. Scrolling up shows **Back to live**.

- **Commands** (first chip in the key row): every Command the Session ran,
  newest first, with exit code, time and output. Tap to unfold; swipe right
  to Run again (fills the Line field, never sends); swipe left or long-press
  to copy the output or the command, or to find it in the terminal. Command
  text, exit and time are the daemon's record (`GET_HISTORY`); output is cut
  from the saved log at the shell's marks (see `CommandBlocks.swift`).

Not yet: predictive echo for slow links.
Opening a terminal can still resize the Session once more than needed: the
attach goes out before the keyboard has risen.

## Trying it against an isolated control

Debug builds also accept `http://127.0.0.1:<port>` (release builds take only
HTTPS on `*.ts.net` or a `100.64.0.0/10` address). To try the app without
your real control, run a throwaway control the way `web/playwright.config.mjs`
does: a `daemon.toml` with `bind = "127.0.0.1:7461"`, `isolated = true`,
`data_dir` and `config_dir` in a temporary folder, `[control] enabled = true`,
then `POST /api/v1/auth/setup` with its Machine token to set a test password.
The simulator reaches the Mac's `127.0.0.1` directly.

Debug builds accept `--session <machine>/<id>` to open a Session at launch and
`--demo` to start on demo data.

Fonts: SF Pro and SF Mono for now. Archivo and JetBrains Mono (OFL) are
bundled in a later slice.
