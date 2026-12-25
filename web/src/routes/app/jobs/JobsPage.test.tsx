import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import type { JobView, MachineJobs } from "../../../data/jobs";
import { resetViewport, setViewport } from "../../../test-viewport";
import { renderAt } from "../phone/harness";
import { jobTime } from "./JobRow";
import { JobsPage } from "./JobsPage";

const HOUR = 3_600_000;

function job(id: number, name: string, more: Partial<JobView> = {}): JobView {
  return {
    id,
    spec: { name, cwd: "~/work", command: `run ${name}`, inputs: [], after: [], gpu_memory_bytes: null, proof: null },
    state: "QUEUED", reasons: [], notes: [], code: null, needs_accept: false, exit_code: null,
    added_at: 1, started_at: null, ended_at: null, usual_ms: null, ...more,
  };
}

function show(lists: MachineJobs[]) {
  vi.spyOn(dataAdapter, "getJobs").mockResolvedValue(lists);
  const change = vi.spyOn(dataAdapter, "changeJobs").mockImplementation(async (id) => lists.find((l) => l.machineId === id)!.jobs);
  renderAt("/app/jobs", [{ path: "jobs", element: <JobsPage /> }]);
  return change;
}

const section = (name: string) => screen.findByRole("region", { name }, { timeout: 5000 });

