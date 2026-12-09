# Usability audit — December 2026 (release 2.13.0)

*Audited 2026-12-09 at commit `68546ee` (`claude/friendly-kilby-5f47f8`). Nothing was fixed in this pass.*

## Overall score: **6 / 10**

Sentinal does its core job well once it is running. A question asked in a terminal reaches the
overview and the phone within seconds. Answering it takes one tap. The phone terminal is
usable at 390 px. Where it falls short:

- **The first hour.** The docs disagree with one another, the first-run page never says where
  the Machine token is, and there is no way back from a forgotten password.
- **Failure states.** An open dashboard keeps showing a dead daemon as healthy, and the screen
  shown when the server can't be reached suggests a command that fails.
- **A few CLI rough edges.** Some commands stop or kill things without asking first.

| Area | Score | One line |
|---|---|---|
| Web app on a laptop (1400 × 900) | **7** | Clear "needs you" model and good status. Navigation is hidden, the app never says when the connection drops, and a prototype control ships. |
| Web app on a phone (390 × 844) | **6.5** | Glass shell and 46 px island match the spec, and y/n answers are excellent. The built-in keyboard has no paste, dictation or non-ASCII input, and empty metrics still show. |
| CLI (`watch`, `attach`, `login`, `top`, `doctor`, `backup`) | **6.5** | `watch` picker and `login` are good. Errors give no fix, `kill`/`backup` don't confirm, `top` overflows 80 columns, and `attach` and `watch` behave differently. |
| First-time setup and install (`PILOT.md`, `SETUP.md`) | **4.5** | `sentinal setup` is well designed, but the docs a newcomer reads first are stale and contradict each other, and password recovery is missing. |

The overall score weights the four areas equally, rounded down, because first-run problems
stop people before they ever reach the good parts.

## How this was audited

- **Code:** `web/src`, `crates/cli/src`, `docs/` (`PILOT.md`, `SETUP.md`, `CLI.md`, `README.md`,
  `releases/v2.13.0.md`, `progress/acceptance-v1.md`) and
  `sentinal-glass-handoff/specs/MOBILE_GLASS_SPEC.md`.
- **Live run:** this checkout's `sentinald` and `sentinal` were built into the main checkout's
  `target/`. The daemon ran isolated on `127.0.0.1:7620` (`isolated = true`, its own
  data/config folders in the scratchpad), with Vite on `127.0.0.1:5373` and a generated test
  password. `just dev` was not used because it needs a Tailscale address. The installed daemon
  (`~/.local/bin/sentinald`) was never touched; `sentinal backup create` was **not** run
  because it stops the installed service (see P4).
- **Test Sessions:** four, created with `sentinal watch -d`: a counter, a `[y/N]` question, a
  failing job (`--exit`) and `top`.
- **Browser:** the built-in browser at 1400 × 900 and 390 × 844.
- **CLI:** driven through a pseudo-terminal at 100 × 30 and 80 × 24.
- **Screenshots** (S1–S12) are in the session-group notes folder, `usability-audit-screens/`
  (outside the repo, not committed).
- **Not covered:**
  - a real iPhone (touch scrolling, push, Home Screen app);
  - Tailscale Serve;
  - a worker paired to a control;
  - the CLI's drawing from its own copy of the screen at mismatched sizes (only read in code);
  - screen readers (only the markup was read).

Heuristics used (Nielsen-style): **L** learnability, **D** discoverability, **E** error
messages and recovery, **F** feedback and status, **C** consistency, **A** accessibility,
**S** speed of the common tasks.

---

## 1. Web app on a laptop — 7 / 10

