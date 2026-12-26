import type { PlannedJob } from "../../../data/jobPlan";
import type { JobView } from "../../../data/jobs";
import { formatEventTime } from "../../../data/format";
import { since } from "../machineText";

export const STATE_WORD: Record<JobView["state"], string> = {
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

export const hourMinute = (at: number): string => formatEventTime(at).slice(0, 5);

/** `17:48` today, `24 Dec 17:48` before: a finished Job may be days old. */
export function clock(at: number, now: number): string {
  const day = new Date(at);
  if (day.toDateString() === new Date(now).toDateString()) return hourMinute(at);
  return `${day.getDate()} ${day.toLocaleString("en", { month: "short" })} ${hourMinute(at)}`;
}

/** `Sun 08:00`: a time in the next days. */
export function dayClock(at: number): string {
  return `${new Date(at).toLocaleString("en", { weekday: "short" })} ${hourMinute(at)}`;
}

/** How long a finished Job ran, without the time it was paused. */
export function tookText(job: JobView): string {
  return job.started_at === null || job.ended_at === null ? "—" : since(job.started_at + job.paused_ms, job.ended_at);
}

export function usualText(job: JobView): string {
  return job.usual_ms === null ? "time not known" : `usually ${since(0, job.usual_ms)}`;
}

/** "23:10 to 23:50", "after 05:10", or nothing when it cannot be said. */
export function planText(planned: PlannedJob | undefined): string | null {
  if (!planned || planned.from === null) return null;
  return planned.to === null ? `after ${hourMinute(planned.from)}` : `${hourMinute(planned.from)} to ${hourMinute(planned.to)}`;
}
