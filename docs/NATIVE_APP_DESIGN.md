# Native iOS app design (SwiftUI)

Status: **approved 2026-12-11** with the recommended choices (§9: native app, sign-in A then B, SwiftTerm, `ios/` in this repository). Built in slices under ROADMAP milestone 4.N.
It adds a client, a push provider and probably a device credential, so no code
changes until it is approved. The PWA stays the supported phone client either
way, and Mobile v2 of the PWA goes ahead independently.

Sources read: `AGENTS.md`, `docs/ROADMAP.md` (4.C, 4.D, 4.F, 4.I),
`docs/ARCHITECTURE.md` ("Native notification flow"), `docs/SECURITY.md`,
`docs/BROWSER_SIGNIN_DESIGN.md`, `docs/LINK_V2_DESIGN.md`, `docs/CLI.md`
("Native notification operations"), `docs/progress/milestone-4d.md` §13,
`docs/TERMINAL_ENGINE_OPTIONS.md`, `docs/TASKS.md` F11,
`sentinal-glass-handoff/specs/MOBILE_GLASS_SPEC.md` and
`docs/progress/usability-audit-2026-12.md` §2.

---

## 1. Why native, and what it costs

The phone PWA scores 6.5 / 10 in the December audit. Most of what holds it
back is something Safari will not let a web page do.

| Gain | PWA today | Native |
|---|---|---|
| Push that arrives | Web Push through Apple's web push service; the Home Screen app must be installed, and delivery after long idle is not proven on a real iPhone (4.D, last box open) | APNs directly, with `time-sensitive` interruption level for WAITING |
| Answer from the lock screen | Tap opens the PWA, sign in if needed, then tap `y` | Actionable notification: `y` / `n` buttons on the lock screen, Face ID before the input is sent (§3.4) |
| Keyboard and paste | Built-in keyboard with `inputmode="none"`: no paste, no dictation, no accents or emoji (audit §2, Input limits 4/10) | System keyboard with paste, dictation and every language, plus our own accessory bar (`Ctrl Alt Esc Tab ← ↑ ↓ →` and the chip strip) |
| Running and WAITING at a glance | Island inside the app only | Live Activities on the lock screen and Dynamic Island (F11), updated by APNs |
| Freshness on open | Reloads the snapshot on focus | Background app refresh keeps the last snapshot warm (best effort; iOS decides when) |
| Unlock | Password every 24 h (browser sign-in lifetime) | Face ID over a Keychain credential (§2) |
| Connection state | No connection-lost state (audit §1) | `NWPathMonitor` plus the live stream: "Tailscale is off", "Control unreachable", "Reconnecting" |

What it costs:

- **A second phone client.** Every phone feature lands twice (PWA and
  Swift) or the two drift. Proposal: the native app covers the notification
  path, terminal and dashboard; rarely used owner screens (pairing approval,
  updates, health) open the PWA in an in-app browser.
- **Apple Developer Program**, about $99 a year. Push, Live Activities and
  TestFlight all need it; free personal signing cannot use APNs (§7).
- **Outbound Internet from the control to `api.push.apple.com:443`.** The
  control already needs outbound HTTPS for Web Push; this is one more host.
- **The Tailscale iOS app must be connected** for anything beyond reading a
  notification. A lock-screen `y` with Tailscale off cannot reach the control
  (§2.1).
- **New daemon surface:** an APNs provider, a device-token table and (if
  chosen) a device credential. Each is a security boundary with its own tests.
- **A Swift toolchain in the repo** and macOS runners for CI.

---

## 2. Transport and sign-in

### 2.1 Transport

- The app talks only to the control's existing Tailnet HTTPS origin
  (`https://<control>.<tailnet>.ts.net`), the same origin the PWA and
  `sentinal login` use. Nothing new listens anywhere. The daemon still never
  binds `0.0.0.0`, and the app never talks to a worker directly: terminals go
  through the control's routing, as they do for the PWA.
- The phone reaches the Tailnet through the **Tailscale iOS app** (a VPN
  profile). Embedding `libtailscale` in our app would make Sentinal a Tailnet
  node of its own; that is a larger security decision and not proposed.
- When the origin cannot be reached, the app says which: no network, Tailscale
  off (path is up but the `100.64.0.0/10` route is not), or control down.
  The owner can set Tailscale's On Demand rule for the `ts.net` domain so the
  VPN comes up when the app needs it.