| Heuristic | Score | Evidence |
|---|---|---|
| F feedback and status | 8 → 6 | **Good:** the overview leads with "2 need you." and puts the waiting `[y/N]` prompt in both the island and the Needs-you card (S3). Failed Sessions show `exit 1` and the last output. **Bad:** with the daemon stopped, an open overview kept a green Machine dot, "The rest are fine." and frozen CPU/RAM for 30+ s with no warning (S10). No component shows a connection-lost state: the only "reconnecting" logic is inside `ControlReleaseCard.tsx:45-70`. |
| D discoverability | 6 | All navigation sits behind the page name in the island (`PlacesMenu.tsx`). A first-time user has to read the LearnTip to find it (S2). The empty overview ("All quiet. 0 sessions on 1 machine.") offers no "start a Session" action or `sentinal watch` hint (S2). |
| E errors and recovery | 6 | The wrong-password message is good: "Incorrect password. 4 attempts left before a 5-minute lock." (S12). The first-run page shows the raw daemon string "invalid bootstrap machine token" (S1; `crates/daemon/src/api/auth_routes.rs:314`). The unreachable screen suggests `sentinal status` (`StartupPage.tsx:99`), which needs a Session ID and fails with a usage error (exit 2). |
| C consistency | 7 | The places menu mixes labels with their prompt verbs ("Terminals · split", "Machines · machines"). The Machines table shows wire capability names ("SESSIONS, EVENTS, METRICS, ADOPT"). The desktop Session page shows "RAM 0 GB / VRAM 0 GB" for a shell Session (S4; `SessionTopBlock.tsx:126`). |
| A accessibility | 7 | **Good:** 54 `:focus-visible` rules, 61 `aria-live`/`role=status/alert` uses, and states are never colour-only (glyph plus word). **Gaps:** there are no `aria-invalid` or `aria-describedby` attributes anywhere in `web/src`, so form errors (login, setup, change password) are not tied to their fields (`LoginPage.tsx:139-150`). The pending-question drop-down covers the Session page header while a question is waiting (S4). |
| S speed of common tasks | 8 | Answering a question takes one click from any page through the island. ⌘K or `/` opens the prompt (`go`, `run`, `find`, `y`, `end`, `inbox`). Split view is one button. |
| Polish | — | Settings → Account shows a **"PROTOTYPE · Simulate session expiry"** button in real (API) mode; it is not gated on mock data (`AccountTab.tsx:156-161`). |

## 2. Web app on a phone (< 768 px, MOBILE_GLASS_SPEC) — 6.5 / 10

| Heuristic | Score | Evidence |
|---|---|---|
| Spec match | 8 | The island is a 46 px glass pill with logo, page name, ticker, needs-you count and theme button (S5). The prompt pill sits at the bottom. The y/n buttons are 52 × 48 and Machine rows are ≥ 44 px (S5). The terminal surface is solid. |
| S speed of common tasks | 8 | "y" on the overview card answers in one tap and the card leaves (S5). Ctrl combos are named on the Ctrl layer (`keys.ts:86-99`). Snippets (`&&`, `2>&1`, `\| grep`) cover the hard-to-type shell symbols. |
| Input limits | 4 | The built-in keyboard sets `inputmode="none"` on xterm's textarea (`TerminalPane.tsx:178`). Without a hardware keyboard (`PhoneTerminal.tsx:56-65`) that means: **no paste** (no clipboard code in `terminal/`), no dictation, no autocorrect, and no characters outside `keys.ts` (accents, emoji, CJK, `?` only through ⇧). Pasting a long command or a token from another app onto a running Session is impossible. The prompt sheet uses the same keyboard (S8). |
| F feedback and status | 6 | Answering "y" gives no confirmation such as "Sent y to deploy-question". The card disappears and the row's icon changes to an unexplained ⊖ (S5 → after). The phone Session page still shows "VRAM 0 GB" for a shell Session (S6). The Q13 fix in 2.13.0 hides only *undefined* values, not 0 (`PhoneSessionDetail.tsx:237`). |
| C consistency / language | 6 | The LearnTip says "tap the **search** pill", but the pill reads "go, run, find, y / n…" and its aria-label says "Open the prompt" (S5). The Session page shows the wire badge "WATCH · FULL" and two stop actions, "Stop" and "End terminal…", without saying how they differ (S6). Completion chips offer Recipes (`cargo test --workspace`, `docker compose …`) while a non-shell loop is running (S7). Tapping one types into that program. |
| E errors and recovery | 6 | A failed Session shows its exit code and last output well (S9), but there is no "Run again". The terminal route's dead end, "This Session is not available.", gives no way forward (`PhoneTerminal.tsx:106`). Completion failures are swallowed silently (`PhoneTerminal.tsx:40`). That is fine, but nothing shows when the Machine stops answering. |
| A accessibility | 7 | Keys have aria-labels, and "Space, swipe = cursor" is labelled. The keyboard toggle's visible label is a bare "⌨︎" glyph (`PhoneTerminal.tsx:95`). The island truncates the ticker to "failing-job…" at 390 px (S5). |

