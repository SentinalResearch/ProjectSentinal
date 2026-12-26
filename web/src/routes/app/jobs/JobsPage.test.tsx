import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import type { JobView, MachineJobs, QueueView } from "../../../data/jobs";
import { resetViewport, setViewport } from "../../../test-viewport";
import { renderAt } from "../phone/harness";
import { clock, tookText } from "./jobText";
import { JobsPage } from "./JobsPage";

const HOUR = 3_600_000;

function job(id: number, name: string, more: Partial<JobView> = {}): JobView {
  return {
    id,
    spec: { name, cwd: "~/work", command: `run ${name}`, inputs: [], after: [], gpu_memory_bytes: null, proof: null },
    state: "QUEUED", reasons: [], notes: [], code: null, needs_accept: false, exit_code: null,
    added_at: 1, started_at: null, ended_at: null, usual_ms: null, fingerprint: `print-${id}`, runs: [], list_id: null, retry_at: null, stopping_at: null,
    pause: null, pause_options: [], question: null, paused_ms: 0, resumed_at: null, resumes: false, ...more,
  };
}

/** An older Machine's queue: it cannot pause. */
const queue = (more: Partial<QueueView> = {}): QueueView => ({ list: null, hands_off: false, notes: [], in_use: null, use_settings: null, messages: null, messages_reach: false, ...more });

function show(lists: MachineJobs[]) {
  vi.spyOn(dataAdapter, "getJobs").mockResolvedValue(lists);
  const change = vi.spyOn(dataAdapter, "changeJobs").mockImplementation(async (id) => lists.find((l) => l.machineId === id)!);
  renderAt("/app/jobs", [{ path: "jobs", element: <JobsPage /> }]);
  return change;
}

