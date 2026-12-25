import type { ReactNode } from "react";
import { Link } from "react-router-dom";

import type { JobView } from "../../../data/jobs";
import { formatEventTime } from "../../../data/format";
import { since } from "../machineText";
import page from "../page/Page.module.css";
import styles from "./Jobs.module.css";

const STATE_WORD: Record<JobView["state"], string> = {
  QUEUED: "Ready",
  BLOCKED: "Blocked",
  STARTING: "Starting",
  RUNNING: "Running",
  FINISHING: "Finishing",
  DONE: "Done",
  FAILED: "Failed",
  CANCELLED: "Cancelled",
};

/** `17:48` today, `24 Dec 17:48` before: a finished Job may be days old. */
function clock(at: number, now: number): string {
  const time = formatEventTime(at).slice(0, 5);
  const day = new Date(at);
  if (day.toDateString() === new Date(now).toDateString()) return time;
  return `${day.getDate()} ${day.toLocaleString("en", { month: "short" })} ${time}`;
}

/** The time a Job has, had, or usually takes. */
export function jobTime(job: JobView, now: number): string {
  const usual = job.usual_ms === null ? null : since(0, job.usual_ms);
  if (job.ended_at !== null) {
    const took = job.started_at === null ? "" : `, took ${since(job.started_at, job.ended_at)}`;
    return `${STATE_WORD[job.state]} ${clock(job.ended_at, now)}${took}`;
  }
  if (job.started_at !== null && job.state !== "BLOCKED") {
    return `${STATE_WORD[job.state]} for ${since(job.started_at, now)}, ${usual ? `usually ${usual}` : "usual time not known"}`;
  }
  return usual ? `Usually takes ${usual}` : "Time not known";
}

/** One Job: its name and command, what stands in its way, and what can be done. */
export function JobRow({ job, machine, now, children }: { job: JobView; machine?: string; now: number; children?: ReactNode }) {
  return (
    <li className={styles.job} data-state={job.state}>
      <div className={styles.head}>
        {job.sessionId ? (
          <Link className={styles.name} to={`/app/sessions/${encodeURIComponent(job.sessionId)}`}>{job.spec.name}</Link>
        ) : (
          <span className={styles.name}>{job.spec.name}</span>
        )}
        {machine && <span className={page.where}>{machine}</span>}
        <span className={styles.time}>{jobTime(job, now)}</span>
      </div>
      <p className={styles.command}>{job.spec.command}</p>
      <p className={styles.folder}>{job.spec.cwd}</p>
      {job.reasons.map((text) => <p key={text} className={styles.reason}>{text}</p>)}
      {job.notes.map((text) => <p key={text} className={styles.note}>{text}</p>)}
      <div className={styles.actions}>{children}</div>
    </li>
  );
}