## 3. CLI — 6.5 / 10

| Heuristic | Score | Evidence |
|---|---|---|
| L learnability | 6 | `sentinal --help` lists 30 commands flat, with everyday and admin commands mixed. It leaks internal codes and wire terms: "(AC1)", "(5.A)", "ADOPTED / PROCESS", "COMMANDS capture" (`args.rs`). The `after_help` line about Ctrl+J is good. |
| D discoverability | 7 | The `watch` picker is clear ("Pick a Session (1–3), n for a new one, Enter for 1") and explains its scope ("Only this Machine. `sentinal login` to see your other Machines.") (`watch_pickup.rs:253`). The picker numbers rows 1–3 while `ls`/`top`/`attach` use Session IDs: picker row 2 was Session 4. |
| E errors and recovery | 5 | With the daemon down, every command prints `sentinal: daemon WebSocket failed: IO error: Connection refused (os error 61)` (`client.rs:60`), with no hint to check whether `sentinald` is running or to run `sentinal doctor`. `doctor` says "NOT CONNECTED (run `sentinal connect <control URL>` with a code …)" (`doctor.rs:192`), although the docs recommend `sentinal setup` with four-word approval. The `Config: ERROR … No such file` line names no fix, despite `PILOT.md` §4 saying "Any `ERROR` line names the fix". Typos get clap's "similar subcommands" tip, which is good. |
| F feedback and status | 6 | `sentinal attach` detaches silently (`app.rs:497-499`). `sentinal watch` prints "detached from Session N; it keeps running. Reattach with …" (`app.rs:679-683`). `kill` prints Rust debug output (`3\tKilled` via `{:?}`, `app.rs:559`). `ls` has no header row. `watch -d` prints a bare ID, which is right for scripts. |
| Safety / error prevention | 5 | `sentinal kill <id>` ends a Session at once, with no confirmation and no `--yes`. `backup create` stops the service without asking: it prints "live FULL Sessions are interrupted" *after* deciding (`backup.rs:67-74`). It always stops and starts the **installed** launchd/systemd service, even when `--config-dir` points at another install (`backup.rs:236-261`). The "interrupted" wording also predates keepers (2.12). |
| C consistency | 6 | `attach` takes only a numeric ID; `watch` takes ID, `MACHINE:ID`, title, agent or folder. `top` still shows an always-empty LOSS column (`top.rs:159`), the same problem the phone fixed in 2.13.0. |
| Layout | 6 | `top --once` rows are 117 characters (`top.rs:159-169`). In a standard 80 × 24 terminal every Session row wraps. Only the name is clipped, to 22 characters. `top` has no keys other than Ctrl-C (no select, attach or sort). |
| `login` | 8 | The password is never read from argv, a pipe or the environment. Exit codes are documented (`login.rs:24-35`). Origin errors are specific ("give only the control's origin, e.g. https://…"). |

## 4. First-time setup and install — 4.5 / 10

