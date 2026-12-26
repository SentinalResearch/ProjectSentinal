import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { about, pauseCost } from "../../../data/jobPause";
import { EMPTY_DRAFT, specOf, type JobView, type MachineJobs, type QueueView } from "../../../data/jobs";
import { resetViewport, setViewport } from "../../../test-viewport";
import { renderAt } from "../phone/harness";
import { JobsPage } from "./JobsPage";

const MIN = 60_000;
const GIB = 1024 ** 3;
const SETTINGS = { recipe_id: null, values: {}, gpu_memory_bytes: null, all_jobs: false };

function job(more: Partial<JobView> = {}): JobView {
  return {
    id: 1, spec: { name: "train", cwd: "~/work", command: "train", inputs: [], after: [], gpu_memory_bytes: null, proof: null },
    state: "RUNNING", reasons: [], notes: [], code: null, needs_accept: false, exit_code: null, added_at: 1, started_at: 1, ended_at: null,
    usual_ms: null, fingerprint: "print", runs: [], list_id: null, retry_at: null, stopping_at: null, sessionId: "qwen",
    pause: null, pause_options: [], question: null, paused_ms: 0, resumed_at: null, resumes: false, ...more,
  };
}

const paused = (how: "NOW" | "FREEZE") => job({ state: "PAUSED", started_at: Date.now() - 90 * MIN, pause: {
  how, asked_at: 1, signalled_at: null, paused_at: Date.now() - 60 * MIN, processes: [], progress: null, wait_until: null,
  checkpoint: { path: "step-1200.pt", saved_at: 1, size_bytes: 1 }, holds_bytes: how === "FREEZE" ? 19 * GIB : null,
} });

function show(jobs: JobView[], more: Partial<QueueView> = {}) {
  const queue: QueueView = { list: null, hands_off: false, notes: [], in_use: null, use_settings: SETTINGS, messages: null, messages_reach: false, ...more };
  const lists: MachineJobs[] = [{ machineId: "rtx", jobs, queue }];
  vi.spyOn(dataAdapter, "getJobs").mockResolvedValue(lists);
  vi.spyOn(dataAdapter, "getRecipes").mockResolvedValue([
    { id: "rtx/coder", sourceId: "coder", name: "Coder", category: "AI", machine: "rtx", machineIds: ["rtx"], template: "llama-server -m {{model}}", params: { model: "q4.gguf" } },
    { id: "mini/other", sourceId: "other", name: "Elsewhere", category: "AI", machine: "mini", machineIds: ["mini"], template: "x", params: {} },
  ]);
  const change = vi.spyOn(dataAdapter, "changeJobs").mockResolvedValue(lists[0]);
  renderAt("/app/jobs", [{ path: "jobs", element: <JobsPage /> }]);
  return change;
}

const region = async (name: string) => within(await screen.findByRole("region", { name }, { timeout: 5000 }));

