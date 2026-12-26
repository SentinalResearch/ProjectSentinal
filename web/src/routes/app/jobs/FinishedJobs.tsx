import { useState, type ReactNode } from "react";
import { Link } from "react-router-dom";

import type { JobView } from "../../../data/jobs";
import parts from "../page/Parts.module.css";
import styles from "./Jobs.module.css";
import { clock, STATE_WORD, tookText } from "./jobText";

const FIRST = 10;

/** "Done", or how it ended and why. */
function result(job: JobView): string {
  return [STATE_WORD[job.state], job.reasons.join(" ")].filter(Boolean).join(": ");
}

export interface FinishedJob {
  key: string;
  job: JobView;
  machine?: string;
}

/** What ran, newest first, as a table: there is little to say about each. */
export function FinishedJobs({ jobs, now, actions }: { jobs: FinishedJob[]; now: number; actions: (index: number) => ReactNode }) {
  const [all, setAll] = useState(false);
  const shown = all ? jobs : jobs.slice(0, FIRST);
  return (
    <>
      <table className={`${parts.table} ${parts.wide}`}>
        <thead>
          <tr>
            <th scope="col">Job</th>
            <th scope="col">Result</th>
            <th scope="col" className={parts.num}>Took</th>
            <th scope="col" className={parts.num}>Ended</th>
            <th scope="col"><span className={styles.hidden}>Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {shown.map(({ key, job, machine }, index) => (
            <tr key={key}>
              <th scope="row">
                {job.sessionId ? <Link className={styles.plain} to={`/app/sessions/${encodeURIComponent(job.sessionId)}`}>{job.spec.name}</Link> : job.spec.name}
                {machine && <span className={styles.on}> {machine}</span>}
              </th>
              <td className={job.state === "FAILED" ? parts.bad : undefined}>{result(job)}</td>
              <td className={parts.num} data-name="Took">{tookText(job)}</td>
              <td className={parts.num} data-name="Ended">{job.ended_at === null ? "—" : clock(job.ended_at, now)}</td>
              <td className={parts.num}><div className={styles.ends}>{actions(index)}</div></td>
            </tr>
          ))}
        </tbody>
      </table>
      {jobs.length > FIRST && (
        <button type="button" className={parts.link} onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show all ${jobs.length}`}
        </button>
      )}
    </>
  );
}
