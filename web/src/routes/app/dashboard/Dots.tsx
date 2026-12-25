import { cells } from "./overview";
import styles from "./Dots.module.css";

/** Zero-length strokes with round caps: one path draws any number of dots. */
function path(from: number, to: number, at: (index: number) => [number, number]): string {
  let d = "";
  for (let index = from; index < to; index += 1) d += `M${at(index).join(" ")}h0`;
  return d;
}

const ROW = 27;

/** Progress as a row of dots. Blue is where it is now; a guess gets small dots, never full ones. */
export function DotRow({ percent, label, kind }: { percent: number; label: string; kind: "measured" | "guess" | "reported" }) {
  const done = cells(percent, ROW);
  const at = (index: number): [number, number] => [5 + index * 14.4, 5];
  return (
    <svg className={styles.row} viewBox="0 0 385 10" role="img" aria-label={label} data-kind={kind}>
      <path className={styles.empty} d={path(done, ROW, at)} />
      <path className={styles.done} d={path(0, Math.max(0, done - 1), at)} />
      <path className={styles.now} d={path(Math.max(0, done - 1), done, at)} />
    </svg>
  );
}

const COLUMNS = 23;
const ROWS = 5;

/** How full a Machine's memory is, as a field of dots filled column by column; pale when there is no number. */
export function DotField({ percent, label }: { percent: number | null; label: string }) {
  const total = COLUMNS * ROWS;
  const used = percent === null ? 0 : cells(percent, total);
  const at = (index: number): [number, number] => [5 + Math.floor(index / ROWS) * 12, 5 + (index % ROWS) * 14];
  return (
    <svg className={styles.field} viewBox="0 0 274 66" role="img" aria-label={label}>
      <path className={styles.empty} d={path(used, total, at)} />
      <path className={styles.done} d={path(0, used, at)} />
    </svg>
  );
}
