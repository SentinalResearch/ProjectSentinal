import { useState, type ReactNode } from "react";
import { Link } from "react-router-dom";

import { finishClock } from "../../../data/estimate";
import { earlierRuns, isFinished, limitsText, type JobView } from "../../../data/jobs";
import { gib, pausedText } from "../../../data/jobPause";
import type { PlannedJob } from "../../../data/jobPlan";
import type { Machine, Session } from "../../../data/types";
import { progressText } from "../../../data/format";
import { DotRow } from "../dashboard/Dots";
import { runningRow } from "../dashboard/overview";
import { since } from "../machineText";
import page from "../page/Page.module.css";
import { Facts } from "../page/Parts";
import styles from "./Jobs.module.css";
import { clock, planText, STATE_WORD, usualText } from "./jobText";

function JobName({ job, machine }: { job: JobView; machine?: string }) {
  return (
    <div className={styles.head}>
      {job.sessionId ? (
        <Link className={styles.name} to={`/app/sessions/${encodeURIComponent(job.sessionId)}`}>{job.spec.name}</Link>
      ) : (
        <span className={styles.name}>{job.spec.name}</span>
      )}
      {machine && <span className={page.where}>{machine}</span>}
    </div>
  );
}

/** What stands behind a Job: its folder, its limits, and the runs before this one. */
function JobDetails({ job, now }: { job: JobView; now: number }) {
  const limits = isFinished(job) ? null : limitsText(job.spec);
  const paused = pausedText(job);
  return (
    <>
      <p className={styles.folder}>{job.spec.cwd}</p>
      {limits && <p className={styles.note}>{limits}</p>}
      {paused && <p className={styles.note}>{paused}</p>}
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
    </>
  );
}

/** A Job that has a terminal: how far it is, and what can be done with it. */
export function ActiveJob({ job, machine, host, session, now, more, children }: {
  job: JobView;
  /** Its Machine's name, when there is more than one. */
  machine?: string;
  host?: Machine;
  session?: Session;
  now: number;
  more?: ReactNode;
  children?: ReactNode;
}) {
  const paused = job.state === "PAUSED";
  const row = session && !paused ? runningRow(session, host, now) : null;
  const ran = job.started_at === null ? null : since(job.started_at + job.paused_ms, now);
  const done = finishClock(session?.estimate, now);
  const vram = session?.metrics?.vramGB;
  const total = session?.metrics?.vramTotalGB;
  return (
    <li className={styles.job} data-state={job.state}>
      <JobName job={job} machine={machine} />
      <p className={styles.command}>{job.spec.command}</p>
      {row?.percent != null && <div className={styles.dots}><DotRow percent={row.percent} label={row.label} kind={row.kind} /></div>}
      <Facts
        facts={[
          session?.progress && !paused && ["Progress", progressText(session.progress)],
          paused && job.pause?.paused_at
            ? ["Paused for", since(job.pause.paused_at, now)]
            : ran !== null && [`${STATE_WORD[job.state]} for`, ran],
          ["Usually", job.usual_ms === null ? "not known" : since(0, job.usual_ms)],
          done !== undefined && !paused && ["Done around", done],
          vram !== undefined && !paused && ["GPU memory", total ? `${vram} of ${total} GB` : `${vram} GB`],
        ]}
      />
      {job.reasons.map((text) => <p key={text} className={styles.reason}>{text}</p>)}
      <JobDetails job={job} now={now} />
      {more}
      <div className={styles.actions}>{children}</div>
    </li>
  );
}

/** A Job in the way of which something stands that only the owner can move. */
export function HeldJob({ job, machine, now, children }: { job: JobView; machine?: string; now: number; children?: ReactNode }) {
  return (
    <li className={styles.job}>
      <JobName job={job} machine={machine} />
      {job.reasons.map((text) => <p key={text} className={styles.reason}>{text}</p>)}
      <p className={styles.command}>{job.spec.command}</p>
      <JobDetails job={job} now={now} />
      <div className={styles.actions}>{children}</div>
    </li>
  );
}

/** A waiting Job: one line in its place, the rest when it is opened. */
export function QueuedJob({ job, number, planned, place, now, children }: {
  job: JobView;
  number: number;
  planned?: PlannedJob;
  /** Where it stands in the approved list. */
  place?: string | null;
  now: number;
  children?: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const when = planText(planned);
  const size = job.spec.gpu_memory_bytes;
  return (
    <li className={styles.queued}>
      <h3>
        <button type="button" className={styles.opener} aria-expanded={open} aria-label={job.spec.name} onClick={() => setOpen(!open)}>
          <span className={styles.number}>{number}</span>
          <span className={styles.queuedName}>{job.spec.name}</span>
          <span className={styles.mark} aria-hidden="true">{open ? "−" : "+"}</span>
        </button>
      </h3>
      <div className={styles.summary}>
        <p className={styles.command}>{job.spec.command}</p>
        <p className={styles.time}>
          {when && <strong>{when}</strong>}
          <span>{usualText(job)}{size ? `, ${gib(size)} on the GPU` : ""}</span>
        </p>
        {place && <p className={styles.note}>{place}</p>}
        {job.reasons.map((text) => <p key={text} className={styles.reason}>{text}</p>)}
        {open && (
          <>
            <JobDetails job={job} now={now} />
            <div className={styles.actions}>{children}</div>
          </>
        )}
      </div>
    </li>
  );
}
