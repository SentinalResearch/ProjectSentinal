# Roadmap

Work top to bottom. Tick boxes as they land. Each milestone ends with a
demo you can actually use.

**Current boundary (2026-12-26):** the latest release is **v2.15.0**
(2026-12-25, signed). 236 of 270 boxes below are ticked. What is open is mostly
evidence, not code: real two-Machine and real-phone acceptance runs (4.A–4.F),
the R1 crash and upgrade tests, installers and the clean-install run (4.E).
Still code: every page from the prompt with its accessibility pass (4.I), the
iOS app's open items, which also need a real iPhone and TestFlight (4.N), and
the screen translator in the product (V2). Security and protocol items
are in `docs/AUDIT_TRACKER.md`.

The product name is **Sentinal**. The user-facing binaries are `sentinal` and
`sentinald`; `ta` and `tad` are still built as compatibility names.

> **Deliberate exception (2026-09-27):** the full `web/` UI — every screen in
> `design_handoff_sentinal/design/`, spanning what would otherwise be Milestones
> 2-4 plus the public landing page — was built up front against a mock data
> adapter (`src/data/mock`, `VITE_DATA=mock`), ahead of the milestones below
> actually landing. This was an explicit, user-approved call so the design
> system and UI shell exist before the backend does; it does not change the
> order daemon/backend work happens in. See `web/FUTURE.md` for what's mock vs.
> real per feature, and `web/QUESTIONS.md` for open questions from the build.

## Milestone 0 — Protocol (the contract)
- [x] Workspace, rules, CI, testing guide
- [x] `Machine`, `Session` + `SessionState` state machine
- [x] `Command` (with duration and outcome)
- [x] `Event` + `EventKind`
- [x] `Recipe` with parameter rendering and validation
- [x] `Envelope` with protocol version
- [x] Contract fixtures for every wire type
- [x] `Process` and `Metric` types (needed by Milestone 2)
- [x] Generate TypeScript types (`ts-rs`) for the web app

**Done when:** `just check` passes and every wire type has a fixture.

## Milestone 1 — Persistent sessions (v0.1)
- [x] `daemon` crate: spawn shell in a PTY, keep it alive
- [x] Create / list / attach / detach / resize / input / kill over WebSocket
- [x] Screen state via VT parser, sent on reattach
- [x] Scrollback ring buffer + compressed on-disk log
- [x] Minimal `cli` to attach from another terminal
- [x] Minimal web page with xterm.js
- [x] Safe daemon config, localhost/Tailscale binding, token auth, audit log
- [x] systemd and launchd user service files
- [x] Fast fake-backed tests plus ignored real-PTY and Playwright smoke tests

**Demo:** start `python long_job.py`, close everything, reattach from your phone.

## Milestone 1.1 — Single-user authentication
- [x] Persist one Argon2id password hash; bootstrap setup with the machine token
- [x] Issue 24-hour browser session tokens; enforce expiry, logout, and password-change revocation
- [x] Lock password login for five minutes after five failed attempts per client IP
- [x] Keep machine-token authentication for the local CLI
- [x] Wire setup, login, logout, expiry, and password changes through the web adapter
- [x] Protect the authentication HTTP contract with fixtures, daemon tests, Vitest, and Playwright

**Demo:** bootstrap one owner password, sign in from a browser, and use the same
persistent Sessions without exposing the machine token again.

## Milestone 2 — Command tracking + metrics (v0.2)
- [x] Shell hooks (zsh, bash, fish) emitting OSC 133
- [x] Auto-source hooks while preserving user shell configuration
- [x] Streaming OSC parser handles arbitrary byte splits and malformed input
- [x] Command tracker records start/end/exit code, cwd, events, and session state
- [x] `store` crate: ordered SQLite migrations, WAL, history, events, and FTS5 search
- [x] Metric retention downsamples raw samples into one-minute averages
- [x] Restart recovery marks orphaned sessions `INTERRUPTED`
- [x] Per-session process tree plus machine CPU/RAM metrics
- [x] Optional NVIDIA GPU metrics behind the `nvidia` feature
- [x] Debounced `RESOURCE_HIGH` events after three consecutive samples
- [x] Stream subscribed session metrics over WebSocket
- [x] Real web history/search and live session resource bars
- [x] Fast tests plus ignored zsh/bash/fish integration coverage

**Demo:** history view with ✓/✗, durations, and live resource usage.

## Milestone 1b — Any terminal into Sentinal (priority, v0.2.x)

This is the next product priority. It is delivered in reviewable stages so
the safety-sensitive shell integration does not land as one large change.
The normative capability and safety rules live in `docs/CAPTURE_MODES.md`.

