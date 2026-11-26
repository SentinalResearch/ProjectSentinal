# AGENTS.md — Rules for the Mac and iPhone apps

Read the root `AGENTS.md` first; everything there applies here too. This
file adds what is different about the Swift code in `apps/apple/`. How to
build, run and test it is in `README.md`.

## 1. What this is

Two native clients of the daemon's existing API, sharing one Swift package:

```
SentinalKit   → wire types, auth, Keychain, live + mock feeds, store, runs
SentinalUI    → SwiftUI views both apps show, AppModel, sign-in
Mac/, iOS/    → thin app shells: windows, menu bar, navigation
```

**Golden rule:** the apps are clients like the web app. They never need a
daemon change to work, and the daemon never knows they exist. If a feature
needs something new on the wire, that is a protocol change: follow the root
rules (fixtures, contract tests) in its own commit, and only then use it here.

## 2. Before you write code

1. Pick the next item from the roadmap below. Do one item per change.
2. Find the web app's version of the feature first (`web/src/`) and match
   its words and rules. The Swift ports say which web file they follow.
3. Write or update a test in `SentinalKit/Tests/` first when the change is
   in `SentinalKit`. Views have no tests yet; check them with `--snapshot`.

## 3. Coding rules

- Swift 6 language mode, strict concurrency. Stores and feeds are
  `@MainActor`; wire types are `Sendable` value types.
- Wire types: add only fields you use, always optional unless the Rust type
  makes them required, and unknown enum values must decode as `.unknown`.
  Never let one odd frame end the connection.
- Use the spec's words: Machine, Session, Command, Event, run (for a group's
  card only). Show the same wording as the web (`Format.swift`).
- No third-party dependencies without a one-line reason in the commit and an
  entry in `docs/DEPENDENCIES.md` (SwiftTerm will be the first).
- One file, one job; split near 400 lines.
- New files go in `Mac/`, `iOS/`, or the package; the Xcode project picks up
  `Mac/` and `iOS/` by folder, so do not hand-edit `project.pbxproj` for them.
  A new target (widget, extension) does need a project edit: keep the IDs
  24 hex characters and build both schemes afterwards.

## 3a. Design rules

The apps follow the Sentinal product design, "Glass"
(`sentinal-glass-handoff/specs/GLASS_SPEC.md`, `MOBILE_GLASS_SPEC.md`), and
the web app as it is today (`web/src/routes/app/dashboard/`, `web/src/components/`).
When they disagree, match the web app, since the spec is older. To see it,
run the web app on its mock data (`VITE_DATA=mock VITE_DEMO_AUTO_SIGN_IN=true
pnpm -C web dev --host 127.0.0.1`). Use `SentinalUI/Theme.swift` and
`Components.swift`; do not use system colours or SF fonts in content.

- Ground: `sentinalGround()` (near-black, at most two soft blue glows).
  Panels: `glassPanel()` (radius 18, cards 14, inner 12); attention:
  `tinted(state colour)`.
- No sidebar: the `Island` is the only chrome (back, where you are, one dot
  per Session that needs you, the count). Content clears it (`topInset`).
- "Needs you" is the web's `needsAttention`: FAILED, WAITING, STALLED.
- States are never colour alone: `StateIcon` (circle + glyph) and
  `StateLabel` (icon + word).
- Archivo for words; big numbers and titles in Regular, names in Bold, run
  names in ExtraBold. JetBrains Mono for commands, paths, prompts and meta
  numbers. Fixed units: `3h25m` (`compactUnits`).
- Blue (`Theme.accent`) for progress bars, the primary pill, and the word
  "you."; one primary action per row.

## 4. Testing

- `cd SentinalKit && xcodebuild test -scheme SentinalKit-Package -destination 'platform=macOS'`
  must pass. Tests are fast and offline; the mock feed has `interval: 0` and
  a `tick()` for tests.
- The tests read the daemon's contract fixtures through
  `Tests/SentinalKitTests/Fixtures` (a symlink to
  `crates/protocol/tests/fixtures`). If one fails after a protocol change,
  fix the Swift types, never the fixture.
- Look at UI changes with
  `Sentinal.app/Contents/MacOS/Sentinal --mock --snapshot <dir>` and read
  the PNGs (light and dark). It needs no Screen Recording permission.
- Before saying you are done: build both schemes, run the tests, and report
  what you checked and what you did not.

## 5. Safety rules

- **Never store the password.** Only the token, only in the Keychain.
- Read-only until the roadmap item that adds input. Anything that changes a
  Session (input, answer, kill, dismiss, `SET_GROUP`) goes through the daemon,
  which enforces permissions and audit logging; the app never decides what is
  allowed. Ask for confirmation in the UI before anything irreversible.