- The control URL is entered once on first run (or scanned from a QR code the
  PWA shows under Settings → Account). The app accepts only `https` and a
  `*.ts.net` host or a `100.64.0.0/10` address, the same rule the CLI's
  discovery applies.
- Requests carry no `Origin` header, so they fall in the non-browser class
  `crates/daemon/src/origin.rs` already admits (CLI, worker links). They
  authenticate with an `Authorization: Bearer` header, never a query token.

### 2.2 Sign-in options

**A. Reuse the owner sign-in, as `sentinal login` does.** The app sends the
owner password once to the existing bearer login route, keeps the returned
token in the Keychain, and uses it as the bearer.
- No new daemon code or type.
- It lasts 24 hours from sign-in (`BROWSER_SIGNIN_DESIGN.md` decision 2), so
  the owner types the password every day. A lock-screen answer after expiry
  fails. Storing the password itself to sign in again silently is worse than
  either and is not proposed.
- Logout and "Sign out everywhere" already end it.

**B. A device credential, paired like a Machine (recommended).** The app
asks to pair; the owner approves it in the PWA (or the CLI) with the same
expiring click-to-approve request and matching verification words that
Machines use (4.E). The control returns a 256-bit token for that device only.
- The control stores only its SHA-256 (the X22 rule), with a label
  ("Owner's iPhone"), created time and last-used time, and lists it in
  Settings → Notifications → Devices with **Remove**. Removing it also
  removes that device's APNs token.
- It lasts until removed, the password changes, or "Sign out everywhere".
- It is accepted only on the routes the app needs: snapshot, live stream,
  terminal WebSocket, Session actions, its own APNs registration. It is
  refused on registry, pairing management, release, password and agent
  routes, as Machine tokens are today. Those screens open the PWA.
- On the phone it is a Keychain item with
  `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly` (no iCloud sync, no
  backup restore to another phone), read behind Face ID
  (`LAContext` / `.userPresence`) for anything that sends input.
- Every input it sends is audit-logged like any remote input; the audit line
  could also name the device ID (open question 4).
- Cost: new routes and protocol types (pair request kind, device list),
  a store table or file, a `SECURITY.md` section, and tests. That is a
  protocol change, so it is listed as a gap (§4.3), not designed here.

**C. A longer sliding owner sign-in** (the alternative already noted in
`BROWSER_SIGNIN_DESIGN.md` decision 2). Fewer new types than B, but it widens
every browser's sign-in too, and gives no per-device list or removal.

**Recommendation:** B. Build the first milestone steps on A so the app can be
tried before B lands, and make B a gate for lock-screen answers and Live
Activities, which both need a credential that is still valid when the phone
has been idle for days.

---

## 3. Push: an APNs provider next to Web Push

### 3.1 Where it sits

Today: a worker stores a `NotificationIntent`, uploads it over its Machine
link, and the control fans it out to one delivery per owner browser
subscription (`ARCHITECTURE.md`, "Native notification flow"). The APNs
provider is one more fan-out target behind the same intent, policy,
deduplication, retry queue and journal, as `milestone-4d.md` §13 anticipated.
Workers do not change.

### 3.2 The key

- The APNs auth key (`.p8`, ES256) comes from the owner's Apple Developer
  account. It lives only on the control, as `push-apns.p8`, beside
  `push-vapid.json`: a non-symlinked, owner-only `0600` file in the owner-only
  config directory. Workers never receive it.
- Key ID, Team ID, bundle ID and environment (sandbox for development builds,
  production for TestFlight) sit in the control's config. The key is placed
  with a file copy, never argv or an environment variable, following the
  `CLI.md` rule that no command puts a provider credential in shell history.
- The control signs a short-lived provider JWT in memory (Apple accepts one
  for up to an hour) and never logs it.
- `sentinal backup` leaves `push-apns.p8` out, as it leaves out
  `browser-sessions.json` (open question 6).

### 3.3 Device tokens

- The app registers its APNs device token (and later each Live Activity's
  push token) on an authenticated route. Tokens live in the control's
  owner-only SQLite, are never returned by status APIs and never logged,
  matching the Web Push boundary.
- APNs `410 Unregistered` and `BadDeviceToken` remove the token, as a gone
  Web Push subscription does today. `429` and `5xx` retry on the existing
  bounded schedule. Results map to the existing `NotificationResultClass`
  values, so delivery history in Settings shows an iPhone next to each
  browser.