### 1b.0 — Contract and local ingress
- [x] Add `SessionOrigin`, `CaptureLevel`, and the required Session process identity to the protocol
- [x] Define `CREATE_SESSION` watch fields plus `REGISTER_SHELL`, `SHELL_COMMAND_STARTED`, `SHELL_COMMAND_FINISHED`, and `ADOPT_PROCESS` with hand-reviewed fixtures
- [x] Add capture capability helpers used by daemon and web authorization (daemon enforces now; web consumes them in the capture-aware UI stage)
- [x] Add a private per-user Unix socket with mode `0600` and peer-UID verification
- [x] Reject input/resize/kill for capture levels that do not own a PTY
- [x] Add `docs/SECURITY.md`, `docs/CLI.md`, and `docs/SHELL_HOOKS.md`

### 1b.A — Sentinal Watch
- [x] `sentinal watch`, `watch -- <command>`, and `watch -t <title> -- <command>`
- [x] Start in the caller's cwd, set origin `WATCH`, capture `FULL`, and attach immediately
- [x] Preserve structured argv without evaluating terminal output or concatenating shell text
- [x] Set and enforce `SENTINAL_SESSION_ID` so Watch cannot nest
- [x] A closed client only detaches; the Session and process survive
- [x] Daemon unavailable returns a clear non-zero error and never runs the command unwatched

### 1b.B — External shell hook
- [x] `sentinal hook zsh|bash|fish`, plus idempotent install and exact uninstall
- [x] Register ordinary shells as `SHELL_HOOK` / `COMMANDS` Sessions
- [x] Report Command start, finish, cwd, duration, and exit code through the local socket
- [x] Inside a FULL Session, continue using OSC and never double-count through the socket
- [x] Background reporting is silent when unavailable and measures under 5 ms prompt overhead
- [x] Shell PID liveness ends the reduced-capture Session

### 1b.C — Auto-wrap and Adopt
- [x] `sentinal auto on|off|status`, off by default
- [x] Skip IDE task runners, scp/rsync, non-interactive SSH, nested Sessions, and `SENTINAL_DISABLE=1`
- [x] If the daemon does not answer, auto-wrap falls through to a normal shell within 300 ms
- [x] `sentinal adopt <pid> [--log <path>] [-t <title>]` and `adopt --pick`
- [x] Permit same-user processes only; adoption is read-only
- [x] Detect process exit as “Ended · exit code unknown” and never infer an exit code
- [x] Detect redirected stdout/stderr off the prompt hot path where the OS supports it

### 1b.D — Adopted log tail and UI completion (lands with Milestone 3)
- [x] Read-only tail handles append, truncate, rotation, partial lines, and bounded buffering
- [x] Feed tailed bytes through the deterministic watcher pipeline
- [x] Upgrade adopted capture from `PROCESS` to `PROCESS_LOG` when a log is active
- [x] Show a capture badge and one-line limitation on every Session surface
- [x] Hide attach/input/kill actions when the capture level cannot support them
- [x] Offer “Watch fully next time” from reduced-capture Sessions

### 1b release gates
- [x] Real daemon data is the default; mock fixtures require explicit demo mode
- [x] One-command Tailscale-only development launcher starts daemon and web UI together
- [x] Explicit mock-only user-testing scenarios are repeatable, resettable, and unavailable in real API mode
- [x] Fast unit, contract, script, fake-process, and UI capability tests pass
- [x] Hook latency benchmark records p50/p95/max and p95 is below 5 ms
- [x] Auto-wrap timeout test proves fail-open within 300 ms without sleeps over 100 ms
- [x] Real zsh, bash, and fish matrix passes on both Linux and macOS (macOS 2026-10-01, Linux pop-os 2026-10-03)
- [x] Manual Watch demo survives terminal close and reattaches through CLI and phone
- [x] Privacy audit confirms no raw keystroke payload is stored on disk

**Demo:** from an ordinary terminal, run `sentinal watch -- python long_job.py`,
close the window, then attach to the same process and screen from another
terminal or phone.

### 1b.E — Finished Session lifecycle and output replay
- [x] Finished FULL Sessions remain viewable but reject input, resize, signals, and kill before touching a closed PTY
- [x] Web terminal becomes visibly read-only for `COMPLETED`, `FAILED`, and `INTERRUPTED`
- [x] “Continue in new Session” reuses safe metadata but never claims to resurrect the old process
- [x] Persisted `.log.zst` output is available through a bounded authenticated replay/export path
- [x] Errors name the Session and terminal state instead of exposing an OS `EIO`
- [x] Regression coverage proves rejected input is not written or input-audited

**Demo:** open a completed Session, inspect its saved output without PTY errors,
then continue in a new FULL Session with the same cwd.

## Milestone 1c — Deployable worker and two-host acceptance
- [x] `just agent` runs a daemon-only worker on its exact Tailscale address in real API mode
- [x] `just control WORKER_IP=...` runs the web UI against one remote worker without starting a local daemon
- [x] A release installer installs `sentinal`, `sentinald`, shell assets, safe config, and the existing user service
- [x] Upgrade and uninstall preserve user data and credentials unless deletion is explicitly requested
- [x] `docs/SETUP.md` documents macOS/Linux, Tailscale ACLs, service inspection, backup, and recovery
- [x] A two-host manual checklist proves Watch → detach → browser attach → exit/kill → SQLite/log/audit
- [x] The worker package remains the daemon + CLI + hooks; no duplicate “watcher agent” process is introduced

