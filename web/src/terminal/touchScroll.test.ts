import { describe, expect, it, vi } from "vitest";

import { attachTouchScroll, linesFor, type ScrollableTerminal } from "./touchScroll";

function touch(host: HTMLElement, type: string, y: number, at: number, x = 100) {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(event, "touches", { value: type === "touchend" ? [] : [{ clientX: x, clientY: y }] });
  Object.defineProperty(event, "timeStamp", { value: at });
  host.dispatchEvent(event);
  return event;
}

interface Setup {
  type?: "normal" | "alternate";
  /** The screen is this many px taller / wider than the box (another device's size). */
  overflowY?: number;
  overflowX?: number;
  /** Lines of scrollback above the screen, and how far up the view is. */
  scrollback?: number;
  mouse?: "none" | "vt200";
}

function setup({ type = "normal", overflowY = 0, overflowX = 0, scrollback = 100, mouse = "none" }: Setup = {}) {
  const host = document.createElement("div");
  Object.defineProperty(host, "clientHeight", { value: 200 });
  Object.defineProperty(host, "clientWidth", { value: 300 });
  Object.defineProperty(host, "scrollHeight", { value: 200 + overflowY });
  Object.defineProperty(host, "scrollWidth", { value: 300 + overflowX });
  // Pinned to the newest rows, as TerminalPane keeps it.
  host.scrollTop = overflowY;
  const buffer = { type, baseY: scrollback, viewportY: scrollback };
  const terminal: ScrollableTerminal = {
    rows: 10,
    scrollLines: vi.fn((amount: number) => {
      buffer.viewportY = Math.max(0, Math.min(buffer.baseY, buffer.viewportY + amount));
    }),
    buffer: { active: buffer },
    modes: { mouseTrackingMode: mouse },
  };
  const sendKeys = vi.fn();
  // 20 px a row.
  const detach = attachTouchScroll(host, terminal, { sendKeys, rowHeight: () => 20 });
  return { host, terminal, buffer, sendKeys, detach };
}

describe("terminal touch scrolling", () => {
  it("counts whole lines and carries the rest", () => {
    expect(linesFor(45, 20)).toBe(2);
    expect(linesFor(-45, 20)).toBe(-2);
    expect(linesFor(10, 0)).toBe(0);
  });

  it("a drag down shows older lines and is not passed to the page", () => {
    const { host, terminal } = setup();
    touch(host, "touchstart", 100, 0);
    touch(host, "touchmove", 104, 400); // inside the slop: still a tap
    expect(terminal.scrollLines).not.toHaveBeenCalled();
    const move = touch(host, "touchmove", 164, 800);
    expect(move.defaultPrevented).toBe(true);
    // 60 px at 20 px a line = 3 lines up.
    expect(terminal.scrollLines).toHaveBeenCalledWith(-3);
    touch(host, "touchend", 164, 900);
  });

  it("a tap is left alone", () => {
    const { host, terminal } = setup();
    touch(host, "touchstart", 100, 0);
    const end = touch(host, "touchend", 100, 50);
    expect(end.defaultPrevented).toBe(false);
    expect(terminal.scrollLines).not.toHaveBeenCalled();
  });

  it("a full-screen program gets arrow keys instead", () => {
    const { host, terminal, sendKeys } = setup({ type: "alternate" });
    touch(host, "touchstart", 100, 0);
    touch(host, "touchmove", 60, 800); // 40 px up = 2 lines down
    expect(sendKeys).toHaveBeenCalledWith("\x1b[B\x1b[B");
    expect(terminal.scrollLines).not.toHaveBeenCalled();
  });

  it("a full-screen program that asked for the mouse gets wheel events, not arrows", () => {
    // tmux or vim with the mouse on: arrows would recall shell history instead.
    const { host, sendKeys } = setup({ type: "alternate", mouse: "vt200" });
    touch(host, "touchstart", 100, 0);
    touch(host, "touchmove", 140, 800); // 40 px down = 2 lines older
    expect(sendKeys).toHaveBeenCalledWith("\x1b[<64;1;1M\x1b[<64;1;1M");
  });

  it("a screen taller than the box shows its hidden top rows before the scrollback", () => {
    // Another device's Session: 60 px of its screen do not fit above the newest rows.
    const { host, terminal } = setup({ overflowY: 60 });
    touch(host, "touchstart", 100, 0);
    touch(host, "touchmove", 140, 800); // 40 px older: inside the screen
    expect(host.scrollTop).toBe(20);
    expect(terminal.scrollLines).not.toHaveBeenCalled();
    touch(host, "touchmove", 220, 1600); // 80 px more: 20 to the top, then 3 lines
    expect(host.scrollTop).toBe(0);
    expect(terminal.scrollLines).toHaveBeenCalledWith(-3);
  });

  it("dragging back up returns through the scrollback to the newest rows", () => {
    const { host, terminal, buffer } = setup({ overflowY: 60 });
    host.scrollTop = 0;
    buffer.viewportY = buffer.baseY - 2; // two lines up in the scrollback
    touch(host, "touchstart", 300, 0);
    touch(host, "touchmove", 260, 800); // 40 px newer: the 2 lines of scrollback
    expect(terminal.scrollLines).toHaveBeenCalledWith(2);
    expect(host.scrollTop).toBe(0);
    touch(host, "touchmove", 100, 1600); // 160 px more: the rest of the screen
    expect(host.scrollTop).toBe(60);
  });

  it("a sideways drag pans a screen wider than the box", () => {
    const { host, terminal } = setup({ overflowX: 200 });
    touch(host, "touchstart", 100, 0, 250);
    const move = touch(host, "touchmove", 102, 800, 150);
    expect(move.defaultPrevented).toBe(true);
    expect(host.scrollLeft).toBe(100);
    expect(terminal.scrollLines).not.toHaveBeenCalled();
  });

  it("a fling keeps scrolling after the finger lifts, until a tap anywhere stops it", () => {
    const frames: FrameRequestCallback[] = [];
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => frames.push(callback));
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => frames.splice(0));
    vi.spyOn(performance, "now").mockReturnValue(0);
    const { host, terminal } = setup();
    touch(host, "touchstart", 100, 0);
    touch(host, "touchmove", 140, 10);
    touch(host, "touchmove", 180, 20); // 4 px/ms
    touch(host, "touchend", 180, 30);
    const calls = () => vi.mocked(terminal.scrollLines).mock.calls.length;
    const before = calls();
    frames.shift()?.(16);
    expect(calls()).toBeGreaterThan(before);
    window.dispatchEvent(new Event("pointerdown"));
    expect(frames).toHaveLength(0);
    vi.restoreAllMocks();
  });

  it("detaching stops listening", () => {
    const { host, terminal, detach } = setup();
    detach();
    touch(host, "touchstart", 100, 0);
    touch(host, "touchmove", 200, 800);
    expect(terminal.scrollLines).not.toHaveBeenCalled();
  });
});
