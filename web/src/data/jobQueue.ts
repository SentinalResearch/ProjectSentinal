import type { JobListEndReason } from "../protocol/JobListEndReason";
import { isActive, isFinished, type JobChange, type JobView, type QueueView } from "./jobs";

const HOUR = 3_600_000;
const MORNING = 8 * 60;

/** The next morning (minutes after midnight) here that leaves at least two hours to work in. */
export function nextMorning(now: number, morning = MORNING): number {
  const at = new Date(now + 2 * HOUR);
  if (at.getHours() * 60 + at.getMinutes() >= morning) at.setDate(at.getDate() + 1);
  return at.setHours(Math.floor(morning / 60), morning % 60, 0, 0);
}

/** Approve these Jobs exactly as they are shown. */
export function approval(jobs: JobView[], endsAt: number): JobChange {
  return {
    type: "APPROVE_JOB_LIST",
    jobs: jobs.map((job) => ({ job_id: job.id, fingerprint: job.fingerprint ?? "" })),
    ends_at: endsAt,
  };
}

/** How long the Jobs take together, as far as that is known. */
export function together(jobs: JobView[]): { ms: number; unknown: number } {
  const known = jobs.flatMap((job) => (job.usual_ms === null ? [] : [job.usual_ms]));
  return { ms: known.reduce((sum, ms) => sum + ms, 0), unknown: jobs.length - known.length };
}

/** Where a waiting Job stands in a list that runs. */
export function placeInList(job: JobView, queue: QueueView | null | undefined): string | null {
  const list = queue?.list;
  if (!list || list.ended || isActive(job) || isFinished(job)) return null;
  const listed = list.jobs.find((entry) => entry.job_id === job.id);
  if (!listed) return "Not in the approved list";
  return listed.fingerprint === job.fingerprint ? "In the approved list" : "Changed since you approved the list";
}

const OVER: Record<JobListEndReason, string> = {
  FINISHED: "none of its jobs is left to run",
  TIME: "its time was up",
  STOPPED: "you ended it",
  UNSURE: "Sentinal stopped while starting a job, which may still be running",
};

/** The approved list in one sentence, or null when there is nothing to say. */
export function listSentence(queue: QueueView, jobs: JobView[], now: number, clock: (at: number) => string): string | null {
  const list = queue.list;
  if (!list) return null;
  // Its end is news for a day.
  if (list.ended) return now - list.ended.at < 24 * HOUR ? `The approved list is over: ${OVER[list.ended.reason]}.` : null;
  const left = list.jobs.filter((entry) => jobs.some((job) => job.id === entry.job_id && !isFinished(job))).length;
  return `${left} of ${list.jobs.length} approved ${list.jobs.length === 1 ? "job" : "jobs"} left. Nothing starts after ${clock(list.ends_at)}.`;
}
