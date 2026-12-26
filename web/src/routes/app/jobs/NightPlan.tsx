import type { PlannedJob } from "../../../data/jobPlan";
import styles from "./Jobs.module.css";
import { hourMinute, planText } from "./jobText";

/** Room for a Job whose end is not known, as a part of the line. */
const OPEN_END = 0.12;

/** The Jobs on a line of time, each as long as it usually takes. */
export function NightPlan({ plan, machine, now }: { plan: PlannedJob[]; machine: string; now: number }) {
  const timed = plan.filter((job): job is PlannedJob & { from: number } => job.from !== null);
  const known = timed.flatMap((job) => (job.to === null ? [] : [job.to]));
  // A line needs at least one length to be drawn to.
  if (known.length === 0) return null;
  const end = Math.max(...known);
  const open = timed.some((job) => job.to === null);
  const share = (at: number) => ((at - now) / (end - now)) * (open ? 1 - OPEN_END : 1) * 100;
  const label = `Plan for ${machine}: ${timed.map((job) => `${job.name} ${planText(job)}`).join(", ")}`;
  // A time needs room to be read.
  const marks: { at: number; left: number }[] = [];
  for (const at of [...timed.map((job) => job.from), end]) {
    const left = share(at);
    if (marks.every((mark) => Math.abs(mark.left - left) >= 9)) marks.push({ at, left });
  }
  return (
    <div className={styles.night} role="img" aria-label={label}>
      {timed.map((job) => {
        const left = share(job.from);
        const width = (job.to === null ? 100 : share(job.to)) - left;
        return (
          <span key={job.id} className={styles.block} data-running={job.running || undefined} data-open={job.to === null || undefined} style={{ left: `${left}%`, width: `calc(${width}% - 2px)` }} title={job.name}>
            {width >= 9 && job.name}
          </span>
        );
      })}
      {marks.map(({ at, left }) => (
        <em key={at} data-edge={left === 0 ? "first" : left > 95 ? "last" : undefined} style={{ left: `${left}%` }}>
          {left === 0 ? "Now" : hourMinute(at)}
        </em>
      ))}
    </div>
  );
}
