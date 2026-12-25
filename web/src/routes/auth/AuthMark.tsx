import styles from "./AuthMark.module.css";
import type { AuthMode } from "./copy";

export interface AuthMarkProps {
  mode: AuthMode;
  /** Request in flight — a segment scans along the slash. */
  busy?: boolean;
  /** Password accepted — the dot grows to fill the page just before leaving it. */
  ok?: boolean;
  /** Retriggers the shake on each wrong password. */
  shaking?: boolean;
}

/** The dot's colour: red for a wrong password or a lock, grey without an answer, else blue. */
export function dotFor(mode: AuthMode): string {
  if (mode === "wrong" || mode === "locked") return "var(--s-failed)";
  if (mode === "unreachable") return "var(--s-disconnected-fg)";
  return "var(--accent)";
}

/**
 * The animated Sentinal mark on the sign-in pages, as wide as its container.
 * Ready: the dot sends out a ripple. Checking: a segment scans along the slash.
 * Wrong: a shake and a red dot. Success: the dot fills the page. Separate from
 * the static `SentinalMark`, which has no states.
 */
export function AuthMark({ mode, busy = false, ok = false, shaking = false }: AuthMarkProps) {
  const dot = busy || ok ? "var(--accent)" : dotFor(mode);
  const pulsing = !busy && !ok && mode !== "locked";

  return (
    <div className={`tg-motion ${shaking ? styles.shaking : ""}`} aria-hidden="true">
      <svg viewBox="0 0 24 24" className={styles.svg}>
        <path
          className={`${styles.slash} tg-motion ${busy ? styles.scan : styles.draw}`}
          d="M5 22L13.5 2"
          pathLength={1}
        />
        <circle
          className={`${styles.ring} tg-motion ${pulsing ? styles.pulsing : ""}`}
          cx="18"
          cy="18.5"
          r="3.4"
          stroke={dot}
        />
        <circle className={`${styles.dot} tg-motion ${ok ? styles.success : ""}`} cx="18" cy="18.5" r="3.4" fill={dot} />
      </svg>
    </div>
  );
}