- Terminal output, prompts, and agent text are untrusted. Show them as plain
  text; never open URLs or run anything from them automatically.
- App Transport Security stays narrow (local addresses and `*.ts.net`). Do not
  add `NSAllowsArbitraryLoads`.
- Before any distribution: turn on the App Sandbox and hardened runtime for
  the Mac app (the token-file shortcut then needs a user-chosen file or a
  security-scoped bookmark), and pick a real signing team.
- Test daemons run isolated (`SENTINAL_ISOLATED`, their own data and config
  folders, `127.0.0.1` or the Tailscale IP). Never point a test at the
  installed daemon, and never write to `~/.config/terminal-agent`.

## 6. Roadmap (in order)

Each item is one change. Tick it here when done. Web parity is tracked
feature by feature in `PARITY.md`; its batches 2–6 are the order for A3–A8.

- [x] A0 Prototype: shared package, Mac window + menu bar, iPhone app,
      password and token-file sign-in, Keychain, live WebSocket with
      reconnect, run cards, mock mode, `--snapshot`, tests against fixtures.
- [x] A0.1 Design pass: the Glass look of the web app (island instead of a
      sidebar, "N need you.", glass run cards, state icons, the Session page's
      big number and tiles), Archivo + JetBrains Mono, dark by default.
- [x] A0.2 Parity batch 1: places menu and back history, History with
      search, Recipes (list), Machine (live resources, details), Hidden,
      Done, and on the Session page the command, Commands, Events and agent
      chat; a request/reply layer the mock also answers.
- [ ] A1 Run the iPhone app in a simulator with `--mock` and against a dev
      daemon; fix what is wrong. (Not done in A0: the simulator's disk was full.)
- [ ] A2 Look at the real menu bar item and the window on screen; tune the
      menu bar title length (a compact form exists: `Summary.compact`).
- [ ] A3 Notifications on the Mac: when a Session starts WAITING, a run part
      FAILS, or a run finishes. Local `UserNotifications`, driven by store
      transitions (keep the last state per Session; notify on change only,
      never on first load). A setting to turn each kind off. Match what the
      daemon's own notification rules consider worth telling
      (`GET_NOTIFICATION_RULES`), so the owner is not told twice.
- [ ] A4 Session details from the daemon: the Command text
      (`COMMAND_UPDATED`, `GET_HISTORY`), recent Events (`GET_EVENTS` for one
      Session), and for Claude Code Sessions the chat (`GET_CHAT` / `CHAT`,
      see `docs/AGENT_CHAT_DESIGN.md`).
- [ ] A5 Attach a terminal, read-only first: `ATTACH` / `DETACH` and the
      output stream, rendered with SwiftTerm (new dependency: say why).
      Check how the web does it in `web/src/terminal/` (history replay,
      sizes, `RESIZE` only when the owner types).
- [ ] A6 Answer questions: when a Session is WAITING with options
      (`WAITING_FOR_INPUT.options`), show them as buttons and send the
      answer the same way the web's `PromptChoices` does. Confirm first.
      This is the first write: audit logging happens in the daemon.
- [ ] A7 Hide finished parts of a run ("Hide N finished" →
      `DISMISS_SESSION` for truly ended Sessions only), as the web does.
- [ ] A8 More than one daemon / Machine: the control's projection
      (`/api/v1/control/live`) like the web's Machines view.
- [ ] A9 iOS companion, step 1: a widget extension with an
      `ActivityAttributes` for a run (name, percent, counts, longest time
      left, failed parts), started from the app for a run the owner picks
      and updated while the app is open. Reuse `RunGroup` as the content.
- [ ] A10 iOS companion, step 2 (task F11 in `docs/TASKS.md`): push updates
      so the Live Activity stays current with the app closed. The daemon
      (control) sends APNs Live Activity pushes with the activity's push
      token. This needs a protocol change (register a push token) and a new
      notification channel beside Web Push; design it with the owner first.
- [ ] A11 Shipping: sandbox, hardened runtime, signing, an app icon from the
      Sentinal product mark (slash + dot), and a release path.

## 7. For AI coding agents specifically

- Xcode may not be the selected developer directory; pass `DEVELOPER_DIR`
  per command rather than running `xcode-select -s` (it needs the owner's
  password and changes their machine).
- `swift test` may fail to find Swift Testing's macros; use the
  `xcodebuild test` line above.
- Simulators and Xcode may live on an external disk that can fill up. If an
  install fails with "Failed to create promise" or "out of space", check
  `df -h` and tell the owner; do not erase their simulators or delete files
  you did not create.
- The Mac app's `--daemon` and `--snapshot` arguments make it possible to
  check a change against a real dev daemon without clicking anything.
