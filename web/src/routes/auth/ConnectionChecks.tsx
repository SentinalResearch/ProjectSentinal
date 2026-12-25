import { useAuth } from "../../context/AuthContext";
import styles from "./auth.module.css";

type CheckState = "done" | "pending" | "failed" | "skipped";

/** What has been checked on the way to the server, and the way back when nothing answered. */
export function ConnectionChecks() {
  const { loading, reachable, latencyMs, retry } = useAuth();
  const unreachable = !loading && !reachable;
  const rest: CheckState = loading ? "pending" : unreachable ? "skipped" : "done";
  const connection = window.location.protocol === "https:" ? "https" : window.isSecureContext ? "local" : "http";
  const word = (done: string) => (loading ? "…" : unreachable ? "not checked" : done);
  const checks: { label: string; state: CheckState; detail: string }[] = [
    {
      label: "Server",
      state: unreachable ? "failed" : rest,
      detail: loading ? "…" : reachable ? (latencyMs === null ? "answered" : `${latencyMs} ms`) : "no answer",
    },
    { label: "Connection", state: rest, detail: word(connection) },
    { label: "Sign-in", state: rest, detail: word("ready") },
  ];

  return (
    <div className={styles.form}>
      <ol className={styles.checks} aria-label="Startup checks" aria-live="polite">
        {checks.map((check) => (
          <li key={check.label} data-state={check.state}>
            <b>{check.label}</b>
            <span>{check.detail}</span>
          </li>
        ))}
      </ol>
      {unreachable && (
        <>
          <p className={styles.command}>
            On the computer that runs Sentinal: <code>sentinal status</code>
          </p>
          <button type="button" className={`${styles.word} ${styles.action}`} onClick={retry}>
            Try again →
          </button>
        </>
      )}
    </div>
  );
}
