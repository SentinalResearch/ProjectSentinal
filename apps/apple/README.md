# Sentinal for Mac and iPhone (prototype)

Native SwiftUI apps that show a Sentinal daemon's Sessions live: state,
progress, time left, what needs you, and runs (`sentinal watch --group`) as
cards, the same cards a Live Activity will show later. Read-only for now.

- **Mac** (macOS 14+): a main window (sidebar of runs and Sessions, an
  overview, one Session's details) and a menu bar extra with a live summary
  like `5 running · 1 needs you · 3 h 25 m left` and compact run cards.
- **iPhone / iPad** (iOS 17+): the same overview and Session details in a
  navigation stack. It builds; it has not been run in a simulator yet (see
  "What works").

Rules for anyone (or any AI agent) continuing this work: [AGENTS.md](AGENTS.md).
What is ported from the web app and what is left, feature by feature:
[PARITY.md](PARITY.md).

Pages so far (all read-only): the dashboard, a Session (command, progress,
time left, agent conversation, Commands, Health, Events), History with
search, Recipes, the Machine (live CPU, RAM and GPU, hardware, daemon),
Hidden Sessions, and the menu bar panel. The island's location opens the
places menu; ‹ Back walks back through where you have been.

The look follows the Sentinal product design, "Glass"
(`sentinal-glass-handoff/specs/`), as the web app shows it today: a
near-black ground with soft blue light, a floating live island instead of a
sidebar, a large "N need you.", glass run cards, "Needs you" rows with state
icons, the Machine's lane, and a Session page with the big progress number,
metric tiles and Health. Archivo and JetBrains Mono are bundled. Dark is the
default; Light and Match system are in the island's menu.

| Overview (sample data) | Menu bar panel |
| --- | --- |
| ![Mac overview](docs/mac-window-dark.png) | ![Menu bar](docs/mac-menubar-dark.png) |

| One Session | Sign in |
| --- | --- |
| ![Session](docs/mac-session-dark.png) | ![Sign in](docs/mac-signin-dark.png) |

Light versions sit beside them in `docs/` (`mac-window.png`, …). These are
the app's own renders (`--snapshot`, below).

## Build and run

Needs Xcode 16 or newer (the project uses folder-synced groups). If
`xcode-select` points at the Command Line Tools, set `DEVELOPER_DIR` for each
command instead of changing it system-wide, e.g.:

```bash
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
```

From `apps/apple/`:

```bash
xcodebuild -project Sentinal.xcodeproj -scheme SentinalMac -destination 'platform=macOS' -derivedDataPath build build
```

```bash
open build/Build/Products/Debug/Sentinal.app --args --mock
```

```bash
xcodebuild -project Sentinal.xcodeproj -scheme SentinalPhone -destination 'generic/platform=iOS Simulator' -derivedDataPath build build
```

Tests for the shared code (wire decoding against the daemon's own contract
fixtures, run grouping, time-left wording, the store):

```bash
cd SentinalKit && xcodebuild test -scheme SentinalKit-Package -destination 'platform=macOS'
```

`swift build` works for the package too. `swift test` needs a toolchain whose
Swift Testing macros are found; through `xcodebuild` they always are.

Or open `Sentinal.xcodeproj` in Xcode and run `SentinalMac` or
`SentinalPhone`. Signing is ad hoc on the Mac (`CODE_SIGN_IDENTITY = -`); to
run on a real iPhone, pick your team in the target's Signing settings.

### Launch arguments (Mac; the iPhone reads the same ones)

| Argument | What it does |
| --- | --- |
| `--mock` or `SENTINAL_MOCK=1` | Sample data, no daemon. |
| `--daemon http://127.0.0.1:7420` | Sign in with this Mac's CLI token file. |
| `SENTINAL_CONFIG_DIR=<dir>` | Read the token from `<dir>/token`, e.g. a dev daemon's. |
| `--snapshot <dir>` | Render the window, one Session, the menu bar panel and sign-in to PNGs in light and dark, then quit. Needs no Screen Recording permission. |

Example against an isolated dev daemon (`just dev` keeps its config in
`~/.local/share/sentinal-dev/config`):

```bash
SENTINAL_CONFIG_DIR=~/.local/share/sentinal-dev/config build/Build/Products/Debug/Sentinal.app/Contents/MacOS/Sentinal --daemon http://<tailscale-ip>:7520
```

## How it talks to the daemon

Everything is in `SentinalKit/Sources/SentinalKit/`.

1. **Sign in** (`DaemonAuth.swift`): `POST /api/v1/auth/login` with
   `{"password": …}` returns `{token, expires_at}`. The password is sent once
   and never stored. The token goes in the Keychain (`Keychain.swift`), one
   item per daemon address. On a Mac with Sentinal installed, "Use this Mac's
   Sentinal token" reads `~/.config/terminal-agent/token` (the CLI's) instead.
   The browser login (`/auth/browser/login`) sets a cookie and is not used.
2. **Check** the token with `GET /api/v1/sessions` and a
   `Authorization: Bearer <token>` header. A 401 signs the app out.
3. **Connect** to `ws(s)://host:port/api/v1/ws` with the same header
   (`LiveFeed.swift`). Every frame both ways is
   `{"version": 1, "payload": {"type": …}}`. On connect it sends
   `GET_MACHINE`, `LIST_SESSIONS` and `GET_EVENTS` (last 500, to seed progress).
4. **Keep live** (`SessionStore.swift`): `SESSIONS` replaces the list;
   `SESSION_UPDATED` upserts; `SESSIONS_DELETED` removes; `EVENT`/`EVENTS`
   with `PROGRESS_UPDATED` set counted progress, `COMMAND_STARTED` clears it,
   `WAITING_FOR_INPUT` keeps the prompt. Unknown message types and enum values
   are ignored, so a newer daemon does not break the app.
5. **Reconnect** with backoff (1 s doubling to 30 s) when the socket drops.

Wire types are written by hand in `Wire.swift` and `Messages.swift` from
`crates/protocol/src/` (the generated TypeScript in `web/src/protocol/` is the
easiest to read). The tests decode `crates/protocol/tests/fixtures/*.json`
through the `Tests/SentinalKitTests/Fixtures` symlink, so a wire change that
breaks the Swift types fails a test.

### How things are worked out

- **Percent**: counted progress from the latest `PROGRESS_UPDATED`, else
  `health.progress`, else the agent's `step / steps`.
- **Time left**: `estimate.left_secs` unless `stalled_secs` is set; the wording
  ("about 4 m left", "usually 6 m · …", "no progress for 3 m") is the web's
  (`Format.swift` mirrors `web/src/data/estimate.ts`).
- **Runs** (`RunGroups.swift`, a port of `web/src/data/groups.ts`): Sessions
  sharing the first part of `group`. The Session whose group *is* that name is
  the lead and gives the run's percent. A part is over when COMPLETED, FAILED,
  INTERRUPTED or IDLE (`sentinal watch` keeps the shell open); it failed when
  FAILED, or over with `health.overall == FAILED`.
- **Summary**: running = RUNNING + STALLED; "needs you" = WAITING, or an agent
  that reports BLOCKED/WAITING; time left = the longest among running Sessions.

## Folder layout

```
apps/apple/
  Sentinal.xcodeproj     two app targets; folders Mac/ and iOS/ are synced, so
                         new .swift files there need no project edit
  Config/                Info.plist additions (App Transport Security, below)
  Mac/                   Mac app: window, sidebar, menu bar, --snapshot
  iOS/                   iPhone/iPad app: navigation stack
  SentinalKit/           Swift package shared by both apps
    Sources/SentinalKit/ wire types, auth, Keychain, live + mock feeds, store, runs
    Sources/SentinalUI/  SwiftUI views both apps use, AppModel, sign-in, the
                         brand (Theme, Components) and its fonts (Fonts/, OFL)
    Tests/               decoding against the contract fixtures, runs, wording
  docs/                  screenshots
```

## What is mocked, and what is not

- `MockFeed` makes up a Machine ("Sample Mac") and eight Sessions: a
  `layout-tests` run (a lead queue at 59 %, gemma job-1 at 72 % with about
  40 m left, gemma job-2, ministral job-1 at 4 %, ministral job-2 FAILED with
  "CUDA out of memory", qwen done) plus a Claude Code Session waiting on a
  permission prompt and a training run. It ticks every 2 s. It feeds the
  store through the same `apply(DaemonMessage)` path as the live feed.
- Nothing else is mocked. With a daemon, every value is the daemon's.

## Network security

App Transport Security allows plain HTTP only to local addresses
(`NSAllowsLocalNetworking`) and `*.ts.net` (Tailscale already encrypts the
tailnet). Tailscale `100.x` IP addresses are not covered by App Transport
Security. Anything else must be HTTPS. The Mac app is not sandboxed yet so
it can read the CLI's token file; see AGENTS.md before shipping.

## What works (checked 2026-11-26)

- Both apps build from the command line with no warnings in our code.
- 11 package tests pass, including decoding every daemon message fixture.
- Mac app with `--mock`: window, Session details and menu bar panel render
  with live-ticking sample data (screenshots above).
- Mac app (first design) against a real isolated daemon on 127.0.0.1 (`sentinald` from this
  repo, its own data folder): the token file sign-in worked, and password
  login returned a token (checked with curl). Four grouped Sessions made with
  `sentinal watch --group` showed as one run card, with real estimates
  ("8% · 3 m left") and the failed part.

Not checked yet:

- The iPhone app has not been run. The simulator could not install it on the
  machine it was built on because the disk holding the simulators was full.
  The build succeeds.
- The real menu bar item was not looked at on screen; only the off-screen
  renders were checked.
- Sign-in through the app's own password form (the same call as the curl
  check) and the Keychain round trip were not clicked through by hand.