describe.each([1440, 390])("the Jobs page at %d px", (width) => {
  beforeEach(() => setViewport(width));
  afterEach(() => {
    resetViewport();
    vi.restoreAllMocks();
  });

  it("groups Jobs by what they need, with the usual time or that it is not known", async () => {
    show([{ machineId: "rtx", jobs: [
      job(1, "now", { state: "RUNNING", started_at: Date.now() - 2 * HOUR, usual_ms: 6 * HOUR, sessionId: "qwen" }),
      job(2, "next", { usual_ms: HOUR }),
      job(3, "new"),
      job(4, "stuck", { state: "BLOCKED", reasons: ["Input not found: data"] }),
      job(5, "old", { state: "FAILED", reasons: ["It exited with code 2."], started_at: 1, ended_at: 2 }),
    ] }]);
    const running = within(await section("Running now"));
    expect(running.getByRole("link", { name: "now" })).toHaveAttribute("href", "/app/sessions/qwen");
    expect(running.getByText("Running for 2h 0m, usually 6h 0m")).toBeInTheDocument();
    const ready = within(await section("Ready"));
    expect(ready.getByText("Usually takes 1h 0m")).toBeInTheDocument();
    expect(ready.getByText("Time not known")).toBeInTheDocument();
    expect(within(await section("Needs attention")).getByText("Input not found: data")).toBeInTheDocument();
    expect(within(await section("Finished")).getByText("It exited with code 2.")).toBeInTheDocument();
    for (const start of ready.getAllByRole("button", { name: /^Start/ })) expect(start).toBeDisabled();
  });

  it("starts, moves and cancels a waiting Job on its own Machine", async () => {
    const change = show([
      { machineId: "rtx", jobs: [job(1, "a"), job(2, "b"), job(3, "c", { reasons: ['Waits for "a".'] })] },
      { machineId: "mini", jobs: [job(1, "far")] },
    ]);
    const user = userEvent.setup();
    const ready = within(await section("Ready"));
    const press = async (name: string) => {
      await waitFor(() => expect(ready.getByRole("button", { name })).toBeEnabled());
      await user.click(ready.getByRole("button", { name }));
    };
    expect(ready.getByRole("button", { name: "Start: c on RTX-PC" })).toBeDisabled();
    expect(ready.getByRole("button", { name: "Move up: a on RTX-PC" })).toBeDisabled();
    expect(ready.queryByRole("button", { name: /Move up: far/ })).not.toBeInTheDocument();
    await press("Start: far on Mac Mini");
    expect(change).toHaveBeenLastCalledWith("mini", { type: "START_JOB", job_id: 1 });
    await press("Move up: b on RTX-PC");
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "MOVE_JOB", job_id: 2, before: 1 });
    await press("Move down: a on RTX-PC");
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "MOVE_JOB", job_id: 1, before: 3 });
    await press("Move down: b on RTX-PC");
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "MOVE_JOB", job_id: 2, before: null });
    await press("Cancel: b on RTX-PC");
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "CANCEL_JOB", job_id: 2 });
  });

  it("asks before it stops a running Job", async () => {
    const change = show([{ machineId: "rtx", jobs: [job(1, "now", { state: "RUNNING", started_at: 1, sessionId: "qwen" })] }]);
    const user = userEvent.setup();
    await user.click(within(await section("Running now")).getByRole("button", { name: "Stop: now" }));
    expect(change).not.toHaveBeenCalled();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop the job" }));
    expect(change).toHaveBeenCalledWith("rtx", { type: "CANCEL_JOB", job_id: 1 });
  });

  it("offers to use a held Job as it is, and to check again", async () => {
    const change = show([{ machineId: "rtx", jobs: [
      job(1, "moved", { state: "BLOCKED", needs_accept: true, reasons: ["The code changed since you added this Job: a is now b."] }),
      job(2, "stuck", { state: "BLOCKED", reasons: ["Input not found: data"] }),
    ] }]);
    const user = userEvent.setup();
    const held = within(await section("Needs attention"));
    expect(held.getAllByRole("button", { name: /Use it as it is now/ })).toHaveLength(1);
    await user.click(held.getByRole("button", { name: "Use it as it is now: moved" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "ACCEPT_JOB", job_id: 1 });
    await waitFor(() => expect(held.getByRole("button", { name: "Check again" })).toBeEnabled());
    await user.click(held.getByRole("button", { name: "Check again" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "CHECK_JOBS" });
  });

  it("adds a Job from the form, and keeps the form open when the Machine refuses", async () => {
    const change = show([{ machineId: "rtx", jobs: [job(1, "first")] }]);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Add a job" }, { timeout: 5000 }));
    const form = within(screen.getByRole("form", { name: "Add a job" }));
    await user.click(form.getByRole("button", { name: "Add to the list" }));
    expect(form.getByRole("alert")).toHaveTextContent("Write the command");
    await user.type(form.getByLabelText("Command"), "make train");
    await user.type(form.getByLabelText("Folder"), "~/work");
    await user.click(form.getByRole("checkbox", { name: "first" }));
    change.mockRejectedValueOnce(new Error("daemon request failed: the list holds 500 Jobs already"));
    await user.click(form.getByRole("button", { name: "Add to the list" }));
    expect(await screen.findByText("The list holds 500 Jobs already")).toBeInTheDocument();
    await user.click(form.getByRole("button", { name: "Add to the list" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "ADD_JOB", spec: expect.objectContaining({
      name: "make train", command: "make train", cwd: "~/work", after: [1],
    }) });
    await waitFor(() => expect(screen.queryByRole("form", { name: "Add a job" })).not.toBeInTheDocument());
  });

  it("fills the form from a finished Job", async () => {
    show([{ machineId: "rtx", jobs: [job(5, "old", { state: "DONE", started_at: 1, ended_at: 2 })] }]);
    const user = userEvent.setup();
    await user.click(within(await section("Finished")).getByRole("button", { name: "Add again: old" }));
    expect(screen.getByLabelText("Command")).toHaveValue("run old");
  });

  it("names the Machines whose Jobs it cannot show", async () => {
    show([{ machineId: "rtx", jobs: [] }, { machineId: "mini", jobs: [], problem: "OLDER" }]);
    expect(await screen.findByText(/Update Sentinal on Mac Mini/, {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getByText(/Not online now, so its jobs are not shown: MacBook/)).toBeInTheDocument();
    expect(screen.getByText("Nothing is waiting.")).toBeInTheDocument();
  });
});

it("dates a Job that finished on another day", () => {
  const now = new Date(2026, 11, 25, 9, 0).getTime();
  const done = (at: Date) => jobTime(job(1, "a", { state: "DONE", started_at: at.getTime() - HOUR, ended_at: at.getTime() }), now);
  expect(done(new Date(2026, 11, 25, 7, 48))).toBe("Done 07:48, took 1h 0m");
  expect(done(new Date(2026, 11, 24, 17, 48))).toBe("Done 24 Dec 17:48, took 1h 0m");
});
