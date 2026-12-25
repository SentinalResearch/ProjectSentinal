import type { GpuUseView, PauseCheckView, Session } from "../../data/types";
import styles from "./MachinePanel.module.css";
import { gigabytes, since } from "./machineText";

/** Less than this is a driver's or desktop's own use, not a missing holder. */
const WORTH_SAYING_BYTES = 256 * 1024 ** 2;

function nameOf(sessions: Session[], id: string): string {
  return sessions.find((session) => session.id === id)?.name ?? id;
}

/** Who holds each GPU's memory (J1). */
export function GpuUseCard({ gpus, sessions }: { gpus: GpuUseView[]; sessions: Session[] }) {
  if (gpus.length === 0) return null;
  return (
    <section className={styles.card} aria-label="GPU memory">
      <h2 className={styles.cardTitle}>GPU memory</h2>
      {gpus.map((gpu) => (
        <div key={gpu.index} className={styles.processGroup}>
          <span className={styles.listName}>
            GPU {gpu.index} · {gigabytes(gpu.usedBytes)} of {gigabytes(gpu.totalBytes)} in use
          </span>
          <ul className={styles.list}>
            {gpu.holders.map((holder) => (
              <li key={holder.pid} className={styles.gpuRow}>
                <span className={styles.gpuCommand}>
                  {holder.command ?? holder.name ?? "Process details not visible"}
                </span>
                <span className="mono">{holder.memBytes === undefined ? "not reported" : gigabytes(holder.memBytes)}</span>
                <span className={styles.muted}>
                  {holder.sessionId ? nameOf(sessions, holder.sessionId) : "Not in a Sentinal Session"} · PID {holder.pid}
                </span>
              </li>
            ))}
          </ul>
          {gpu.unexplainedBytes === undefined ? (
            <p className={styles.muted}>The driver does not report every process's memory here.</p>
          ) : (
            gpu.unexplainedBytes >= WORTH_SAYING_BYTES && (
              <p className={styles.muted}>
                {gigabytes(gpu.unexplainedBytes)} more is in use by something Sentinal cannot see, such as the desktop.
              </p>
            )
          )}
        </div>
      ))}
    </section>
  );
}

/** One Command's answer to "can this be paused safely?", as a headline and its reason. */
export function pauseText(check: PauseCheckView, now: number): { headline: string; reason: string } {
  const ran = since(check.startedAt, now);
  switch (check.verdict) {
    case "CHECKPOINT_SAVED":
      return {
        headline: "Probably",
        reason: `${check.checkpoint?.path ?? "A checkpoint"} was saved ${since(check.checkpoint?.savedAt, now)} ago. `
          + "Stopping loses the work since then, if the program can resume from it. Sentinal cannot check that.",
      };
    case "CHECKPOINT_SAVING":
      return {
        headline: "Not right now",
        reason: `${check.checkpoint?.path ?? "A checkpoint"} is still being written.`,
      };
    case "NO_CHECKPOINT":
      return { headline: "No", reason: `No checkpoint found in its folder. Stopping would lose ${ran} of work.` };
    case "SERVER":
      return { headline: "Yes", reason: "This is a model server. It has no progress to lose, but its users are cut off." };
    case "UNKNOWN":
      return { headline: "Unknown", reason: `Sentinal could not look for checkpoints: ${check.unknownReason ?? "no reason given"}.` };
  }
}

/** Whether each training or GPU Command could be stopped without losing work (J1). */
export function PauseChecksCard({ checks, sessions, now }: { checks: PauseCheckView[]; sessions: Session[]; now: number }) {
  if (checks.length === 0) return null;
  return (
    <section className={styles.card} aria-label="Can it be paused safely?">
      <h2 className={styles.cardTitle}>Can it be paused safely?</h2>
      <ul className={styles.list}>
        {checks.map((check) => {
          const { headline, reason } = pauseText(check, now);
          return (
            <li key={check.sessionId} className={styles.pauseRow}>
              <span className={styles.listName}>{nameOf(sessions, check.sessionId)}</span>
              <span>
                <strong>{headline}.</strong> {reason}
                {check.gpuMemBytes ? ` Freezing it instead would keep ${gigabytes(check.gpuMemBytes)} of GPU memory.` : ""}
              </span>
            </li>
          );
        })}
      </ul>
      <p className={styles.muted}>Sentinal only looks. It does not pause anything.</p>
    </section>
  );
}