- Requests go only to `api.push.apple.com` or `api.sandbox.push.apple.com`,
  fixed names, over HTTP/2 with redirects off. The Web Push SSRF checks exist
  because endpoints come from browsers; APNs hosts are constants, so that
  check is not needed, but DNS answers are still refused if they are private
  or Tailnet addresses.

### 3.4 What a push carries

**No payload carries terminal output, prompt text, Command text, paths or
credentials.** Terminal output is untrusted input, and the APNs payload
passes through Apple. A push carries the same bounded fields Web Push does:

```json
{ "aps": { "alert": { "title": "Waiting", "body": "deploy-question on rtx" },
           "category": "SENTINAL_WAITING", "thread-id": "m_01J…",
           "interruption-level": "time-sensitive", "mutable-content": 1 },
  "route": { "machine_id": "01J…", "session_id": 42, "event_id": 9001 } }
```

- `session_label` is the bounded, validated label from the intent (48
  characters, never a Command fallback); `facts` become the title.
- **Seeing the prompt before answering.** With `mutable-content`, a
  Notification Service Extension on the phone may fetch the Session's current
  prompt over Tailscale (bearer, 5-second budget) and show it in the expanded
  notification. That text is drawn as plain text, never interpreted, and
  never leaves the phone. If Tailscale is off or the fetch fails, the
  notification shows the label only and the `y` / `n` buttons are replaced by
  **Open**.
- **Answering.** `SENTINAL_WAITING` offers `y` and `n` only when the app's
  rules (the same as `web/src/data/actions.ts`, including the risky-blanket
  filter in `risk.ts`) say a key answers it. Both actions are
  `.authenticationRequired` (Face ID or passcode). The app then sends the
  answer through the normal Session path, so the daemon writes the usual
  `audit.jsonl` line before the bytes reach the PTY. Menus use the existing
  stale-checked `ANSWER_PROMPT`. A plain `y⏎` is not stale-checked today: see
  §4.3, gap 1.
- **Live Activities.** One activity per WAITING or grouped running card
  (F11). Content state is closed: Session state, progress counters, elapsed
  time, label. Updated with `apns-push-type: liveactivity` from the same
  queue. The phone starts the activity; the control only updates and ends it.

### 3.5 Provider mode

`PushProviderMode` is one value today: `WEB_PUSH`, `NTFY_LEGACY` or
`DISABLED`. APNs alongside Web Push (an iPhone and a laptop browser) does not
fit one value. Options: add `APNS` and `WEB_PUSH_AND_APNS`, or make Web Push
and APNs independent switches with ntfy still exclusive. Either is a
protocol change (§4.3, gap 3). *Answered (2026-12-13):* APNs is its own
switch. `PushProviderMode` keeps its three values and still selects Web Push
or ntfy; the control fans out to an iPhone whenever one is registered, the
control has `[control.apns]` and `push-apns.p8`, and the mode is not
`NTFY_LEGACY`. Removing the iPhone from the device list turns it off. Each
device in `PushSubscriptionList` now names its `provider` (`WEB_PUSH` or
`APNS`).

### 3.6 History and audit

- Each APNs attempt is a delivery row in the existing journal (one per
  device per intent), with the same bounds and retention.
- Registering or removing a device token, and pairing or removing a device
  credential, are owner actions and are recorded where owner actions are
  recorded today.