**Demo:** install the worker on one Machine, run only the control UI on a
second Machine, and complete one real Watch handoff over Tailscale.

## Milestone 1c.1 — Tailnet bootstrap and private package delivery
- [x] Approve the package-service, release-manifest, HTTPS, and integrity design before implementation
- [x] Build versioned Linux/macOS worker bundles for supported architectures from the existing worker package
- [x] Serve a bounded release manifest, immutable artifacts, and `install.sh` from an owner-controlled Tailnet control Machine
- [x] Verify target, length, compatibility, and checksum before invoking the existing installer
- [x] Installation never enrolls or receives a pairing secret; it ends visibly `UNPAIRED`
- [x] Reinstall/update preserve config, credentials, Machine data, SQLite, logs, adapters, and recipes
- [x] `sentinal doctor` reports install/service/Tailscale health without connecting implicitly
- [x] Prove curl install on an available real peer and retain the offline/source-tree install path

**Demo:** copy one Tailnet HTTPS curl command onto a fresh Linux Machine,
install the worker, and see `UNPAIRED` plus the separate `sentinal connect`
next step.

## Milestone 1d — Session continuation history
- [x] Approve the additive lineage wire/storage proposal before implementation
- [x] Persist a linear predecessor/successor relationship across browser and daemon restart
- [x] Continue a finished FULL Session atomically into one distinct UI/FULL Session generation
- [x] Preserve each generation's immutable output, Commands, exit result, Metrics, and audit boundary
- [x] Present bounded combined output with visible generation boundaries and version navigation
- [x] Route input, resize, signals, and kill only to the latest live generation
- [x] Prove duplicate/concurrent Continue requests create exactly one successor
- [x] Resume in place: a new shell in the same Session, its text kept on screen, across restarts and crashes (2026-12-25)

**Demo:** finish a Session, Resume it twice across page reloads, and see the
same Session at the same address with everything it printed, one mark line per
resume, and a working prompt below.

## Milestone 3 — Events + watcher (v0.3)
- [x] Event engine (raw observations → persisted and live `Event` values)
- [x] Generic watcher (waiting for input, possibly stalled, errors, warnings)
- [x] Adapters: training, pytest, vLLM/llama.cpp, and Cargo
- [x] Declarative TOML regex adapters with bounded deterministic loading
- [x] Deterministic `Health` contract, persistence, evidence, and web card
- [x] Bounded persisted Event replay and real web Event timeline/progress
- [x] Saved-log snapshots, rate-limit tests, and synthetic Health/resource coverage
- [x] Complete Milestone 1b.D adopted-log ingestion and watcher coverage

## Milestone 4.0 — Secure Machine enrollment
- [x] Complete the mandatory pairing threat-model and wire-format review before implementation
- [x] Generate short-lived, single-use pairing authority without exposing the Machine token to a browser or control service
- [x] Persist an immutable Machine ID separately from its owner-editable display name
- [x] `sentinal connect` pairs one installed worker through a hidden prompt/stdin and never accepts a pairing code in argv or a URL
- [x] Exchange the one-time code for a unique revocable Machine credential; the Machine token stays local
- [x] Persist the owner-controlled Machine registry, connection state, last seen, and per-Machine credential metadata locally
- [x] Rename, reconnect, disconnect, and revoke one Machine without reinstalling it or affecting another
- [x] Audit pairing creation, exchange, expiry, revocation, and failed attempts without logging secrets
- [x] Document HTTPS/Tailscale Serve and explicit allowed browser origins

**Demo:** install a worker, choose Add Machine in the control UI, run
`sentinal connect CONTROL_URL --name "RTX PC"`, enter the code at the hidden
prompt, and see the stable Machine ID appear under that display name.

## Milestone 4.A — Multi-Machine aggregation
- [x] The local control Machine connects independently to every enrolled daemon; there is no required cloud service
- [x] Namespace Session/Command/Event identities by Machine in the web data layer
- [x] Isolate failures and show offline Machines with last-seen time
- [x] Route attach, input, Metrics, history, and search to the owning Machine only
- [x] Prove two fake daemons in Playwright
- [ ] Complete the two-real-Machine routing acceptance run in `docs/progress/milestone-4a.md`

## Milestone 4.B — Recipes + notifications + mobile dashboard (v0.4)
- [x] Recipe files in `recipes/`, launch from UI
- [x] "Save as recipe" after a successful command
- [x] ntfy notifications for completed / failed / waiting / stalled
- [x] Phone PWA shell: Machines → Sessions → attach → run Recipe at 390×844
- [x] Serve and verify the production-built PWA from the authenticated control origin
- [ ] Complete the two-real-Machine V1 demo in `docs/progress/milestone-4b.md`

