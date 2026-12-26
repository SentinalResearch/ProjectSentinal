import { useLiveData } from "../../data/LiveDataContext";
import styles from "./ConnectionLost.module.css";

/** "14:58", in the browser's time zone. */
export function clockTime(at: number): string {
  return new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
}

/** Under the top bar on every page while the control is out of reach: what is shown is old. */
export function ConnectionLost() {
  const { lostSince } = useLiveData();
  if (lostSince == null) return null;
  return (
    <p className={styles.strip} role="status" aria-label="Connection">
      <strong>Connection lost.</strong> This is what was known at {clockTime(lostSince)}. Trying again.
    </p>
  );
}
