/**
 * The terminal's box scrolls only when the Session's screen is larger than
 * the box even at the smallest font (T3). Its scrollHeight is no measure of
 * that (xterm's own scrollbar reaches past the screen), so these measure the
 * screen itself.
 */

/** The box's scrollTop that shows the screen's newest (bottom) rows. */
export function newestTop(host: HTMLElement): number {
  const screen = host.querySelector(".xterm-screen");
  if (!screen) return 0;
  const xterm = screen.closest(".xterm");
  const padding = xterm ? parseFloat(getComputedStyle(xterm).paddingBottom) || 0 : 0;
  const bottom = screen.getBoundingClientRect().bottom - host.getBoundingClientRect().top + host.scrollTop + padding;
  return Math.max(0, Math.ceil(bottom - host.clientHeight));
}

/** Rows of the screen are hidden below the view. */
export function hiddenBelow(host: HTMLElement): boolean {
  return host.scrollTop < newestTop(host) - 2;
}
