const PER_ROW = 60;
const MAX_ROWS = 15;

/** Time left as m:ss. */
export function formatClock(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(total / PER_ROW)}:${String(total % PER_ROW).padStart(2, "0")}`;
}

/**
 * A lock drawn as dots, one per second and one row per minute, as SVG paths on
 * a 10-unit grid: seconds left, the one passing now, and those gone.
 */
export function countdownDots(remainingMs: number, usualMs: number) {
  const seconds = Math.max(0, Math.ceil(remainingMs / 1000));
  const rows = Math.min(MAX_ROWS, Math.ceil(Math.max(seconds, usualMs / 1000) / PER_ROW));
  let left = "";
  let now = "";
  let gone = "";
  for (let i = 0; i < rows * PER_ROW; i += 1) {
    const dot = `M${5 + (i % PER_ROW) * 10} ${5 + Math.floor(i / PER_ROW) * 10}h0`;
    if (i < seconds - 1) left += dot;
    else if (i === seconds - 1) now = dot;
    else gone += dot;
  }
  return { left, now, gone, rows };
}