- Every answer from the lock screen or the app is remote input and is
  audit-logged with timestamp, client address (the phone's Tailscale IP),
  Session ID and byte count, never the payload.

---

## 4. What the app consumes

### 4.1 Existing API, used as is

| Need | Route | Notes |
|---|---|---|
| Health and sign-in state | `GET /api/v1/health`, `GET /api/v1/auth/status` | Public routes |
| Dashboard | `GET /api/v1/control/snapshot`, then `/api/v1/control/live` | One bounded snapshot and one ordered live stream (4.D.1) |
| Terminal and Session actions | WebSocket `/api/v1/ws` (control) and `/api/v1/machines/{id}/ws` (worker through control) | `ClientRequest`: `ATTACH` with `history`, `cols`, `rows`, `mode`; `INPUT`; `RESIZE`; `VIEWER_STATE`; `ANSWER_PROMPT`; `DETACH`; signal and kill |
| Replay of finished Sessions | `GET /api/v1/machines/{id}/sessions/{n}/output` | Existing paging |
| Machines list (read) | `GET /api/v1/machines` | |
| Delivery history | `GET /api/v1/push/deliveries` | Shows APNs rows once §3 lands |
| Recipes | the same routes the PWA's Run Recipe uses | |

The app decodes the wire types from `crates/protocol`. Swift structs are
written by hand and tested against the JSON fixtures in
`crates/protocol/tests/fixtures/` (§7.2), so a wire change breaks the Swift
tests the same way it breaks the Rust ones. No generator is added.

### 4.2 Client behaviour reused from the PWA

T3 sizes (the latest active viewer sets the Session's size; the app sends
`VIEWER_STATE` with `active` on focus and typing), `OBSERVE` mode for the
notification-extension prompt fetch, the ^C rule (hold-to-send after 30 s),
and the risk rules for one-tap answers.

### 4.3 Protocol gaps (questions, no changes made)

1. **Stale-safe line answer.** `ANSWER_PROMPT` checks the question is still
   `event_id`, but only for menus. A `[y/N]` answer is plain `INPUT` bytes,
   so a lock-screen `y` sent a minute late could land on a newer prompt.
   Should `ANSWER_PROMPT` (or a sibling) take a key for line prompts and
   refuse when the WAITING Event has changed? *Answered (2026-12-13):* `ANSWER_PROMPT`
   takes `text` and `submit` for a line question and refuses with
   `PROMPT_CHANGED`, typing nothing, once another question replaced it.
2. **Device credential.** Option B needs a pair-request kind for a phone, a
   device list type and a token class with its own route scope. Approve the
   shape before it is designed in detail?
3. **Provider mode.** How `PushProviderMode` represents APNs with Web Push
   (§3.5). *Answered (2026-12-13):* independent switches, see §3.5.
4. **APNs registration types.** A device-token request (token, environment,
   label) and a Live Activity token request. New types in `notification.rs`.
   *Device tokens answered (2026-12-13):* `ApnsDeviceRequest { device_label,
   device_token }` on `POST /api/v1/push/apns-devices` (owner sign-in). The
   environment is the control's `[control.apns] environment`, not per token.
   Live Activity tokens are still open.
5. **Prompt text for the extension.** Is the current WAITING prompt already
   readable in one small request (the Session's last `WAITING_FOR_INPUT`
   Event), or does the extension have to attach? Attaching from an extension
   is heavy; a bounded read would be better. *Answered (2026-12-13):*
   `GET /api/v1/machines/{machine_id}/sessions/{id}/prompt` through the
   control returns `SessionPrompt` (2 KiB, control characters removed), or
   404 `NOT_WAITING`.
6. **Link v2.** If `LINK_V2_DESIGN.md` is approved, the browser moves to one
   WebSocket per tab. The app should follow the same stream rather than the
   v1 per-pane sockets. Build the app after Link v2, or on v1 first?
7. **Command output ranges.** *Answered without a protocol change
   (2026-12-12).* The Session's saved output log
   (`/sessions/{id}/output`) still carries the shell's OSC 133 and OSC 7420
   marks, so the app cuts output there and attaches each piece to the
   daemon's own Command record (`GET_HISTORY`) whose text matches. The app
   cannot check the nonce, so a program could print a fake mark; at worst
   some output shows under the wrong Command. Command text, exit code and
   times always come from the daemon's record, and Run again only fills the
   Line field. A daemon-side output range on `Command` would remove even
   that case; it is not needed for this.
8. **Predictive echo.** Keys mode on a slow link (a far Machine, mobile data)
   lags on every key. `LINK_V2_DESIGN.md` plans predictive echo as a later,
   web-only step. Should the app share that design, and is Line mode
   (compose locally, send once) enough until then?

---

## 5. Terminal rendering

Background: `docs/TERMINAL_ENGINE_OPTIONS.md`. The daemon's screen is
authoritative (libghostty-vt, T2); a client keeps a local copy at the
Session's size and draws it. The phone fits rows and scrolls by touch.

| Option | For | Against |
|---|---|---|
| **libghostty-vt from Swift** | Same engine as the daemon and the CLI (`crates/terminal-engine`), so the screen matches exactly | It is the parser and screen only. We would write the renderer (Core Text or Metal), selection, scrollback UI, accessibility and text input. Months, not weeks. Linking the XCFramework into an iOS target is unproven |
| **SwiftTerm** (MIT, Swift) | A UIKit terminal view that already does iOS text input, `inputAccessoryView`, selection, paste, VoiceOver basics and scrollback; used by shipping iOS SSH apps | A second engine with its own quirks, different from the daemon's. One Swift package dependency to approve |
| **WKWebView + xterm.js** | Reuses `web/` terminal code and its fixes | Brings back the web keyboard problems native is meant to fix; WebView focus and keyboard handling on iOS is fragile; it is not native |

**Recommendation: SwiftTerm** for the first app. It gives the system
keyboard, paste and the accessory bar soonest, which is the main reason to go
native. The local screen is a view only; the daemon stays authoritative, so a
quirk in SwiftTerm can mis-draw a cell but cannot change the Session. Keep
libghostty-vt as the later option if mis-draws show up in real use.

### 5.1 The phone terminal

The terminal is the core of control from anywhere: if it is poor, the rest
does not matter. Mockups: the "The terminal" section of the canvas's Native
iOS page (T1 reading, 4 typing, T2 waiting, T3 scrollback, T4 landscape).

- **Direct by default, compose when wanted.** Typing goes straight to the
  PTY, as on a desktop, and the keyboard stays up across Returns. The pencil
  in the key row opens *Compose*: a local field with paste, dictation and
  autocorrect off, for a long or pasted command sent once; it keeps the
  keyboard too. A program on the alternate screen always gets direct keys.
  A keyboard button closes and opens the keyboard to see the whole screen.
  (Changed 2026-12-12 after use: a separate Line field by default cost a
  row of screen and dropped the keyboard on every send.)
- **A key row for shells**, above the system keyboard: esc, ctrl (tap to
  latch, double-tap to lock), tab, an arrow stick you drag in any direction
  (repeat on hold), then `| ~ / -`. Holding the space bar gives the iOS
  trackpad, which moves the cursor with arrow keys. A hardware keyboard
  hides the key row and the system keyboard; ⌘K opens the prompt.
- **Command blocks.** Sentinal already tracks each Command (OSC 133), so
  output is grouped by Command, each with its exit code and time and a state
  glyph (failures in red). Built as a **Commands** sheet (first chip in the
  key row) rather than marks drawn over the terminal: tap a block to unfold
  it; Copy output, Copy command, Find in the terminal; Run again fills the
  Line field and never sends. How output is matched: §4.3 gap 7.
- **Answer bar.** When the Session is WAITING, the key row gives way to the
  prompt with large y / n buttons, sent only if it is still the question
  (§4.3 gap 1).
- **Scrollback.** Find with a match count and next / previous; a thin rail
  with a tick per Command (red for failures) to jump between them; **Back to
  live** when scrolled up. Scrollback comes from `ATTACH` with `history`.
- **Always says where it is.** Machine, the Session's size, round-trip time,
  and whether a keeper holds the Session. Reconnects on its own when the
  network changes; a Session survives a daemon restart (R1).
- **Size.** The phone fits rows and pans or scales columns (T3 rules: the
  latest active viewer sets the Session's size). Pinch changes the font size.
  Landscape and iPad give the full width.
- **Safety kept.** ^C on a job running ≥ 30 s is hold-to-send (§6, screen
  5); every input is audit-logged by the daemon as today.

---

## 6. Screens: Apple frame, Sentinal content, minimal and Swiss

Mockups: the "Native iOS" page of the "Sentinal native iOS app design"
canvas (eight screens, dark). The earlier screens that copy the PWA are kept
on its "Web look (before)" page for comparison.

The app uses Apple's own controls for the frame, keeps Sentinal's identity
in the content, and follows two style rules:

- **Minimal.** Every element has a job; nothing else is drawn. Monochrome
  (black, white, greys). Colour only with intent: the glyph inside a state
  circle, red for ^C, Sentinal blue for "you." and the switches. One primary
  action per screen, white on black. Space over chrome: no tinted cards,
  glows or explanatory footnotes.
- **Swiss.** One 24 pt margin and a 4-column grid with 16 pt gutters (a
  hidden guide on each mockup). Type does the work: bold Archivo headings
  (44 pt), very large thin numbers (Archivo 200), small SF Pro body, JetBrains
  Mono for anything a machine says. Rules, not cards: a 1.5 pt rule opens a
  section, hairlines split rows, label-over-value cells in a 2- or 3-column
  grid. Left-aligned.
- **Apple frame (SwiftUI, iOS 26 Liquid Glass):** a `TabView` (Overview,
  Terminals, Inbox, Settings) with a separate Search tab for the prompt
  grammar (`go`, `run`, `find`, `y|n`, `split`, `kill`); glass toolbar
  buttons; a segmented `Picker` for Machines; plain `List`s with hairline
  separators, swipe actions and context menus; sheets with detents; system
  switches tinted Sentinal blue; `.refreshable`; haptics.
- **Sentinal content:** the `/.` mark, the thin count ("5 need you."),
  state circles with their own glyph (never colour alone), the terminal
  always solid `#0C0C0C`.
- **Outside the app:** Live Activities, actionable notifications with Face
  ID, interactive widgets and the Dynamic Island (App Intents); later Siri,
  Shortcuts and Spotlight.

| Mockup | Spec / PWA | Native |
|---|---|---|
| 1 · Lock screen | — | Thin 104 pt clock. Live Activity in two columns: "Waiting · npm install · 2 min" and "Running · Qwen Training · 69 %". Notification shows the label in the push and the prompt in mono, fetched over Tailscale by the phone. Long-press: **Answer y**, **Answer n** (Face ID), **Open Session**. Tailscale off: Open Session only |
| 2 · Overview | §1–§2, `PhoneOverview` | Mark and a glass inbox button. Date overline, then the 128 pt thin "5 need you.". Segmented Machines filter. "Needs you" section: state circle, name, mono prompt, y / n buttons; swipe for Hide / Delete. One section per Machine with a thin percent and hairline progress. Tab bar and Search at the bottom |
| 3 · Session | 4.F Session detail | Glass back and More buttons. Overline Machine, 44 pt bold title, state line. The prompt as 28 pt mono between rules; big Yes / No buttons (stale-safe, §4.3 gap 1). Command, Started, Machine, Capture in a 2-column grid. White **Open terminal** button and a red Ctrl-C button. Metrics hidden when 0 or absent |
| 4 · Terminal | §4 keyboard, `PhoneTerminal` | Glass back and keyboard buttons, centred title with state glyph and size. **System keyboard** (paste, dictation, every language) under a glass bar of Sentinal keys: y, n, Paste, recent commands, snippets; `Ctrl Alt Esc Tab ← ↑ ↓ →` (Ctrl latched = white). Hardware keyboard: the key row only |
| 5 · Ctrl-C | §5 ^C confirm | Sheet: bold "Interrupt Qwen Training?", what is lost, three thin facts (running, epoch, last save), red **Hold to send ^C** (600 ms, haptic). Under 30 s, ^C goes at once |
| 6 · Pair this iPhone | 4.E pairing | Left-aligned "Pair this iPhone.", the three words stacked large with expiry, two numbered steps (control found over Tailscale; approve in Settings › Devices), outlined "Use a code instead". Option B of §2.2 |
| 7 · Settings | 4.F Settings | Title and this device. Switches: Notifications, Live Activities, Answer from the lock screen (off by default). "Notify me about" as a 2-column check grid. "Web app ↗" opens Machines, pairing approval, updates and health in the PWA |
| 8 · Widgets + Dynamic Island | TASKS F11 | Expanded Dynamic Island with Yes / No. Medium widget: "5 need you." beside the waiting prompt with y / n. Small widgets: running job at 69 %, Machines |
| Not drawn | §3 prompt sheet, Terminals, History, Recipes | The Search tab's suggestion list; lists in the same ruled style |

Rules kept: states are never colour-only, commands are monospace, touch
targets ≥ 44 pt, Reduce Motion respected, Dynamic Type everywhere except the
terminal grid, and every answer sent from outside the app passes Face ID and
is audit-logged.

---

## 7. Distribution and tests

### 7.1 Distribution

- **TestFlight, internal testing (recommended).** Needs the paid Developer
  Program; builds last 90 days; no App Review for internal testers. Push uses
  the production APNs environment, the same as a released app.
- **Personal development signing** in Xcode for the owner's own phone, for
  day-to-day building. Free accounts cannot enable Push Notifications, so
  this also needs the paid account; development builds use the sandbox APNs
  environment.
- No public App Store release is proposed. Bundle ID and team are the
  owner's.

### 7.2 Tests (in line with `docs/TESTING.md`)

| Kind | What | Where |
|---|---|---|
| Unit (Swift) | Prompt grammar, key-code mapping (spec table), answer and risk rules, URL validation, reconnect state machine | Swift Testing in the app's package; fast, offline |
| Contract (Swift) | Decode every fixture in `crates/protocol/tests/fixtures/` that the app uses, and re-encode requests byte-for-byte | Reads the fixtures in place; a wire change fails here too |
| Unit / behaviour (Rust) | APNs JWT signing with a test key; payload builder never contains output, prompt, Command or path (property test over Event facts); 410 removes the token; 429 / 5xx retry; journal rows; key file mode and symlink refusal | `crates/daemon`, fake HTTP/2 server in process, no network |
| UI (simulator) | Notification path, dashboard, terminal attach and input, ^C sheet, at iPhone SE and iPhone 16 Pro sizes, light and dark | XCUITest against an isolated daemon on `127.0.0.1` (`isolated = true`, fake PTY), which the simulator reaches directly |
| Real iPhone (manual) | Push after hours idle, lock-screen answer with Face ID, Live Activity, Tailscale off and on, paste and dictation | Checklist in `docs/progress/`, recorded like 4.F |

`just check` stays Rust-only. A new `just ios-check` runs the Swift unit and
contract tests on a Mac; CI needs a macOS runner for it (open question 7).

---

## 8. Proposed milestone

The milestone is also added to `docs/ROADMAP.md` under **Proposed**. It is
**proposed, not approved**.

### Milestone 4.N — Native iOS app (proposed, not approved)
- [ ] Approve this design: sign-in option, APNs provider, protocol gaps, terminal engine, code location
- [ ] Swift contract tests decode the protocol fixtures the app uses
- [ ] App shell: control URL, owner sign-in (option A), Keychain, connection states
- [ ] Dashboard from the control snapshot and live stream; WAITING card answers
- [ ] Terminal on SwiftTerm: Line and Keys modes, the shell key row, answer bar, find, ^C confirm
- [x] Command blocks (fold, copy, run again, find) from the Machine's Command records and the saved output log (§4.3 gap 7)
- [ ] Device credential paired by approval in the PWA (option B), listed and removable
- [ ] Control APNs provider: key file, device tokens, queue, journal, no output in payloads
- [ ] Actionable WAITING notification with Face ID and a stale-safe answer
- [ ] Live Activities for WAITING and running cards (F11)
- [ ] TestFlight build and real-iPhone acceptance recorded

**Demo:** with the phone locked, a `[y/N]` question on a worker shows as a
notification and a Live Activity. Long-press, read the prompt, tap `y`, pass
Face ID; the Session continues and the audit log has the input line. Open
the app, paste a command into a running terminal with the system keyboard.

Rough size: 4–6 weeks for the app, 1 week for the APNs provider, 1 week for
the device credential, not counting Link v2.

---

## 9. Questions for the owner

1. **Go native at all,** given the second client to maintain? Or put the
   effort into Mobile v2 of the PWA and revisit after its real-iPhone
   acceptance?
2. **Sign-in:** device credential (B, recommended), reused 24-hour owner
   sign-in (A), or a longer sliding sign-in (C)?
3. **Apple Developer Program:** will you enroll (needed for push, Live
   Activities and TestFlight), and under which name or team?
4. **Audit by device:** should audit lines name the device ID that sent the
   input (a change to the audit record), or is the Tailscale IP enough?
5. **Lock-screen answers:** allow `y` / `n` from the lock screen behind Face
   ID, or only open the app? And should they wait for a stale-safe answer
   (§4.3, gap 1)?
6. **APNs key in backups:** leave `push-apns.p8` out of `sentinal backup`
   (recommended; restore means placing the key again) or include it?
7. **Where the code lives and how it is checked:** a top-level `ios/` folder
   in this repository (needs a line in `ARCHITECTURE.md`) or a separate
   repository? Is a macOS CI runner acceptable?
8. **Terminal engine:** SwiftTerm first (recommended), or wait for
   libghostty-vt in Swift so every client shares one engine?
9. **Order:** after Link v2, or on the v1 per-pane sockets now?
10. **Scope of v1:** are pairing approval, updates and health fine as
    in-app PWA pages, or must every screen be native?
