import { useState } from "react";

import { together, nextMorning } from "../../../data/jobQueue";
import { limitsText, type JobView } from "../../../data/jobs";
import { since } from "../machineText";
import page from "../page/Page.module.css";
import styles from "./Jobs.module.css";
import { dayClock } from "./jobText";

/** What will run, in its order, and the one press that approves it (J3). */
export function ListForm({
  jobs,
  machine,
  morning,
  busy,
  onApprove,
  onClose,
}: {
  /** The ready Jobs as they were when this was opened. */
  jobs: JobView[];
  machine: string;
  /** When its summary comes, in minutes after midnight. */
  morning?: number;
  busy: boolean;
  onApprove: (jobs: JobView[], endsAt: number) => void;
  onClose: () => void;
}) {
  const [out, setOut] = useState<number[]>([]);
  const [endsAt] = useState(() => nextMorning(Date.now(), morning));
  const chosen = jobs.filter((job) => !out.includes(job.id));
  const { ms, unknown } = together(chosen);
  const time = [
    ms > 0 ? `About ${since(0, ms)}` : null,
    unknown > 0 ? `${unknown} ${unknown === 1 ? "job" : "jobs"} of unknown length` : null,
  ].filter(Boolean).join(", and ");

  return (
    <form
      className={styles.form}
      aria-label={`Approve for tonight on ${machine}`}
      onSubmit={(event) => {
        event.preventDefault();
        onApprove(chosen, endsAt);
      }}
    >
      <h2 className={styles.formTitle}>Approve for tonight on {machine}</h2>
      <ol className={styles.list}>
        {jobs.map((job) => (
          <li key={job.id}>
            <label>
              <input
                type="checkbox"
                checked={!out.includes(job.id)}
                onChange={() => setOut(out.includes(job.id) ? out.filter((id) => id !== job.id) : [...out, job.id])}
              />
              <span className={styles.listName}>{job.spec.name}</span>
              <span className={styles.listTime}>{job.usual_ms === null ? "time not known" : `about ${since(0, job.usual_ms)}`}</span>
            </label>
            <p className={styles.command}>{job.spec.command}</p>
            <p className={styles.folder}>{job.spec.cwd}</p>
            {limitsText(job.spec) && <p className={styles.note}>{limitsText(job.spec)}</p>}
          </li>
        ))}
      </ol>
      <p className={styles.note}>
        {time && `${time}. `}One runs at a time on {machine}, without asking again. A job that fails does not stop the others.
        Nothing starts after {dayClock(endsAt)}.
      </p>
      <div className={styles.actions}>
        <button type="submit" className={styles.primary} disabled={busy || chosen.length === 0}>
          {busy ? "Checking…" : "Approve and start"}
        </button>
        <button type="button" className={page.action} onClick={onClose}>Not now</button>
      </div>
    </form>
  );
}
