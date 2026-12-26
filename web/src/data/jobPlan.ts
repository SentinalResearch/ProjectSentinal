import { holdsMachine, type JobView } from "./jobs";

export interface PlannedJob {
  id: number;
  name: string;
  running: boolean;
  /** When it starts, or null when that cannot be said. */
  from: number | null;
  /** When it is done, or null when its length is not known. */
  to: number | null;
}

/**
 * When one Machine's Jobs would run if they start one after another from now,
 * from how long each usually takes. Once one of them has no known end, nothing
 * after it gets a time.
 */
export function planOf(jobs: JobView[], now: number, leftMs?: number): PlannedJob[] {
  const holder = jobs.find(holdsMachine);
  const plan: PlannedJob[] = [];
  let free: number | null = now;
  if (holder?.state === "PAUSED") free = null;
  else if (holder) {
    const ran = holder.started_at === null ? 0 : now - holder.started_at - holder.paused_ms;
    const left = leftMs ?? (holder.usual_ms === null ? 0 : holder.usual_ms - ran);
    free = left > 0 ? now + left : null;
    plan.push({ id: holder.id, name: holder.spec.name, running: true, from: now, to: free });
  }
  for (const job of jobs.filter((entry) => entry.state === "QUEUED")) {
    const from: number | null = free === null ? null : Math.max(free, job.retry_at ?? 0);
    free = from === null || job.usual_ms === null ? null : from + job.usual_ms;
    plan.push({ id: job.id, name: job.spec.name, running: false, from, to: free });
  }
  return plan;
}