/** A waiting Job's actions are behind its name. */
async function openAll(region: ReturnType<typeof within>, user: ReturnType<typeof userEvent.setup>) {
  for (const button of region.getAllByRole("button", { expanded: false })) await user.click(button);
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
    const running = within(await section("Now"));
    expect(running.getByRole("link", { name: "now" })).toHaveAttribute("href", "/app/sessions/qwen");
    expect(running.getByText("Running for").nextSibling).toHaveTextContent("2h 0m");
    expect(running.getByText("Usually").nextSibling).toHaveTextContent("6h 0m");
    const ready = within(await section("Next"));
    expect(ready.getByText("usually 1h 0m")).toBeInTheDocument();
    expect(ready.getByText("time not known")).toBeInTheDocument();
    expect(within(await section("Needs you")).getByText("Input not found: data")).toBeInTheDocument();
    expect(within(await section("Finished")).getByText("Failed: It exited with code 2.")).toBeInTheDocument();
    await openAll(ready, userEvent.setup());
    for (const start of ready.getAllByRole("button", { name: /^Start/ })) expect(start).toBeDisabled();
  });

  it("starts, moves and cancels a waiting Job on its own Machine", async () => {
    const change = show([
      { machineId: "rtx", jobs: [job(1, "a"), job(2, "b"), job(3, "c", { reasons: ['Waits for "a".'] })] },
      { machineId: "mini", jobs: [job(1, "far")] },
    ]);
    const user = userEvent.setup();
    const ready = within(await section("Next"));
    await openAll(ready, user);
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

  it("shows a list before it runs, and approves exactly what was shown", async () => {
    const change = show([{ machineId: "rtx", queue: queue(), jobs: [
      job(1, "a", { usual_ms: HOUR }), job(2, "b"), job(3, "c"), job(4, "stuck", { state: "BLOCKED" }),
    ] }]);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Approve for tonight" }, { timeout: 5000 }));
    const form = within(screen.getByRole("form", { name: "Approve for tonight on RTX-PC" }));
    expect(change).not.toHaveBeenCalled();
    expect(form.queryByText("stuck")).not.toBeInTheDocument();
    expect(form.getByText("run a")).toBeInTheDocument();
    expect(form.getAllByText("~/work")).toHaveLength(3);
    await user.click(form.getByRole("checkbox", { name: /^b/ }));
    expect(form.getByText(/About 1h 0m, and 1 job of unknown length.*Nothing starts after \w+ 08:00/)).toBeInTheDocument();
    change.mockRejectedValueOnce(new Error("daemon request failed: the Jobs changed since you saw them"));
    await user.click(form.getByRole("button", { name: "Approve and start" }));
    expect(await screen.findByText("The Jobs changed since you saw them")).toBeInTheDocument();
    await user.click(form.getByRole("button", { name: "Approve and start" }));
    expect(change).toHaveBeenLastCalledWith("rtx", {
      type: "APPROVE_JOB_LIST", ends_at: expect.any(Number),
      jobs: [{ job_id: 1, fingerprint: "print-1" }, { job_id: 3, fingerprint: "print-3" }],
    });
    await waitFor(() => expect(screen.queryByRole("form")).not.toBeInTheDocument());
  });

  it("offers nothing to end or approve where nothing waits", async () => {
    show([{ machineId: "rtx", queue: queue(), jobs: [] }]);
    await section("Next");
    expect(screen.queryByRole("button", { name: /^(Hands off|End the list|Approve)/ })).not.toBeInTheDocument();
  });

  it("tells what the queue does, and stops it", async () => {
    const list = { id: 1, jobs: [{ job_id: 1, fingerprint: "print-1" }, { job_id: 2, fingerprint: "old" }], approved_at: 1, ends_at: Date.now() + HOUR, ended: null };
    const change = show([{ machineId: "rtx", queue: queue({ list, notes: ["This Machine may fall asleep."] }), jobs: [
      job(9, "now", { state: "RUNNING", started_at: 1, sessionId: "qwen" }), job(1, "a"), job(2, "b"), job(3, "c"),
    ] }]);
    const user = userEvent.setup();
    const ready = within(await section("Next"));
    expect(ready.getByText("In the approved list")).toBeInTheDocument();
    expect(ready.getByText("Changed since you approved the list")).toBeInTheDocument();
    expect(ready.getByText("Not in the approved list")).toBeInTheDocument();
    expect(screen.getByText(/^2 of 2 approved jobs left/)).toBeInTheDocument();
    expect(screen.getByText("This Machine may fall asleep.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Hands off: RTX-PC" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "SET_HANDS_OFF", on: true });
    await waitFor(() => expect(screen.getByRole("button", { name: "End the list: RTX-PC" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "End the list: RTX-PC" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "END_JOB_LIST" });
    await user.click(screen.getByRole("button", { name: "Stop: now" }));
    expect(screen.getByRole("dialog")).toHaveTextContent("The next job of the approved list starts after it");
  });

  it("asks before it stops a running Job", async () => {
    const change = show([{ machineId: "rtx", jobs: [job(1, "now", { state: "RUNNING", started_at: 1, sessionId: "qwen" })] }]);
    const user = userEvent.setup();
    await user.click(within(await section("Now")).getByRole("button", { name: "Stop: now" }));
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
    const held = within(await section("Needs you"));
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

  it("offers retries and a limit only where the Machine keeps to them, and shows them before a list runs", async () => {
    const change = show([
      { machineId: "rtx", queue: queue(), jobs: [
        job(1, "a", { spec: { ...job(1, "a").spec, retries: 2, time_limit_ms: 12 * HOUR } }),
      ] },
      { machineId: "mini", jobs: [] },
    ]);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Approve for tonight on RTX-PC" }, { timeout: 5000 }));
    expect(within(screen.getByRole("form")).getByText("Tried again up to 2 times if it fails. Stopped after 12h.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Not now" }));

    await user.click(screen.getByRole("button", { name: "Add a job" }));
    const form = within(screen.getByRole("form", { name: "Add a job" }));
    await user.type(form.getByLabelText("Command"), "make");
    await user.type(form.getByLabelText("Folder"), "~/work");
    await user.type(form.getByLabelText(/^Tries again if it fails/), "3");
    await user.type(form.getByLabelText(/^Stop it after/), "90m");
    await user.click(form.getByRole("button", { name: "Mac Mini" }));
    expect(form.queryByLabelText(/^Stop it after/)).not.toBeInTheDocument();
    await user.click(form.getByRole("button", { name: "RTX-PC" }));
    await user.click(form.getByRole("button", { name: "Add to the list" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "ADD_JOB", spec: expect.objectContaining({ retries: 3, time_limit_ms: 1.5 * HOUR }) });
  });

  it("draws when each Job would run, and gives no time after one of unknown length", async () => {
    vi.useFakeTimers({ now: new Date(2026, 11, 26, 20, 0), toFake: ["Date"] });
    try {
      show([{ machineId: "rtx", jobs: [job(1, "a", { usual_ms: HOUR }), job(2, "b"), job(3, "c", { usual_ms: HOUR })] }]);
      const next = within(await section("Next"));
      expect(next.getByRole("img", { name: "Plan for RTX-PC: a 20:00 to 21:00, b after 21:00" })).toBeInTheDocument();
      expect(next.getByText("20:00 to 21:00")).toBeInTheDocument();
      expect(next.getAllByText(/^(\d\d:\d\d to|after)/)).toHaveLength(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows how far the running Job is, from its Session", async () => {
    show([{ machineId: "rtx", jobs: [job(1, "now", { state: "RUNNING", started_at: Date.now() - HOUR, sessionId: "qwen" })] }]);
    const running = within(await section("Now"));
    expect(await running.findByRole("img", { name: /% done$/ })).toBeInTheDocument();
    expect(running.getByText("Progress")).toBeInTheDocument();
  });

  it("shows the newest finished Jobs first, and the rest when asked", async () => {
    show([{ machineId: "rtx", jobs: Array.from({ length: 12 }, (_, at) => job(at + 1, `old ${at + 1}`, { state: "DONE", started_at: 1, ended_at: at + 2 })) }]);
    const done = within(await section("Finished"));
    const names = () => done.getAllByRole("rowheader").map((cell) => cell.textContent);
    expect(names()).toHaveLength(10);
    expect(names()[0]).toBe("old 12");
    await userEvent.setup().click(done.getByRole("button", { name: "Show all 12" }));
    expect(names()).toHaveLength(12);
  });

  it("links the runs before this one", async () => {
    const at = Date.now() - 5 * HOUR;
    const run = { started_at: at, ended_at: at + HOUR, exit_code: 3, reason: "It exited with code 3.", sessionId: "first" };
    show([{ machineId: "rtx", jobs: [
      job(1, "again", { runs: [run], retry_at: at + HOUR }),
      job(2, "once", { state: "FAILED", started_at: at, ended_at: at + HOUR, runs: [run] }),
    ] }]);
    const ready = within(await section("Next"));
    await openAll(ready, userEvent.setup());
    const link = ready.getByRole("link", { name: /^Earlier run .*, 1h 0m$/ });
    expect(link).toHaveAttribute("href", "/app/sessions/first");
    expect(within(await section("Finished")).queryByText(/Earlier run/)).not.toBeInTheDocument();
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

it("dates a Job that finished on another day, and counts only the time it ran", () => {
  const now = new Date(2026, 11, 25, 9, 0).getTime();
  expect(clock(new Date(2026, 11, 25, 7, 48).getTime(), now)).toBe("07:48");
  expect(clock(new Date(2026, 11, 24, 17, 48).getTime(), now)).toBe("24 Dec 17:48");
  expect(tookText(job(1, "a", { state: "DONE", started_at: 0, ended_at: 3 * HOUR, paused_ms: HOUR }))).toBe("2h 0m");
});
