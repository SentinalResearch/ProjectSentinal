import { describe, expect, it } from "vitest";

import { planOf } from "./jobPlan";
import type { JobView } from "./jobs";

const HOUR = 3_600_000;
const NOW = new Date(2026, 11, 26, 20, 0).getTime();

const job = (id: number, more: Partial<JobView> = {}): JobView => ({
  id, spec: { name: `job ${id}`, cwd: "~", command: "x", inputs: [], after: [], gpu_memory_bytes: null, proof: null },
  state: "QUEUED", reasons: [], notes: [], code: null, needs_accept: false, exit_code: null, added_at: 1, started_at: null, ended_at: null,
  usual_ms: null, fingerprint: "", runs: [], list_id: null, retry_at: null, stopping_at: null,
  pause: null, pause_options: [], question: null, paused_ms: 0, resumed_at: null, resumes: false, ...more,
});
const spans = (jobs: JobView[], left?: number) => planOf(jobs, NOW, left).map(({ id, from, to }) => [id, from === null ? null : (from - NOW) / HOUR, to === null ? null : (to - NOW) / HOUR]);

describe("the plan for the waiting Jobs", () => {
  it("runs one after another, after the one that runs now", () => {
    const running = job(9, { state: "RUNNING", started_at: NOW - HOUR, usual_ms: 3 * HOUR });
    expect(spans([job(1, { usual_ms: HOUR }), running, job(2, { usual_ms: 2 * HOUR })])).toEqual([[9, 0, 2], [1, 2, 3], [2, 3, 5]]);
  });

  it("does not guess when anything after a Job of unknown length starts", () => {
    expect(spans([job(1, { usual_ms: HOUR }), job(2), job(3, { usual_ms: HOUR })])).toEqual([[1, 0, 1], [2, 1, null], [3, null, null]]);
  });

  it("trusts the time the program itself says is left, and nothing once a Job is past its usual time", () => {
    const late = job(9, { state: "RUNNING", started_at: NOW - 5 * HOUR, usual_ms: 3 * HOUR });
    expect(spans([late, job(1, { usual_ms: HOUR })])).toEqual([[9, 0, null], [1, null, null]]);
    expect(spans([late, job(1, { usual_ms: HOUR })], HOUR)).toEqual([[9, 0, 1], [1, 1, 2]]);
  });

  it("counts only the time a Job ran, not the time it was paused", () => {
    const running = job(9, { state: "RUNNING", started_at: NOW - 4 * HOUR, paused_ms: 2 * HOUR, usual_ms: 3 * HOUR });
    expect(spans([running])).toEqual([[9, 0, 1]]);
  });

  it("leaves out what is blocked, finished or stopped to go on later, and waits for a retry", () => {
    expect(spans([job(1, { state: "BLOCKED" }), job(2, { state: "DONE" }), job(3, { state: "PAUSED" }), job(4, { usual_ms: HOUR, retry_at: NOW + 2 * HOUR })])).toEqual([[4, 2, 3]]);
  });

  it("plans nothing behind a frozen Job", () => {
    const frozen = job(9, { state: "PAUSED", pause: { how: "FREEZE" } as JobView["pause"] });
    expect(spans([frozen, job(1, { usual_ms: HOUR })])).toEqual([[1, null, null]]);
  });
});
