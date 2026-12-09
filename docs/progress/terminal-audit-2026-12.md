# Terminal audit — December 2026 (release 2.13.0)

*Audited 2026-12-09 at commit `68546ee`. Scored against a bar of **perfect**: 10 means a person
cannot tell the Sentinal terminal from a native one (iTerm2, Ghostty, Terminal.app) and it never
loses a terminal or a keystroke. Nothing was fixed in this pass.*

## Terminal score: **5 / 10**

The terminal *draws* very well, close to native. It does not yet *keep* very well.

**Strengths:**
- Colours, text styles, wide characters, box drawing and fast output are near native.
- The one-size-per-Session model works.
- A crashed daemon gives its terminals back.

**What keeps it from "perfect":**
- **A normal daemon restart ends every live terminal**, keeper or not.
- **An open browser terminal never reconnects.** After a drop it freezes on "connecting…" and
  silently throws away what you type.
- **`sentinal attach` drops out on a blip** with a raw WebSocket error.
- On a phone, you **can't paste**.

These four are about trust, which is the product's promise ("persistent sessions"). That is why
the score is a 5 even though rendering would score 8.

| # | Dimension | Score | Weight |
|---|---|---|---|
| 1 | Persistence and reconnection | **3** | ×3 |
| 2 | Rendering fidelity | **8** | ×2 |
| 3 | Keyboard input, laptop | **7** | ×2 |
| 4 | Input on a phone | **5** | ×2 |
| 5 | Speed | **8** | ×1 |
| 6 | Scrollback, search, links, copy | **4** | ×1 |
| 7 | One size across devices | **7** | ×1 |
| 8 | Honest status around the terminal | **5** | ×1 |
| 9 | Accessibility | **3** | ×1 |
| 10 | CLI terminal (`watch` / `attach`) | **6** | ×1 |

Weighted mean: 5.6. Rounded down to **5**, because dimension 1 alone can lose a user's work.

## How it was tested

- **Setup:** this checkout's `sentinald` and `sentinal`, built into the main checkout's `target/`.
  The daemon ran isolated on `127.0.0.1:7620` with keepers on (the default), with Vite on
  `:5373`. The installed daemon was never touched.
- **Browser:** the built-in browser at 1400 × 900 (WebGL renderer, DPR 2) and 390 × 844.
- **CLI:** driven through a pseudo-terminal at 100 × 20 and 50 × 12.
- **Test Sessions:**
  - a colour/Unicode test card (`card.sh`);
  - `vim`, `less` and a plain shell;
  - a 1 s ticker;
  - `seq 1 200000`;
  - restarts by SIGTERM (graceful) and SIGKILL (crash).