describe.each([1440, 390])("pausing at %d px", (width) => {
  beforeEach(() => setViewport(width));
  afterEach(() => {
    resetViewport();
    vi.restoreAllMocks();
  });

  it("shows what each way costs before anything is paused", async () => {
    const change = show([job({ pause_options: [
      { how: "AFTER_CHECKPOINT", loses_ms: 0, ready_in_ms: 6 * MIN, keeps_bytes: null },
      { how: "NOW", loses_ms: 25 * MIN, ready_in_ms: null, keeps_bytes: null },
      { how: "FREEZE", loses_ms: 0, ready_in_ms: null, keeps_bytes: 19 * GIB },
    ] })]);
    const user = userEvent.setup();
    const running = await region("Now");
    await user.click(running.getByRole("button", { name: "Pause: train" }));
    expect(change).not.toHaveBeenCalled();
    expect(running.getByText("Frees the GPU. Ready in about 6 min.")).toBeInTheDocument();
    expect(running.getByText("Frees the GPU. Loses 25 min of work.")).toBeInTheDocument();
    expect(running.getByText(/keeps 19 GB of GPU memory, so nothing else starts/)).toBeInTheDocument();
    await user.click(running.getByRole("button", { name: "Freeze: Freeze it" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "PAUSE_JOB", job_id: 1, how: "FREEZE" });
    await waitFor(() => expect(running.queryByRole("button", { name: "Freeze: Freeze it" })).not.toBeInTheDocument());
  });

  it("offers no pause where there is no way to pause", async () => {
    show([job()]);
    expect((await region("Now")).queryByRole("button", { name: /^Pause/ })).not.toBeInTheDocument();
  });

  it("lets a paused Job go on, and starts nothing beside a frozen one", async () => {
    const change = show([paused("FREEZE"), job({ id: 2, spec: { ...job().spec, name: "next" }, state: "QUEUED", started_at: null, sessionId: undefined })]);
    const user = userEvent.setup();
    const section = await region("Paused");
    expect(section.getByText("Paused for").nextSibling).toHaveTextContent("1h 0m");
    expect(section.getByText("Frozen. It keeps 19 GB of GPU memory.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "next" }));
    expect(screen.getByRole("button", { name: "Start: next" })).toBeDisabled();
    await user.click(section.getByRole("button", { name: "Go on: train" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "RESUME_JOB", job_id: 1 });
  });

  it("starts another Job beside one that was stopped to go on later", async () => {
    show([paused("NOW"), job({ id: 2, spec: { ...job().spec, name: "next" }, state: "QUEUED", started_at: null, sessionId: undefined })]);
    expect((await region("Paused")).getByText("Goes on from step-1200.pt.")).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "next" }));
    expect(screen.getByRole("button", { name: "Start: next" })).toBeEnabled();
  });

  it("sends the answer with its question, and asks again before it ends anything", async () => {
    const change = show([job({ state: "PAUSING", question: {
      id: 77, kind: "DOES_NOT_STOP", text: ["It was told to stop and still runs."], answers: ["WAIT", "END"],
    } })]);
    const user = userEvent.setup();
    const question = within(await screen.findByRole("group", { name: "Question about train" }, { timeout: 5000 }));
    expect(screen.getByRole("region", { name: "Needs you" })).toBeInTheDocument();
    await user.click(question.getByRole("button", { name: "End it with force" }));
    expect(change).not.toHaveBeenCalled();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "End it" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "ANSWER_JOB", job_id: 1, question_id: 77, answer: "END" });
    await waitFor(() => expect(question.getByRole("button", { name: "Wait" })).toBeEnabled());
    await user.click(question.getByRole("button", { name: "Wait" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "ANSWER_JOB", job_id: 1, question_id: 77, answer: "WAIT" });
  });

  it("chooses the owner's model, then takes the Machine", async () => {
    const change = show([]);
    const user = userEvent.setup();
    const line = within(await screen.findByRole("group", { name: "Jobs on RTX-PC" }, { timeout: 5000 }));
    await user.click(line.getByRole("button", { name: "Choose your model: RTX-PC" }));
    const form = within(screen.getByRole("form", { name: "Your model on RTX-PC" }));
    await user.click(await form.findByRole("button", { name: "Coder" }));
    expect(form.queryByRole("button", { name: "Elsewhere" })).not.toBeInTheDocument();
    await user.clear(form.getByLabelText("model"));
    await user.type(form.getByLabelText("model"), "q8.gguf");
    await user.type(form.getByLabelText(/^GPU memory it needs/), "14");
    await user.click(form.getByRole("button", { name: "Save" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "SET_MACHINE_USE", settings: {
      recipe_id: "coder", values: { model: "q8.gguf" }, gpu_memory_bytes: 14 * GIB, all_jobs: false,
    } });
    await user.click(await screen.findByRole("button", { name: "I'm using this: RTX-PC" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "TAKE_MACHINE" });
  });

  it("tells who has the Machine, and gives it back", async () => {
    const change = show([], { in_use: {
      state: "YOURS", since: 1, job_id: null, modelSessionId: "model", model_started_at: 1, signalled_at: null, idle_since: null,
      reminded_at: null, wait_until: null, notes: ["Your model has ended."], question: null,
    } });
    const user = userEvent.setup();
    expect(await screen.findByText("Yours. The queue starts nothing.", {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getByText("Your model has ended.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open your model" })).toHaveAttribute("href", "/app/sessions/model");
    await user.click(screen.getByRole("button", { name: "I'm done: RTX-PC" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "GIVE_BACK_MACHINE" });
  });

  it("does not offer it on a Machine with an older release", async () => {
    show([], { use_settings: null });
    await region("Next");
    expect(screen.queryByRole("button", { name: /^I'm using/ })).not.toBeInTheDocument();
  });
});

it("says what is not known, and adds nothing to a Job that cannot resume", () => {
  expect(pauseCost({ how: "NOW", loses_ms: null, ready_in_ms: null, keeps_bytes: null })).toContain("not known");
  expect(pauseCost({ how: "AFTER_CHECKPOINT", loses_ms: 0, ready_in_ms: 0, keeps_bytes: null })).toContain("Ready in less than a minute.");
  expect([about(10_000), about(119 * MIN), about(125 * MIN)]).toEqual(["less than a minute", "119 min", "2 h 5 min"]);
  const draft = { ...EMPTY_DRAFT, command: "train", cwd: "~/work" };
  expect(specOf(draft)).not.toHaveProperty("spec.resume");
  expect(specOf({ ...draft, term: true })).not.toHaveProperty("spec.stop_with_term");
  expect(specOf({ ...draft, checkpoints: "out" })).toHaveProperty("problem");
  expect(specOf({ ...draft, resume: "train --resume", checkpoints: "out", term: true })).toMatchObject({
    spec: { resume: "train --resume", checkpoints: "out", stop_with_term: true },
  });
});