| Heuristic | Score | Evidence |
|---|---|---|
| L learnability | 4 | `README.md:135` sends newcomers to `docs/SETUP.md`: 941 lines that open with "Since Milestone 4.0 … Milestone 4.A aggregation" and assume a source build with Rust and cached Cargo deps (`SETUP.md:11-22`). The pilot path that actually works (`PILOT.md`, GitHub `install.sh` plus `sentinal setup`) is not the first thing anyone reads. |
| C consistency (docs vs product) | 3 | **Stale claims a new owner will believe:** <br>• "restarting `sentinald` … interrupts live FULL Sessions" (`PILOT.md:9`; `SETUP.md:221, 676, 702, 907`), although 2.12 added keepers and 2.13's notes say updates keep live terminals. <br>• Example versions `v0.1.19` (`PILOT.md:37, 94`) and `0.2.9` (`SETUP.md:930`), with the product at 2.13.0. <br>• `README.md:132` and `SETUP.md:915-925` describe enrollment as `install → sentinal connect` with a one-time code, while `PILOT.md` §5 and `SETUP.md:445` call four-word approval through `sentinal setup` "recommended". `doctor` follows the older path. |
| E errors and recovery | 3 | **There is no documented password recovery.** No doc mentions a forgotten or reset password. The login page has no "forgot password" path (`LoginPage.tsx`), and five wrong tries lock it for 5 minutes. The first-run page asks for a "Machine token" without saying where it lives (`~/.config/terminal-agent/token`) or that `sentinal setup` does this step itself (`SetupPage.tsx:10, 49`; S1). A wrong token returns "invalid bootstrap machine token". |
| F feedback | 7 | `sentinal setup` is the strongest part: it previews every change, can be run again ("Nothing to do"), restores on a failed start, and points to `sentinal doctor` (`setup/control.rs:108, 174`). `doctor --pilot` gives a clean OK/ERROR report. |
| S speed | 5 | A clean pilot has many steps: VM, Tailscale with MagicDNS and HTTPS, an operator flag, 4 downloads, a signature check, `install.sh`, `setup`, sign-in. Each is justified for security, but there is no single copy-paste block and no time estimate. Acceptance step 5 (clean install, `acceptance-v1.md`) is still unchecked, so no one has yet walked this path end to end as a new user. |
| Naming | 5 | Paths still say `terminal-agent` (`~/.config/terminal-agent/`) and a `ta` binary is installed, which looks like a different product to a newcomer. |

---

## Top 10 problems, ranked by how much they hurt a user

Size: **S** < ½ day, **M** 1–3 days, **L** a week or more.