## Milestone 4.C — Real notifications and mobile acceptance
- [x] Inspect the current notification, authentication, routing, package-service, and PWA boundaries
- [x] Approve the notification delivery, navigation, production PWA, and browser-cookie design
- [x] Deliver structured Event notifications through a bounded persistent retry queue
- [x] Keep notification text and journal metadata free of output, Command text, paths, and credentials
- [x] Route ntfy actions through login to an exact namespaced Machine and Session
- [x] Replace production browser bearer storage and WebSocket query tokens with an HttpOnly owner cookie
- [x] Package and atomically serve the production PWA from the existing Tailnet control origin
- [x] Show per-Machine notification configuration and bounded delivery history on mobile
- [x] Pass production-build Playwright with two fake workers and `just acceptance`
- [ ] Complete and record real-phone acceptance against the macOS and Linux workers

**Demo:** a structured Event on either enrolled Machine reaches the owner's
phone; tapping it signs in when necessary and opens that exact Machine and
Session in the production Tailnet PWA.

## Milestone 4.D — Native Push Gateway
- [x] Approve the control-owned Web Push, worker outbox, subscription, key-lifecycle, SSRF, dependency, and ntfy-migration design
- [x] Keep VAPID keys and browser subscriptions owner-only on the control Machine
- [x] Forward eligible structured notification intents from enrolled workers over authenticated Machine links
- [x] Deliver encrypted Web Push through a bounded persistent provider queue without blocking Event or PTY paths
- [x] Add explicit PWA permission, device subscription, removal, refresh, and notification-click behavior
- [x] Preserve the 4.C rules, privacy-safe presentation, deduplication, journal, and exact namespaced Session routing
- [x] Retain ntfy only through the approved explicit compatibility/migration policy, with no accidental duplicate delivery
- [ ] Prove production PWA delivery on a real phone and record unavailable native-app/APNs/FCM coverage honestly

**Demo:** install the production Sentinal PWA, subscribe it from Settings,
produce a stored Event on either enrolled Machine, receive an encrypted push
without an ntfy server, and tap it to open the exact Machine and Session.

## Milestone 4.D.1 — Incremental aggregation and control read model
- [x] Approve the bounded projection contract, stored field classification, retention, and mixed-version behavior
- [x] Coalesce direct adapter initialization and replace full Event replay with cursored, on-demand detail reads
- [x] Persist and compact an authenticated worker projection outbox with snapshot/resync recovery
- [x] Materialize privacy-minimized Machine and Session dashboard state in control SQLite
- [x] Hydrate the PWA with one bounded control snapshot and one ordered control-origin live stream
- [x] Keep every terminal byte and live action routed to, and authorized by, the owning worker
- [ ] Prove constant critical-render request counts at 10 Machines / 1,000 Sessions and record real-Machine before/after evidence
  — the 10M/1,000S constant-request-count fixture is done (`web/src/data/api/scale.test.ts`); the real-Machine before/after
  evidence table in `docs/progress/milestone-4d1.md` is still all `pending` and needs the owner's own hardware

**Demo:** reload the production PWA while one worker is offline, immediately
see both Machines' bounded last-known dashboards from the control, then attach
to a live Session through its authoritative worker without a per-Session Event
request storm.

## Milestone 4.E — V1 installation, discovery, and private pilot
- [x] Approve the release trust, installer formats, discovery, approval-pairing contract, and private-VM threat model
- [ ] Ship normal installers for the approved macOS/Linux targets plus a verified curl/archive fallback
- [x] Add idempotent `sentinal setup` for CONTROL, WORKER, and manual recovery paths
- [x] Discover controls only from bounded Tailscale peer data and verified MagicDNS HTTPS origins
- [x] Add expiring click-to-approve pairing with matching verification words and code fallback
- [ ] Publish and verify private stable/beta releases, Machine-scoped update status, rollback, and data preservation
      Stable releases v2.10.0–v2.14.0 are signed and published with `just ship`, and `sentinal release` has
      `--channel stable|beta`. Still to record: a beta release, per-Machine update status, a rollback and
      data preservation across it.
- [x] Update the control like a worker: signed release watch, one-button update with health check and rollback, then workers in order; optional automatic-when-idle policy (control side; workers follow in step 7)
- [ ] Deploy one single-tenant control on a small Tailnet VM with no public Sentinal port
      Deployed: `sentinal-control-one`, a Debian 13 cloud VM (confirmed 2026-11-08,
      `docs/progress/milestone-4a.md`). Still to record: that no Sentinal port is public.
- [ ] Complete clean-state Mac/Linux install → discover → approve → Watch → push → update acceptance

**Demo:** install a worker without editing configuration, run `sentinal setup`,
select the discovered private control, approve the matching request in the PWA,
then Watch a Command and receive its notification. Publish one update and
apply or roll it back from the exact Machine without exposing credentials.

