/**
 * One-finger scrolling for the terminal on touch screens. xterm's own viewport
 * scrolls poorly on iOS (and the drag often scrolls the page instead), so a
 * drag here moves the view and keeps a short fling. A tap still reaches
 * xterm; only a drag past the slop is taken, and it is locked to one axis.
 *
 * What a vertical drag moves, from the oldest output to the newest:
 * the scrollback, then the screen. When the screen is taller than the box
 * (another device set the Session's size and even the smallest font does not
 * fit it), the box itself scrolls through the screen's rows; TerminalPane
 * keeps it pinned to the newest ones. A sideways drag pans a screen wider
 * than the box.
 *
 * Full-screen programs (the alternate screen has no scrollback) get arrow
 * keys instead, the way desktop terminals scroll them, or wheel events when
 * the program asked for the mouse (tmux, vim): arrows would reach its shell.
 */

/** The part of xterm's Terminal this needs. */
export interface ScrollableTerminal {
  rows: number;
  scrollLines(amount: number): void;
  buffer: { active: { type: "normal" | "alternate"; baseY: number; viewportY: number } };
  modes: { mouseTrackingMode: string };
}

export interface TouchScrollOptions {
  /** Keys for a full-screen program; omitted when the terminal is read-only. */
  sendKeys?: (bytes: string) => void;
  /** The box's scrollTop that shows the newest rows; from its scrollHeight when absent. */
  newestTop?: () => number;
  /** Height of one row in CSS pixels; the box height over the rows when absent. */
  rowHeight?: () => number;
}

const SLOP_PX = 8;
const FRICTION = 0.95;
const MIN_FLING_PX_PER_MS = 0.3;
/** A fling never starts faster than this: coalesced touch events can claim any speed. */
const MAX_FLING_PX_PER_MS = 6;
/** SGR wheel events at the top-left cell: 64 = wheel up (older), 65 = down. */
const WHEEL_UP = "\x1b[<64;1;1M";
const WHEEL_DOWN = "\x1b[<65;1;1M";

/** Whole lines to scroll for `pixels` of drag; the remainder carries over. */
export function linesFor(pixels: number, lineHeight: number): number {
  if (lineHeight <= 0) return 0;
  return Math.trunc(pixels / lineHeight);
}

export function attachTouchScroll(
  host: HTMLElement,
  terminal: ScrollableTerminal,
  options: TouchScrollOptions = {},
): () => void {
  let lastX = 0;
  let lastY = 0;
  let lastTime = 0;
  let travelled = 0;
  let pending = 0;
  let velocity = 0;
  let axis: "x" | "y" | null = null;
  let frame = 0;

  const lineHeight = () => options.rowHeight?.() || host.clientHeight / Math.max(1, terminal.rows);
  const maxTop = () => options.newestTop?.() ?? Math.max(0, host.scrollHeight - host.clientHeight);

  /** Scroll the scrollback (or the program) by whole lines; positive = older. */
  function scrollLines(pixels: number) {
    pending += pixels;
    const lines = linesFor(pending, lineHeight());
    if (lines === 0) return;
    pending -= lines * lineHeight();
    if (terminal.buffer.active.type === "alternate") {
      const mouse = terminal.modes.mouseTrackingMode !== "none";
      const key = lines > 0 ? (mouse ? WHEEL_UP : "\x1b[A") : mouse ? WHEEL_DOWN : "\x1b[B";
      options.sendKeys?.(key.repeat(Math.abs(lines)));
    } else {
      terminal.scrollLines(-lines);
    }
  }

  /** Positive `pixels` = finger moved down = show older output. */
  function scrollBy(pixels: number) {
    const atNewestLine = () => {
      const buffer = terminal.buffer.active;
      return buffer.type === "alternate" || buffer.viewportY >= buffer.baseY;
    };
    if (pixels > 0) {
      // Older: the screen's hidden top rows first, then the scrollback.
      const inScreen = Math.min(pixels, host.scrollTop);
      host.scrollTop -= inScreen;
      if (pixels > inScreen) scrollLines(pixels - inScreen);
    } else if (pixels < 0) {
      // Newer: the scrollback back to the screen first, then the screen's rows.
      if (!atNewestLine()) {
        scrollLines(pixels);
        return;
      }
      const inScreen = Math.min(-pixels, maxTop() - host.scrollTop);
      host.scrollTop += inScreen;
      if (-pixels > inScreen && terminal.buffer.active.type === "alternate") scrollLines(pixels + inScreen);
    }
  }

  function stopFling() {
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
  }

  function onStart(event: TouchEvent) {
    stopFling();
    if (event.touches.length !== 1) return;
    lastX = event.touches[0].clientX;
    lastY = event.touches[0].clientY;
    lastTime = event.timeStamp;
    travelled = 0;
    pending = 0;
    velocity = 0;
    axis = null;
  }

  function onMove(event: TouchEvent) {
    if (event.touches.length !== 1) return;
    const { clientX: x, clientY: y } = event.touches[0];
    const dx = x - lastX;
    const dy = y - lastY;
    if (axis === null) {
      travelled += Math.hypot(dx, dy);
      if (travelled < SLOP_PX) return;
      axis = Math.abs(dx) > Math.abs(dy) ? "x" : "y";
    }
    event.preventDefault();
    event.stopPropagation();
    const elapsed = Math.max(1, event.timeStamp - lastTime);
    lastX = x;
    lastY = y;
    lastTime = event.timeStamp;
    if (axis === "x") {
      velocity = 0;
      host.scrollLeft -= dx;
      return;
    }
    velocity = dy / elapsed;
    scrollBy(dy);
  }

  function onEnd(event: TouchEvent) {
    if (axis === null) return;
    event.preventDefault();
    axis = null;
    if (Math.abs(velocity) < MIN_FLING_PX_PER_MS) return;
    velocity = Math.max(-MAX_FLING_PX_PER_MS, Math.min(MAX_FLING_PX_PER_MS, velocity));
    let previous = performance.now();
    const step = (now: number) => {
      const elapsed = now - previous;
      previous = now;
      scrollBy(velocity * elapsed);
      velocity *= FRICTION ** (elapsed / 16);
      frame = Math.abs(velocity) < 0.05 ? 0 : requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
  }

  // A tap anywhere (Back to the latest, a key) ends a fling.
  const view = host.ownerDocument.defaultView ?? window;
  view.addEventListener("pointerdown", stopFling, { capture: true, passive: true });
  host.addEventListener("touchstart", onStart, { capture: true, passive: true });
  host.addEventListener("touchmove", onMove, { capture: true, passive: false });
  host.addEventListener("touchend", onEnd, { capture: true, passive: false });
  host.addEventListener("touchcancel", onEnd, { capture: true, passive: false });
  return () => {
    stopFling();
    view.removeEventListener("pointerdown", stopFling, { capture: true });
    host.removeEventListener("touchstart", onStart, { capture: true });
    host.removeEventListener("touchmove", onMove, { capture: true });
    host.removeEventListener("touchend", onEnd, { capture: true });
    host.removeEventListener("touchcancel", onEnd, { capture: true });
  };
}
