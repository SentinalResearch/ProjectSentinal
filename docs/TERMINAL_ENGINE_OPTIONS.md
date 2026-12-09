# Text drawn over text: why, and the engine options (2026-12-09)

Status: **option B built** (owner's choice, 2026-12-09). The web phone part
is fixed too. See "What is fixed".

## The cause, in one paragraph

Since T3 the daemon owns one size per Session and every viewer gets the
program's bytes for *that* size. Those bytes are only exact on a screen of
exactly that size. Each viewer that is not exactly that size patches the
difference its own way, and where the patch is missing, rows land in the
wrong place: text over text, or rows out of reach.

## What was reproduced

Rig: an isolated daemon on 127.0.0.1 with a real shell, Playwright at
390×844 with touch, and a program that redraws a 3-line footer in place
(cursor up, erase, rewrite), the way Claude Code's interface does.

1. **Phone, another device set the size (fixed).** A laptop typed, so the
   Session was 82×31. The phone shrank the font to fit the *width* only.
   31 rows at 9 px do not fit above the built-in keyboard (about 16 rows fit),
   so the bottom rows, which hold the prompt and the newest output, were cut
   off (`overflow-y: hidden`). Touch scrolling moved only xterm's scrollback,
   so they could never be reached. Sideways panning was blocked by
   `touch-action: none`. Worse in landscape.
2. **Phone as the only viewer:** clean. Attach, keyboard hide/show and rotation
   redraw correctly (the daemon sends a reset and a whole screen at each new
   size). The leftovers of a footer drawn *before* a width change stay in the
   history, as in any terminal after a resize.
3. **WebGL:** renders correctly. (Headless Chromium with an emulated pixel
   ratio reports the canvas at 1×, which magnifies it 2×. That is an emulator
   artifact; with the Safari path the canvas is right.)
4. **CLI (`sentinal watch` / `attach` in a smaller window):** reproduced with
   a real daemon and a 60×15 pseudo-terminal on a 100×30 Session running a
   full-screen program. Rows 15–30 all landed on the window's last row, one
   over the other, and the newest rows could not be reached
   (`crates/cli/tests/local_screen_integration.rs`, which fails without B).

## Why the CLI can still smear (from `crates/cli/src/client.rs`, `session_size.rs`)

The CLI writes the daemon's bytes straight into Zed's terminal. It has no
screen of its own, so it cannot crop.

- **Zed's panel is shorter than the Session** (another device set the size,
  or Zed's panel was made smaller while someone else was active): cursor
  addresses below Zed's last row are clamped to it, so later "cursor up N,
  rewrite" redraws start from the wrong row and overwrite other text.
- **Zed's panel is narrower:** wrap is turned off so lines are cut, but
  absolute column moves past the edge are clamped to the last column, so
  characters pile up at the right edge.
- **Every resize while Zed is the owner** (dragging the panel, a split, font
  zoom): Zed reflows at once, but the PTY gets the new size only after the
  150 ms settle. Output in between is drawn at the old size on the new
  window, until the reset and fresh screen repaint it.

## Options

**A. Keep pass-through, take the size more eagerly.** The CLI claims the
size whenever its window changes or it attaches in a terminal. Cheap (a few
lines). Changes owner decision 1 for the CLI. Does not fix a Zed window that
is watching while another device is active.

**B. A local screen in the CLI (recommended).** The CLI feeds the daemon's
bytes into its own copy of the screen at the Session's size, using the same
engine the daemon already uses (libghostty, `crates/daemon/src/screen/engine.rs`,
moved into a small shared crate). It then paints Zed's window from that
screen: crop and pan when the Session is larger, pad when smaller, and keep
the status line on a reserved row. When this window *is* the Session's size
and the owner, it keeps today's pass-through, so Zed's native scrollback and
selection still work in the common case. This is how tmux stays correct at any
size. Cost: about 400–600 lines plus the crate move, and a scroll key for
history while cropped (Zed's own scrollback only sees what was painted).

**C. The daemon renders per viewer.** The daemon sends each sized viewer a
stream already cropped to its box. One implementation for every client, but
it means more daemon CPU per viewer, a protocol change, and the web would lose
its local scrollback.

**D. Swap xterm.js in the web for libghostty (WASM).** Not needed: xterm.js
already is the web's local screen at the Session size. Its defect was the
viewport, fixed below.

Recommendation: **B**, with A's eager claim on a SIGWINCH from the owner's own
window (so dragging Zed's panel never smears). Nothing in B touches the
protocol.

## What is fixed (CLI, option B)

- `crates/terminal-engine`: the daemon's engine, moved into a crate of its
  own so the CLI uses the same one. Still the only place that names
  libghostty-vt.
- `crates/cli/src/local_screen.rs`: every frame goes into a local screen at
  the Session's size. When this window is that size, the bytes go straight
  through as before (the terminal's own scrollback and selection work).
  Otherwise the window is painted from the local screen on the terminal's
  alternate screen, only the rows that changed, at most 60 times a second:
  - larger Session: cropped, the newest rows at the bottom, following the
    cursor (also sideways);
  - smaller Session: drawn top-left;
  - another device set the size: the status line on the last row;
  - this window resized while it sets the size: the old screen is cropped
    until the daemon's new size and screen arrive, so nothing smears in the
    150 ms between;
  - keys, mouse, paste and focus modes and the title are mirrored, and mouse
    clicks are moved to the cell shown under the pointer.
- Not done yet: scrolling back through history while painted (the terminal's
  own scrollback only has what was passed through). The web has it.
- Tests: `local_screen/tests.rs` (each case checked by drawing the CLI's
  output into a second engine the size of the window) and the ignored
  `local_screen_integration` with a real daemon and pseudo-terminals.

## What is fixed (web)

- The font fits the Session's rows as well as its columns (`fitFont`).
- When it still does not fit at 9 px, the box keeps the newest rows in view
  (`boxScroll.ts`, TerminalPane), unless the viewer moved up.
- Touch: a vertical drag moves through the screen's hidden rows, then the
  scrollback; a sideways drag pans; one axis per drag. A full-screen program
  that asked for the mouse gets wheel events instead of arrows, which would
  have reached tmux's shell.
- "Back to the latest" also brings back hidden rows.
- Tests: `sessionSize.test.ts`, `touchScroll.test.ts`, and the phone e2e test
  "a terminal sized by another device keeps its newest rows in view and
  scrolls back by touch".
