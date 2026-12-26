import type { ReactNode } from "react";
import { Link } from "react-router-dom";

import { earlierRuns, isFinished, limitsText, type JobView } from "../../../data/jobs";
import { pausedText } from "../../../data/jobPause";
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
  PAUSING: "Pausing",
  PAUSED: "Paused",
  RESUMING: "Resuming",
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

/** `Sun 08:00`: a time in the next days. */
export function dayClock(at: number): string {
  return `${new Date(at).toLocaleString("en", { weekday: "short" })} ${formatEventTime(at).slice(0, 5)}`;
}

/** The time a Job has, had, or usually takes. */
export function jobTime(job: JobView, now: number): string {
  const usual = job.usual_ms === null ? null : since(0, job.usual_ms);
  if (job.ended_at !== null) {
    const took = job.started_at === null ? "" : `, took ${since(job.started_at + job.paused_ms, job.ended_at)}`;
    return `${STATE_WORD[job.state]} ${clock(job.ended_at, now)}${took}`;
  }
  if (job.state === "PAUSED" && job.pause?.paused_at) return `Paused for ${since(job.pause.paused_at, now)}`;
  if (job.started_at !== null && job.state !== "BLOCKED") {
    return `${STATE_WORD[job.state]} for ${since(job.started_at + job.paused_ms, now)}, ${usual ? `usually ${usual}` : "usual time not known"}`;
  }
  return usual ? `Usually takes ${usual}` : "Time not known";
}

/** One Job: its name and command, what stands in its way, and what can be done. */
export function JobRow({ job, machine, place, now, more, children }: {
  job: JobView;
  machine?: string;
  /** Where it stands in the approved list. */
  place?: string | null;
  now: number;
  /** What is asked about it. */
  more?: ReactNode;
  children?: ReactNode;
}) {
  const paused = pausedText(job);
  const limits = isFinished(job) ? null : limitsText(job.spec);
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
      {limits && <p className={styles.place}>{limits}</p>}
      {paused && <p className={styles.place}>{paused}</p>}
      {place && <p className={styles.place}>{place}</p>}
      {job.reasons.map((text) => <p key={text} className={styles.reason}>{text}</p>)}
      {job.notes.map((text) => <p key={text} className={styles.note}>{text}</p>)}
      {earlierRuns(job).map((run) => {
        const when = `${run.paused ? "First part" : "Earlier run"} ${clock(run.started_at, now)}, ${since(run.started_at, run.ended_at)}`;
        return (
          <p key={run.started_at} className={styles.note}>
            {run.sessionId ? <Link to={`/app/sessions/${encodeURIComponent(run.sessionId)}`}>{when}</Link> : when}
            {run.reason && `: ${run.reason}`}
          </p>
        );
      })}
      {more}
      <div className={styles.actions}>{children}</div>
    </li>
  );
}