- **Screenshots:** T1–T6 are in the session-group notes folder, `usability-audit-screens/`.
- **Not covered:**
  - a real iPhone (iOS Safari closes WebSockets in the background, which makes #1 worse there);
  - a release build under launchd;
  - two viewers of different sizes at the same time;
  - copy with the mouse.

---

## 1. Persistence and reconnection — 3 / 10

| Finding | Evidence |
|---|---|
| **A graceful restart ends every live FULL terminal, including keeper-held ones.** Four Sessions, each with a running keeper, were all INTERRUPTED after a SIGTERM restart. The log says `interrupted live Sessions for shutdown stopped=4`. The cause is `SessionManager::shutdown()`, which kills every live FULL Session and never checks `session.kept` (`crates/daemon/src/session_manager/operations.rs:132-157`; its doc comment still says "until Reliability R1"). launchd/systemd restarts, `backup create` and dashboard updates all send SIGTERM. This contradicts the 2.13.0 notes ("the first update that keeps live terminals") and `live_full_sessions()`, which tells the dashboard kept terminals survive an update (`entry.rs:722-735`). | Repro on the isolated daemon. **Confirm on a release build before telling users.** |
| **Keepers leak after that restart.** All four `sentinald keeper` processes were still running minutes later with no shell under them, and the next daemon never cleaned them up. | `pgrep -P <keeper>` returned no children. |
| **The crash path works.** After SIGKILL and a start, the log shows `keeper at startup session=9 outcome=Kept { replayed: 642, checkpoint: true }` and the ticker carried on. | Isolated daemon log. |
| **The web terminal never reconnects.** `useRealTerminalSession` opens one WebSocket per mount. `onclose`/`onerror` only set `attached = false`, and nothing retries (`web/src/terminal/useRealTerminalSession.ts:120-122`). After the daemon came back, the open page stayed frozen at "tick 18" with "connecting…" for 40+ s while the Session kept running (T4). The only way back is to leave the page and return. | T4; code. |
| **Keystrokes are dropped silently while disconnected.** `sendBytes` skips when the socket isn't OPEN (`useRealTerminalSession.ts:67-73`). Nothing is buffered and nothing tells the user. | Code. |
| **On a phone this happens every time.** iOS suspends background tabs and closes their sockets. The phone terminal has no "attached" indicator at all (`PhoneTerminal.tsx`), so the user can't see that it is dead. | Code; needs confirming on a device. |
| **`sentinal attach` exits on a blip.** It prints `sentinal: daemon WebSocket failed: WebSocket protocol error: Connection reset without closing handshake` and exits. There is no retry and no "the Session is still running; `sentinal attach 9`". | pty capture. |

## 2. Rendering fidelity — 8 / 10

| Finding | Evidence |
|---|---|
| **Correct:** 16 and 256 colours, 24-bit colour, bold, dim, italic, underline, curly underline, strike, reverse, overline (T1). WebGL renderer with a DOM fallback (`TerminalPane.tsx:160-170`). Unicode 11 widths. CJK fills two cells and the bars line up. Box drawing, blocks, braille and shades join correctly on the phone (T6). Self-hosted JetBrains Mono loads (`document.fonts.check` is true). | T1, T6 |
| Emoji with joiners (👨‍👩‍👧) and flags (🇯🇵) split into parts. This is an xterm.js limit that native terminals handle. | T1 |
| Powerline/Nerd Font glyphs (``) draw as blanks: there is no symbol font fallback. Prompts like starship or p10k look broken. | T1 |
| The line height is fixed at 19/13 ≈ 1.46 (`TerminalPane.tsx:154`), looser than native defaults (≈1.2). Fewer rows fit, and full-screen TUIs feel airy. | Code |
| Only background, foreground and cursor are themed (`TerminalPane.tsx:155`). The 16 ANSI colours are xterm defaults, there is no selection colour, and there is no light terminal theme. | Code |

## 3. Keyboard input on a laptop — 7 / 10

| Finding | Evidence |
|---|---|
| **Correct:** typed Unicode (`héllo 日本 👍`) arrives intact. Bracketed paste reaches the program as `ESC[200~…ESC[201~` (T2). Ctrl+C and Ctrl+D pass through. Ctrl+K stays in the terminal instead of opening the app prompt. | T2 |
| **Option is not Meta on a Mac.** `macOptionIsMeta` is not set anywhere in `web/src`, so Alt-B/Alt-F (word moves), Alt-. (last argument) and Emacs/tmux Meta bindings type special characters instead. Native Mac terminals let you choose. | Code (grep) |
| The desktop key bar's Ctrl-C always opens a confirm dialog, while a typed Ctrl-C goes straight through. This is deliberate and documented, but two Ctrl-Cs that behave differently may surprise people. | `TerminalPane.tsx:420-428` |

## 4. Input on a phone — 5 / 10

| Finding | Evidence |
|---|---|
| **Good:** a full built-in keyboard with named Ctrl combos, an Alt latch, arrows, snippets, key repeat and space-swipe for the cursor. The terminal keeps about 40 % of the screen, as the spec asks (T5). | T5 |
| **No paste**, no dictation, no accents, CJK or emoji. `inputmode="none"` (`TerminalPane.tsx:178`) and no clipboard code. | Code |
| **Completion chips type into whatever is running.** With `vim` open, the chips offered `seq 1 200000; date +%T` and `echo héllo …` from another Session's history (T5). One tap sends them as vim keystrokes. Chips should appear only at a shell prompt. | T5 |
| Touch scrolling, the font fit for rows and "Back to the latest" (new in 2.13.0) were not checked on a device. | — |

## 5. Speed — 8 / 10

| Finding | Evidence |
|---|---|
| `seq 1 200000` (≈1.3 MB) rendered in 2–3 s and the page stayed responsive (T3). | T3 |
| Terminal open: median 14 ms, p95 24 ms on localhost (Settings → Diagnostics). | Diagnostics |
| "Typing delay" recorded **no samples** after a few dozen keystrokes, so the one number that best measures terminal feel is empty. | Diagnostics |
| Each terminal pane opens its own WebSocket, so split view opens N connections (`useRealTerminalSession.ts:16-18`). | Code |

## 6. Scrollback, search, links, copy — 4 / 10

| Finding | Evidence |
|---|---|
| The web terminal keeps 4,000 lines (20,000 with earlier parts); attach sends 2,000 lines of history (`screen/mod.rs:31`), although the daemon keeps 10,000. There is no "load more". | Code |
| **No find in the scrollback**: the search addon isn't installed (`web/package.json` has only fit, unicode11 and webgl). | Code |
| **Plain URLs aren't clickable** (no web-links addon). OSC 8 links are underlined, but there is no `linkHandler`. | T1; code |
| The CLI has no scrollback while it draws from its own copy of the screen (known, in the 2.13.0 notes). | Release notes |

## 7. One size across devices — 7 / 10

| Finding | Evidence |
|---|---|
| The phone took the Session's size and vim reflowed to fit. The laptop took it back on focus and redrew cleanly. The CLI at 50 × 12 took the size as the only viewer. "Sized for another device · Use this size" exists (`TerminalPane.tsx:487-496`). The CLI's local screen uses synchronised output (`?2026`), mirrors input modes and shifts mouse reports (`local_screen.rs`). | T5; pty capture |
| Not tested: two viewers of different sizes typing in turn (acceptance step 6, still open). | — |

## 8. Honest status around the terminal — 5 / 10

| Finding | Evidence |
|---|---|
| The terminal header says `dev-… · ~` while the shell is in another folder. | Session page |
| Ctrl-C on `sleep 30` (exit 130, a deliberate interrupt) turned the Session's health to **failed · Stability critical · Errors 1**. | Session page |
| `vim` and `less` show as IDLE. | `sentinal ls` |
| "connecting…" shows forever after a drop (see #1). | T4 |

## 9. Accessibility — 3 / 10

| Finding | Evidence |
|---|---|
| xterm's `screenReaderMode` is never set. The terminal is exposed as `presentation`, so the output can't be read by VoiceOver. | Accessibility tree; code |
| There is no font-size control: the size is fixed at 13 px, and only automatic fitting shrinks it to 9 px. There is no high-contrast terminal theme. | `sessionSize.ts` |

## 10. CLI terminal — 6 / 10

| Finding | Evidence |
|---|---|
| When the window matches the Session's size, bytes pass straight through, so the terminal is native. Otherwise it is drawn from a local copy that never puts text in the wrong place (2.13.0). | `local_screen.rs` |
| `attach` drops out on a blip (see #1) and detaches without the "keeps running, reattach with …" line that `watch` prints (`app.rs:497-499` vs `679-683`). | Code; pty capture |

---

## Status after this audit

- **Fix 1 is done in the working tree (uncommitted).**
  - `SessionManager::shutdown()` now skips Sessions a keeper holds.
  - New test: `a_terminal_survives_a_graceful_daemon_stop` in
    `crates/daemon/tests/keeper_restart.rs`. It fails without the fix and passes with it.
  - Live check: a terminal kept running through a SIGTERM restart. The daemon exited in under
    1 s, and the next start logged `Kept { replayed: 610 }`.
  - The messages that said a restart interrupts terminals were updated in `PILOT.md`,
    `SETUP.md`, the `backup create`, `update` and `release` messages, and both install scripts.
- **Not yet checked:** a release build restarted by launchd or systemd.
- **Fix 2 (leftover keepers) is still open.** It is probably much rarer now, because the leftover
  keepers came from this shutdown path.

## Ranked fixes to reach "perfect"

| # | Fix | Why first | Size |
|---|---|---|---|
| 1 | **Keep keeper-held terminals on a graceful shutdown.** In `shutdown()`, skip handles whose Session is `kept`: close the daemon's end and leave the keeper running. Add the `daemon_restart_session_integration` test the R1 design names (SIGTERM, then start, then the same shell answers). Verify with a release build under launchd **before** the 2.13.0 claim reaches users, and reword the notes if needed. | It breaks the product's core promise on every update, restart and backup. | S–M |
| 2 | **Reap empty keepers.** A keeper whose child has exited, or that the daemon has given up on, exits on its own. At start the daemon sends `Shutdown` to unknown keepers in its directory. | Stray processes build up with every restart. | S |
| 3 | **Reconnect the web terminal.** Retry with backoff (0.5 s → 5 s) on close, on `visibilitychange` to visible and on `online`. Re-ATTACH with history so the screen is redrawn. Show "Reconnecting…" over the terminal, and either queue the keystrokes or block input visibly. Add an attached indicator to the phone terminal. | Without it the phone terminal dies on every app switch. | M |
| 4 | **Reconnect `sentinal attach` / `watch`.** On a dropped socket, retry for about 30 s, saying "Reconnecting to Session 9…". If that fails, exit with "Session 9 is still running; `sentinal attach 9`". | The same promise, in the CLI. | M |
| 5 | **Phone paste and system keyboard.** Add a paste key (`navigator.clipboard.readText()`, sent as a bracketed paste) and an "ABC" key that hands one line to the system keyboard for dictation, accents and CJK. | Pasting is the most common phone task the keyboard can't do. | M |
| 6 | **Option as Meta on Mac**, as a setting that defaults on for terminals (`macOptionIsMeta`). | Shell and tmux muscle memory. | S |
| 7 | **Scrollback tools.** Add the search addon (⌘F inside the terminal), the web-links addon plus a `linkHandler` for OSC 8, and a "load earlier output" that fetches beyond the 2,000 attach lines. | Native terminals have all three. | M |
| 8 | **Accessibility and comfort.** A screen-reader toggle (`screenReaderMode`), a font-size control (⌘+ / ⌘−, saved per device), a configurable line height, and an ANSI palette that matches the app. | Needed to call it perfect. | S–M |
| 9 | **Honest status.** Treat exit 130 from Ctrl-C as interrupted, not failed. Show the shell's real cwd (OSC 7 or the hook) in the header. Show full-screen programs as RUNNING. Fix the "Typing delay" metric so it records. | Status around the terminal should match what happened in it. | S |
| 10 | **Chips only at a prompt.** Hide completion chips while the alternate screen is active or no shell prompt is detected. | Stops accidental keystrokes into vim, less or top. | S |

Fixes 1, 2, 3 and 4 together would lift persistence from 3 to about 8 and the terminal score to
about 7. Fixes 5–8 are what it takes to get from there to 9+.