| # | Problem | Who it hurts, and when | Suggested fix | Size |
|---|---|---|---|---|
| **P1** | **No password recovery.** No doc, page or command explains a forgotten owner password, and the login locks for 5 minutes after 5 tries. | The owner, locked out of every Machine's dashboard and phone, with no published way back. | Add `sentinal setup --reset-password` (or `sentinal password reset`) that uses the Machine token on the control, as first-run does. Link it from the login page ("Forgot it? On the control run …") and from `PILOT.md`/`SETUP.md`. | M |
| **P2** | **An open dashboard never shows that the connection is lost.** With the daemon stopped, the overview showed a green Machine dot, "The rest are fine." and frozen metrics for 30+ s (S10). | Anyone deciding from the phone or laptop whether a job is fine: stale data looks live. | Add an app-wide connection state in `LiveDataContext`. When the socket or poll fails, show "Reconnecting… · last update 21:53" in the island, grey the Machine dots, and suppress "the rest are fine". | M |
| **P3** | **Setup docs are stale and contradict each other.** "Restarts interrupt live FULL Sessions" (`PILOT.md:9`, `SETUP.md` ×4) is wrong since keepers. Example versions are 0.1.19 and 0.2.9. README sends newcomers to the source-build `SETUP.md`, and `connect` with a code competes with `setup` with four words. | Every new owner, on the first day, and anyone deciding whether an update is safe. | Point the README at `PILOT.md` as *the* install path. Move dev and source-build material out of `SETUP.md`. Remove the keeper-era claims. Replace hard-coded versions with `<version>`. Make `doctor`'s NOT CONNECTED hint say `sentinal setup`. | M |
| **P4** | **CLI destroys or stops things without asking.** `kill` ends a Session at once. `backup create` stops the service with no confirmation (`backup.rs:67-74`) and always targets the installed service, even with `--config-dir` (`backup.rs:236-261`). | An owner who mistypes an ID, or who backs up a dev or second install and takes production down. | `kill`: confirm on a terminal with "Kill 'counter' (running 2 m)? [y/N]", plus `--yes`. `backup`: count live Sessions and ask first. Refuse, or warn, when `--config-dir` is not the installed service's config. Reword the "interrupted" line now that keepers exist. | S |
| **P5** | **The phone terminal can't paste or type outside the built-in layout** (`inputmode="none"`, `TerminalPane.tsx:178`). | Anyone pasting a command, URL or token from another app, using dictation, or typing non-ASCII. | Add a "paste" key or chip that reads `navigator.clipboard.readText()` (it shows the system permission prompt) and sends it as one bracketed paste. Add an "ABC" key that switches to the system keyboard for the next line. | M |
| **P6** | **First-run page doesn't say where the Machine token is,** and a wrong token returns "invalid bootstrap machine token" (S1). | A new owner who opens the dashboard before, or instead of, running `sentinal setup`. | Add hint text under the field: "On the control run `sentinal setup` (recommended), or paste the output of `cat ~/.config/terminal-agent/token`". Map the error to "That isn't this Machine's token. …" plus the same hint. | S |
| **P7** | **Recovery hints point to commands that fail or don't exist.** The unreachable screen shows `sentinal status`, which needs an ID (`StartupPage.tsx:99`). A CLI with the daemon down prints only "daemon WebSocket failed: IO error: Connection refused (os error 61)". | Anyone whose daemon is down: the most stressful moment, with the least help. | Show `sentinal doctor` on the unreachable page. In `client.rs`, map connection-refused to "sentinald is not answering at 127.0.0.1:7420. Is it running? Try `sentinal doctor`." | S |
| **P8** | **`top` doesn't fit an 80-column terminal** (rows are 117 characters), and shows an always-empty LOSS column. | Anyone running `sentinal top` in a default terminal, a split, or over SSH: every row wraps. | Size columns to the terminal width, drop LOSS/PROGRESS when no Session has them (as the phone does since Q13), and clip the name to what is left. | S |
| **P9** | **Inconsistent feedback after actions.** `attach` detaches silently while `watch` explains how to come back. `kill` prints `{:?}` debug text. A phone "y" gives no confirmation. Empty metrics show as "0 GB" (VRAM/RAM) on both phone and desktop. | Every day, in small ways: people aren't sure an action happened. | Share one detach message between `attach` and `watch`. Print `Killed Session 3 (counter)`. Show a short toast "Sent y to deploy-question". Treat 0 VRAM on a Machine with no GPU as absent (`PhoneSessionDetail.tsx:237`, `SessionTopBlock.tsx:126`). | S |
| **P10** | **Hidden navigation and leaked jargon.** Pages are reachable only through the island's page name. The empty overview offers no way to start a Session. A "PROTOTYPE · Simulate session expiry" button ships in Settings → Account (`AccountTab.tsx:156`). CLI help shows "(AC1)" and "(5.A)". The UI shows "WATCH · FULL" and "SESSIONS, EVENTS, METRICS, ADOPT". | New users learning the product, who read internal terms as product concepts. | Give the empty overview a "Start a Session: `sentinal watch`" card. Gate the prototype row behind mock mode. Strip milestone codes from `--help`. Replace wire badges with plain words ("Full terminal", "Watched"). Group `--help` into Everyday / Setup / Agents. | S–M |

### Smaller findings (not ranked)

- `sentinal watch` picker numbering (1–3) differs from Session IDs shown by `ls`/`top`. Showing
  the ID column, or accepting IDs at the prompt, would remove the confusion.
- `ls` has no header row, and the third column prints `-` with no explanation.
- The island's question drop-down covers the Session page header while a question waits (S4).
- The overview's "While you were away" lists `failing-job failed` twice: once as the exit, once
  as the "Error detected" Event (S3).
- No form in `web/src` uses `aria-invalid` or `aria-describedby`, so screen readers don't tie
  errors to their fields.
- On the phone, the prompt pill floats over the end of a Session page's Events list (S9).
- The `doctor` check for the service always inspects the installed launchd label, even with
  `--config-dir` set to another install (`doctor.rs:292-315`).

## What is already good (keep it)

- The needs-you model: the hero count, the waiting prompt shown verbatim with y/n in the island
  and on cards, and the failed-job card with Open/Hide (S3, S5).
- Login lockout feedback: attempts left, a countdown, and a shake (S12).
- `sentinal setup`: preview, then apply, can be run again, restores on failure.
- `sentinal login` security choices and documented exit codes.
- The `watch` picker's plain-language scope line and the Ctrl+J detach hint in `--help`.
- The phone keyboard's named Ctrl layer and shell snippets.
