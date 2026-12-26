import { describe, expect, it } from "vitest";

import { approval, listSentence, nextMorning, placeInList, together } from "./jobQueue";
import type { JobView, QueueView } from "./jobs";

const HOUR = 3_600_000;

function job(id: number, more: Partial<JobView> = {}): JobView {
  return {
    id,
    spec: { name: `job ${id}`, cwd: "~", command: "make", inputs: [], after: [], gpu_memory_bytes: null, proof: null },
    state: "QUEUED", reasons: [], notes: [], code: null, needs_accept: false, exit_code: null,
    added_at: 1, started_at: null, ended_at: null, usual_ms: null, fingerprint: `print-${id}`, runs: [], list_id: null, retry_at: null, stopping_at: null,
    pause: null, pause_options: [], question: null, paused_ms: 0, resumed_at: null, resumes: false, ...more,
  };
}

const queue = (more: Partial<NonNullable<QueueView["list"]>> = {}): QueueView => ({
  list: { id: 1, jobs: [{ job_id: 1, fingerprint: "print-1" }, { job_id: 2, fingerprint: "old" }], approved_at: 1, ends_at: 9, ended: null, ...more },
  hands_off: false,
  notes: [],
  in_use: null,
  use_settings: null,
  messages: null,
  messages_reach: false,
});

describe("the approved list", () => {
  it("ends at the next 8:00 that leaves two hours", () => {
    const morning = (day: number, hour: number, minute = 0) => new Date(nextMorning(new Date(2026, 11, day, hour, minute).getTime()));
    expect(morning(26, 21)).toEqual(new Date(2026, 11, 27, 8));
    expect(morning(26, 5)).toEqual(new Date(2026, 11, 26, 8));
    expect(morning(26, 6)).toEqual(new Date(2026, 11, 27, 8));
    expect(morning(26, 23, 30)).toEqual(new Date(2026, 11, 27, 8));
    expect(morning(31, 21)).toEqual(new Date(2027, 0, 1, 8));
  });

  it("approves what was shown, in that order", () => {
    expect(approval([job(4), job(2)], 9)).toEqual({
      type: "APPROVE_JOB_LIST", ends_at: 9,
      jobs: [{ job_id: 4, fingerprint: "print-4" }, { job_id: 2, fingerprint: "print-2" }],
    });
  });

  it("adds up only times it knows", () => {
    expect(together([job(1, { usual_ms: HOUR }), job(2), job(3, { usual_ms: HOUR })])).toEqual({ ms: 2 * HOUR, unknown: 1 });
  });

  it("says where each waiting Job stands", () => {
    expect([1, 2, 3].map((id) => placeInList(job(id), queue()))).toEqual([
      "In the approved list", "Changed since you approved the list", "Not in the approved list",
    ]);
    expect(placeInList(job(1, { state: "RUNNING" }), queue())).toBeNull();
    expect(placeInList(job(1), queue({ ended: { at: 1, reason: "TIME" } }))).toBeNull();
    expect(placeInList(job(1), null)).toBeNull();
  });

  it("tells its progress, and its end for one day", () => {
    const jobs = [job(1), job(2, { state: "DONE" })];
    expect(listSentence(queue(), jobs, 5, () => "Sun 08:00")).toBe("1 of 2 approved jobs left. Nothing starts after Sun 08:00.");
    const over = queue({ ended: { at: 0, reason: "UNSURE" } });
    expect(listSentence(over, jobs, HOUR, String)).toContain("may still be running");
    expect(listSentence(over, jobs, 25 * HOUR, String)).toBeNull();
  });
});