## Milestone 4.F — Mobile web experience
- [x] Approve the screen inventory, breakpoint, navigation, data-gap, sheet, and phone-terminal plan
- [x] Phone shell below 768 px: top bar, title switcher Menu (N1) and Search (N2), back bars with edge swipe, safe areas; desktop unchanged
- [x] Notification path: Overview, Session detail, Waiting, Opened-from-failure, Terminal + key bar, Ctrl-C sheet
- [x] Lists: Terminals stack, History + filters sheet, Recipes, Run Recipe
- [x] Settings (formerly More): Machines, Projects, Notifications chips, Account, Theme; public Landing, Features, Sign in
- [x] Production Playwright at 390×844, 320×568, and landscape with per-screen screenshots
- [ ] Record real-iPhone acceptance of every screen and the push → exact Session path

**Demo:** tap a push on an iPhone, land on the phone Session screen for that
exact Machine and Session, answer its prompt or open the full-screen terminal,
and confirm Ctrl-C from a bottom sheet — with the desktop layout unchanged.

## Milestone 4.I — Glass shell, desktop (v0.3.0)
Design source: `sentinal-glass-handoff/` (`START_HERE.md`, `specs/GLASS_SPEC.md`,
`specs/MOBILE_GLASS_SPEC.md`, `design/`); spec changes are listed in its `CHANGELOG.md`.
Desktop shell from 768 px (768–1023 px stacks the dashboard's right column); phones get the
glass mobile shell and built-in terminal keyboard (4.I mobile, below).
- [x] Glass tokens and `GlassPill` / `GlassPanel` / `AttentionCard`, with a no-`backdrop-filter` fallback
- [x] Shell: no sidebar on desktop; Live island with the FAILED > WAITING > STALLED > RUNNING ticker. Its page name drops down the main places (owner decision after real use, `docs/PLAN_DAILY_USE_AND_WATCHER.md` A2)
- [x] Prompt: ⌘K, `/`, island button; deterministic `go`, `y|n`, `run`, `find`, `split`, `kill`, fuzzy fallback
- [x] Sheets: back history of up to 3 pages, ⌘[ to pop, restore keeps scroll and terminal attachment
- [x] Dashboard: needs-you cards with inline actions, Machine lanes with sparklines, "While you were away"
- [x] Session page: full-height terminal left, details right, fitted with a ResizeObserver
- [ ] Every page reachable from the prompt; `/`, `y`, `↵` answers a WAITING Session from any page; accessibility audit ≥ 95.
      Project pages now work on a control: the projection carries each
      Session's project ID (Q17, 2026-12-02), and `go #<project>` opens one
      in the real two-worker run (`e2e/projection-acceptance.spec.ts`).
      Still open: the audit gaps below. `/ y ↵` is proved on every route with
      mock data (`shell/answerAnywhere.test.tsx`). The audit: axe-core finds
      no WCAG 2.1 A/AA violation on the sign-in, setup and every app page
      as a control shows it, desktop and phone, light and dark, plus the
      prompt, places menu, notifications, confirm and Add Machine dialogs
      (`e2e/accessibility.spec.ts`, 2026-12-01). Not audited: the terminal's
      own output, a project page with data, other dialogs. The Lighthouse
      score itself was not run

- [x] 768–1023 px uses the desktop glass shell (START_HERE.md), dashboard right column stacked
- [x] Phone shell: `MobileIsland` on top, `PromptPill` at the bottom; top bar and menu removed
- [x] Phone dashboard (MOBILE_GLASS_SPEC §2)
- [x] `TermKeyboard`: chip strip, accessory row, letters / symbols / Ctrl layers, latch and lock, repeat, space-swipe
- [x] Terminal integration: no OS keyboard (`inputmode="none"`), bytes to the PTY, ⌨︎ toggle, hardware-keyboard detection, refit
- [x] Prompt sheet with the built-in keyboard; same grammar as desktop
- [x] ^C confirm: hold-to-send on jobs running ≥ 30 s

**Demo:** see what needs you in the island, press `/`, `y`,
`↵` to answer a waiting prompt from any page, and step back through the last
pages from the sheets on the right.

## Reliability R1 — Daemon-restart-resilient FULL Sessions
Built as T5 of the terminal upgrade package (`prompts/13-terminal-upgrade-package.md`,
report `docs/progress/terminal-upgrade.md`, tasks in `docs/TASKS.md` section T).
- [x] Approve a keeper-process architecture and shutdown/upgrade semantics before implementation (2026-11-24, `docs/R1_KEEPER_DESIGN.md` §13)
- [x] A per-Session owner keeps the PTY and log alive while `sentinald` restarts
- [x] A restarted daemon securely reclaims same-user keepers and rebuilds screen/tracker state
- [x] Missing, foreign, or inconsistent keepers fail closed and mark the Session interrupted
- [ ] Service upgrade and crash tests prove the process, screen, log, and audit boundary survive.
      Crash and restart: real-process tests pass on macOS. Still open: a real
      `sentinal update` with a full-screen program running, and keepers on
      Linux (systemd scope, `SO_PEERCRED`, memory, Q5)

## Terminal upgrade package T — start anywhere, pick up anywhere
Replaces the open parts of 4.G and R1. Prompt `prompts/13-terminal-upgrade-package.md`.
- [x] T0 Watcher and daemon fixes (13 items, each with a test that failed first)
- [x] T1 Display fixes without a protocol change
- [x] T2 Authoritative screen on `libghostty-vt` (Intel Macs dropped by the owner)
- [x] T3 One size per Session, set by the latest active viewer
- [x] T4 `sentinal watch` picks up from any Machine; `sentinal login`
- [x] T5 Keepers: Sessions survive a daemon restart (see R1 above for what is open)
- [x] Text over text: the CLI paints a window of any size from a local screen; the phone fits rows and scrolls by touch (`docs/TERMINAL_ENGINE_OPTIONS.md`)
- [ ] Owner tries by hand: real `claude` for T4.4, `sentinal login` from a second Machine, the CLI side of T3

## Milestone 4.H — Measure Sentinal on real Machines
Prompt `prompts/11-milestone-4h-observability.md`; measurements in `docs/progress/milestone-4h.md`.
- [x] Continuous measurements on the control, health page, downloadable anonymised report
- [x] First baseline report from the owner's Tailnet (2026-10-24)

## V2 — Intelligence

> Proposed expansion (search, autocomplete, agent API, screen translator in
> the product): see `docs/PLAN_V2_AI.md`. Not approved yet; nothing below
> changes until it is.

- [ ] Tool API for the agent (same permissions as a user, capped at Level 2)
- [x] Synthetic screen-translator eval harness, rules baseline, model runner, and scorer (`eval/`)
- [ ] Hand-labelled real-screen eval set (100–200 captured screens) as the decision metric
- [x] First fine-tune: Qwen3-0.6B screen translator, F1 0.978 synthetic test / 0.914 real logs (`docs/progress/v2-translator-eval.md`)
- [x] FunctionGemma 270M training and eval format with a template self-check (`eval/functiongemma.py`, `just train-functiongemma`)
- [x] First FunctionGemma translator run, scored against `sentinal-qwen3-0.6b`: on a Colab T4 (2026-12-14), test F1 0.892 against 0.978, 0.702 against 0.909 on held-out formats (`docs/progress/v2-translator-eval.md`)
- [x] Guards in code (`intelligence/`): ANSI and secret cleaning before the model, schema checks, grounding of numbers, paths, URLs and prompts; 0 false rejections on the test split
- [ ] Guarded translator in the product: daemon trigger, `propose_events`, inferred markers in the UI (needs the agent API)
- [ ] Fine-tune small model (FunctionGemma 270M / Qwen3-0.6B) for
      NL → tool call routing, then command classification, then triage
- [x] 6.6 step 1, Explain failures by fixed rules: the reason, its proof line and what changed since the last success (design `docs/EXPLAIN_FAILURES_DESIGN.md`; report `docs/progress/milestone-6.6.md`)
- [ ] 6.6 seen by the owner on a real failure on the PC
- [x] 6.6 step 2, a small local model for what the rules miss, off by default: `sentinal think` (design `docs/EXPLAIN_FAILURES_MODEL_DESIGN.md`)
- [x] Settings → Local model: turn it on per Machine, choose between the model files and engines that are there, and ask it real cases with known answers (2026-12-26)
- [x] A full test there: 120 labelled failures, with right answers, mistakes, times and memory kept per Machine, model and engine to compare (2026-12-26)
- [x] `sentinal-engine` for that model on a Mac, built on llama.cpp: a typical answer in 0.10 s instead of 0.44 s (E0 and E1 of `docs/MODEL_ENGINE_DESIGN.md`, 2026-12-26)
- [x] `sentinal-engine` on Linux, twice as fast on processors with AVX-512; not loaded when memory is short (E2, 2026-12-26)
- [x] `sentinal-engine` in the release, with the model as a signed separate download (E3; published 2026-12-26 as `model-1`)
- [ ] 6.6 step 2 judged on 30 of the owner's own "Was this right?" answers: 90 % right, an invented cause at most 1 in 20
- [x] First small model for explaining failures and seven smaller jobs, trained on the owner's PC; not in the app (`docs/progress/small-model-night-1.md`)
- [ ] Heartbeat, journal, summaries
- [x] 6.4 Agent state over the local socket, sandbox Sessions, agent skill file (`prompts/12-milestone-6d-agent-sandbox-state.md`; design `docs/AGENT_STATE_DESIGN.md`; report `docs/progress/milestone-6.4.md`)
- [x] 6.5 Agent task progress (task, step N of M, time on task, ETA) and the Agents view (`prompts/14-milestone-6e-agent-progress.md`; needs 6.4; report `docs/progress/milestone-6.5.md`)

## Milestone 4.N — Native iOS app
Design: `docs/NATIVE_APP_DESIGN.md`. Approved by the owner on 2026-12-11 with
the recommended choices: SwiftUI, SwiftTerm for the terminal, code in `ios/`
in this repository, owner sign-in first and device pairing later. The
protocol gaps in its §4.3 are still open and are decided before the step that
needs each one. The PWA stays the supported phone client.
- [x] Approve the design: sign-in option, terminal engine, code location (2026-12-11)
- [x] App shell, Overview and Session on demo data, wire types tested against the protocol fixtures (`ios/`, `just ios-check`)
- [x] App shell: control URL, owner sign-in (option A), Keychain, connection states
- [x] Dashboard from the control snapshot and live stream; WAITING card answers (prompt text from the owning Machine; tried against an isolated control)
- [x] Terminals tab: every Session per Machine with live metrics, one tap into the terminal, New terminal and End terminal…; Machines without a projection asked directly (2026-12-12)
- [ ] Terminal on SwiftTerm: Line and Keys modes, the shell key row, answer bar, find, ^C confirm
      Built and tried against an isolated control (2026-12-12): attach with history, Session size,
      Line and Keys (automatic for full-screen programs), key row and Ctrl grid with ^C hold, answer bar,
      pinch to zoom; find in the scrollback with Back to live; size reports that settle and
      hold while a sheet is open (2026-12-12). Still open: a real-iPhone try
- [x] Command blocks (fold, copy, run again, find) from the Machine's Command records and the saved output log; no protocol change (design §4.3 gap 7, 2026-12-12)
- [x] Ended terminals replay at the sizes they were drawn at: the daemon saves each size change beside the output log and sends it as `X-Sentinal-Output-Sizes`; an additive header, approved by the owner (2026-12-13)
- [x] The app signs in as a named device (`device_name`, from dev's device sign-ins) and keeps its saved expiry in step with the control's, so it stays signed in 30 days from its last use; a control from before device sign-ins still gives 24 hours
- [x] Settings lists the signed-in apps (`GET /api/v1/auth/devices`), marks this iPhone, and signs any of them out (`…/revoke`)
- [x] History tab: newest Commands on every Machine (`GET_HISTORY` with no Session), and `SEARCH` over terminals, Commands, Events and allowed output, with All / Failed / Running; a Machine that does not answer is named, not fatal; Recipes left to the web app (2026-12-13)
- [x] Hiding a finished terminal hides it on its Machine (`DISMISS_SESSION`), and Terminals → Hidden restores it (`RESTORE_SESSION`); deleting stays in the web app
- [x] Compose-line suggestions from the Machine's own history (`COMPLETE`, 5.A): up to three over the terminal, a tap fills the line and never sends; failed ones only when asked (Settings → Terminal)
- [x] Light appearance (System / Light / Dark in Settings) from the web app's light tokens; the terminal stays dark in both
- [x] Three taps on the `/.` open the About screen: the logo cuts in, then project, version, build (commit and date stamped at build time), control and device in small type; one tap does nothing
- [x] Settings in groups: account, This iPhone (Appearance, Terminal, Notifications), Control (Machines, Signed-in apps), About
- [x] Terminal rows and the Session page show what an AI agent reports (step N of M, task, blocked detail, time left) or what Sentinal detected; Terminals filters to AI agents only
- [ ] Device credential paired by approval in the PWA (option B), listed and removable
- [x] Control APNs provider: key file, device tokens, queue, journal, no output in payloads (dev 6ac3eaa)
- [x] The app answers `[y/N]` with `ANSWER_PROMPT` `text` and the question's `event_id` (a newer question refuses it, nothing typed) and reads the question with one HTTP request; older Machines keep the typed answer and the socket read
- [x] The app registers its APNs token on `POST /api/v1/push/apns-devices` while notifications are on, takes it off the list when turned off or signed out, and opens the terminal a notification names
- [ ] Actionable WAITING notification with Face ID and a stale-safe answer (app side built: y / n actions with `.authenticationRequired`, answering the pushed `event_id`; needs a simulator and real-iPhone check)
- [ ] Notification service extension that shows the question's text, read over the Tailnet
- [ ] Live Activities for WAITING and running cards (`docs/TASKS.md` F11)
      Built without push (2026-12-13): one activity for the control on the lock screen and in the
      Dynamic Island (counts, the first three terminals by name and Machine, running timers, never
      output or the question), started and updated by the app, stale after 15 minutes away; a row
      opens its terminal (`sentinal://session/<machine>/<id>`). Redrawn in the app's look (2026-12-13):
      One terminal or a list of three (Settings), the Dynamic Island with a progress ring, light or dark
      with Appearance; bars only for real progress (a reported percent, an agent's steps, or its estimate,
      which the lock screen fills by itself). Still open: APNs updates from the control
- [ ] TestFlight build and real-iPhone acceptance recorded

**Demo:** with the phone locked, a `[y/N]` question on a worker shows as a
notification and a Live Activity; read the prompt, tap `y`, pass Face ID, and
the Session continues with the input in the audit log.

## Milestone 4.K — Web redesign, direction E
The owner chose direction E and asked for it to be built (2026-12-25). It
replaces the look and the menus of the glass shell; the prompt, sheets,
terminal and data stay as they are. One page at a time.
- [x] Colours, type, the top menu bar, the phone's bottom bar and full-page menu (2026-12-25)
- [x] Sessions page for desktop and phone: one Session that needs you open, the rest in a list, dots for progress and memory (2026-12-25)
- [x] Status colours: blue needs you, black or white runs, grey is the rest, red only for errors and destructive buttons; terminals, their keyboard and Resumed tags follow the theme (2026-12-25)
- [x] Machines as a network map: this browser, the control and the Machines linked to it, with memory and open Sessions around each; the chosen Machine opens below (2026-12-25)
- [x] Agents, History, Recipes, Split view, Settings, a Project's page, Hidden Sessions and saving a Command as a Recipe (2026-12-25)
- [x] Session page: the new look in the details; the terminal stays in its resizable left half (2026-12-25)
- [x] New session: the Machine chooser in the new look (2026-12-25)
- [x] Decided: a Session's terminal stays beside its details, not at full width as drawn (2026-12-25)
- [ ] Decide: New session as a full page, as drawn, or the small chooser it is now
- [x] Sign-in drawn: ready, wrong password, locked, no answer, first run (2026-12-25)
- [x] Sign-in built as drawn, with the animated mark: red dot for a wrong password and a lock, grey without an answer (2026-12-25)
- [x] The five shared animations that CSS modules had silently switched off play again: button spinner, running badge pulse, Sessions and Project fade-in, Add Machine bar; a test keeps it so (2026-12-25)
- [x] Jobs, and Settings → Machines, Agent access, Notifications and Diagnostics rebuilt from the approved draft: the plan for the night, one page per Machine, switches instead of a grid, what each agent may do, and "Everything works" with what is good beside each value (2026-12-26)
- [x] One theme everywhere: search opens out of its pill across the page, notifications and pop-ups are paper with an edge, no blur, shadows or tinted cards; `theme.test.ts` refuses a colour, shape, font or curve that is not a token (2026-12-25)

**Demo:** open Sessions on a phone and on a desktop, answer the question on
top, and watch the next one take its place without a double tap answering it.

## Milestone 4.J — Job queue
Design: `docs/JOB_QUEUE_DESIGN.md`. Approved by the owner on 2026-12-24 with
the recommended choices. J1, J2, J4 and the first two parts of J3 are built; the owner
chose on 2026-12-26 not to wait for the weeks of use of J1. J5 needs
its own approval. Their detailed design,
`docs/JOB_QUEUE_J3_J5_DESIGN.md`, was approved on 2026-12-26.
- [x] Approve the design and the word Job (2026-12-24)
- [ ] J1 Watch: which processes hold each GPU's memory, with their arguments and Session (`docs/TASKS.md` F5); checkpoints seen; "can this be paused safely?" with the reason. Controls nothing
      Built (2026-12-24): GPU memory and "Can it be paused safely?" on the web Machine page, for Commands
      that use a GPU or look like training. Still open: a try on the owner's PC with a real training run
- [ ] J2 List: Jobs, checks before accepting, order, the evening list; the owner starts each one
      Built (2026-12-25): the Jobs page on web and phone, and `sentinal job` in the terminal. Still open: a try on the owner's PC with a GPU Job
- [ ] J3 Queue: approved lists run by themselves; states, crash recovery, retries, morning summary, Hands off
      J3.1 built (2026-12-26): approve and run a list, Hands off, staying awake, recovery. J3.2 built (2026-12-26): retries, time limit, runs, and one GPU for each Job. J3.3 built (2026-12-26): evening and morning messages, questions, their times, and `ask_first`; tried on the Mac with ntfy only. Still open: a real message on the owner's phone, and a night with a real list
- [ ] J4 Pause: stop after a checkpoint, freeze, and I'm using this
      Built (2026-12-26) on the web, the phone and `sentinal job`. Tried on the owner's PC with a small CUDA run and a real model (2026-12-26). The 2-hour reminder is a message since J3.3
- [ ] J5 Both Machines on one board
- [ ] JX Experiment on the owner's PC: GPU memory to RAM, and snapshots to disk; built only if the test Job passes

**Demo (J1):** start a training run by hand on the PC; the Machine page names
the process holding the GPU, its Session and its memory, and says whether it
could be paused without losing progress, and why.

**Demo (J2):** add two Jobs, one with a missing input; the Jobs page shows one
ready and one needing attention. Start the ready one, restart Sentinal while
it runs, and see it end as done or failed with its exit code.
