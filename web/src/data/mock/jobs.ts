import type { JobSpec } from "../../protocol/JobSpec";
import type { PauseHow } from "../../protocol/PauseHow";
import { holdsMachine, isActive, isFinished, isWaiting, type JobChange, type JobView, type MachineJobs, type QueueView } from "../jobs";
import { delay, store } from "./store";

const HOUR = 3_600_000;
const GIB = 1024 ** 3;

function job(id: number, spec: Partial<JobSpec> & { name: string; command: string }, more: Partial<JobView>): JobView {
  return {
    id,
    spec: { cwd: "~/work/qwen", inputs: [], after: [], gpu_memory_bytes: null, proof: null, ...spec },
    state: "QUEUED",
    reasons: [],
    notes: [],
    code: { commit: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678", dirty: false },
    needs_accept: false,
    exit_code: null,
    added_at: Date.now() - 5 * HOUR,
    started_at: null,
    ended_at: null,
    usual_ms: null,
    fingerprint: `demo-${id}`,
    runs: [],
    list_id: null,
    retry_at: null,
    stopping_at: null,
    pause: null,
    pause_options: [],
    question: null,
    paused_ms: 0,
    resumed_at: null,
    resumes: false,
    ...more,
  };
}

const lists: Record<string, JobView[]> = {
  rtx: [
    job(3, { name: "qwen-base", command: "python train.py --config base.yaml", resume: "python train.py --config base.yaml --resume latest", checkpoints: "out/base" }, {
      state: "RUNNING", sessionId: "qwen", started_at: Date.now() - 2 * HOUR, usual_ms: 6 * HOUR,
      pause_options: [
        { how: "AFTER_CHECKPOINT", loses_ms: 0, ready_in_ms: 0.1 * HOUR, keeps_bytes: null },
        { how: "NOW", loses_ms: 0.4 * HOUR, ready_in_ms: null, keeps_bytes: null },
        { how: "FREEZE", loses_ms: 0, ready_in_ms: null, keeps_bytes: 19 * GIB },
      ],
    }),
    job(4, { name: "eval-base", command: "python eval.py --suite full", after: [3] }, {
      reasons: ['Waits for "qwen-base".'], usual_ms: 0.7 * HOUR,
    }),
    job(5, { name: "qwen-lora-r32", command: "python train.py --config lora-r32.yaml", gpu_memory_bytes: 20 * GIB, proof: "out/r32/model.safetensors", retries: 2, time_limit_ms: 12 * HOUR }, {
      reasons: ["Needs 20 GB of GPU memory. 5 GB is free; python (PID 41822) holds 19 GB."],
    }),
    job(6, { name: "qwen-lora-r64", command: "python train.py --config lora-r64.yaml", inputs: ["configs/lora-r64.yaml"] }, {
      state: "BLOCKED", reasons: ["Input not found: configs/lora-r64.yaml"],
    }),
    job(2, { name: "tokenize", command: "make tokens", proof: "data/tokens.bin" }, {
      state: "DONE", exit_code: 0, started_at: Date.now() - 4 * HOUR, ended_at: Date.now() - 3.4 * HOUR,
      runs: [
        { started_at: Date.now() - 4.8 * HOUR, ended_at: Date.now() - 4.1 * HOUR, exit_code: 137, reason: "It exited with code 137." },
        { started_at: Date.now() - 4 * HOUR, ended_at: Date.now() - 3.4 * HOUR, exit_code: 0, reason: null },
      ],
    }),
    job(1, { name: "tokenize", command: "make tokens", proof: "data/tokens.bin" }, {
      state: "FAILED", exit_code: 2, reasons: ["It exited with code 2."], started_at: Date.now() - 5 * HOUR, ended_at: Date.now() - 4.9 * HOUR,
    }),
  ],
  mini: [],
};

const queues: Record<string, QueueView> = {};
const queueOf = (machineId: string): QueueView =>
  (queues[machineId] ??= {
    list: null, hands_off: false, notes: [], in_use: null,
    use_settings: { recipe_id: null, values: {}, gpu_memory_bytes: null, all_jobs: false },
    messages: { evening: 21 * 60, morning: 8 * 60, remind_after: 120 },
    messages_reach: true,
  });

let nextId = 7;

function pause(job: JobView, how: PauseHow) {
  const now = Date.now();
  Object.assign(job, { state: "PAUSED", pause_options: [], pause: {
    how, asked_at: now, signalled_at: now, paused_at: now, processes: [], progress: null, wait_until: null,
    checkpoint: { path: "step-1200.pt", saved_at: now, size_bytes: 2 * GIB }, holds_bytes: how === "FREEZE" ? 19 * GIB : null,
  } });
}

function goOn(job: JobView) {
  job.paused_ms += Date.now() - (job.pause?.paused_at ?? Date.now());
  Object.assign(job, { state: "RUNNING", pause: null });
}

export async function mockJobs(): Promise<MachineJobs[]> {
  return delay(
    store.machines
      .filter((machine) => machine.status === "ONLINE")
      .map((machine) => ({ machineId: machine.id, jobs: structuredClone(lists[machine.id] ?? []), queue: structuredClone(queueOf(machine.id)) })),
  );
}

/** The demo's queue: it moves Jobs around, but runs nothing. */
export async function mockChangeJobs(machineId: string, change: JobChange): Promise<MachineJobs> {
  await delay(undefined);
  const jobs = (lists[machineId] ??= []);
  const at = "job_id" in change ? jobs.findIndex((entry) => entry.id === change.job_id) : -1;
  const found = jobs[at];
  if ("job_id" in change && !found) throw new Error(`there is no Job ${change.job_id} on this Machine`);
  const queue = queueOf(machineId);
  if (change.type === "APPROVE_JOB_LIST") {
    queue.list = { id: (queue.list?.id ?? 0) + 1, jobs: change.jobs, approved_at: Date.now(), ends_at: change.ends_at, ended: null };
  } else if (change.type === "END_JOB_LIST") {
    if (queue.list) queue.list.ended = { at: Date.now(), reason: "STOPPED" };
  } else if (change.type === "SET_HANDS_OFF") {
    queue.hands_off = change.on;
  } else if (change.type === "SET_MACHINE_USE") {
    queue.use_settings = change.settings;
  } else if (change.type === "SET_JOB_MESSAGES") {
    queue.messages = change.messages;
  } else if (change.type === "TAKE_MACHINE") {
    const running = jobs.find((entry) => entry.state === "RUNNING");
    if (running) pause(running, "AFTER_CHECKPOINT");
    queue.in_use = {
      state: "YOURS", since: Date.now(), job_id: running?.id ?? null, model_started_at: null, signalled_at: null, idle_since: null,
      reminded_at: null, wait_until: null, notes: [], question: null,
    };
  } else if (change.type === "GIVE_BACK_MACHINE") {
    const paused = jobs.find((entry) => entry.id === queue.in_use?.job_id && entry.state === "PAUSED");
    if (paused) goOn(paused);
    queue.in_use = null;
  } else if (change.type === "PAUSE_JOB") {
    pause(found, change.how);
  } else if (change.type === "RESUME_JOB") {
    if (jobs.some((entry) => entry !== found && holdsMachine(entry))) throw new Error("Another Job is still running. One Job runs at a time.");
    goOn(found);
  } else if (change.type === "ADD_JOB") {
    jobs.push(job(nextId++, change.spec, { code: null, added_at: Date.now() }));
  } else if (change.type === "START_JOB") {
    if (jobs.some(holdsMachine)) throw new Error("Another Job is still running. One Job runs at a time.");
    Object.assign(found, { state: "RUNNING", sessionId: "shell", reasons: [], started_at: Date.now() });
  } else if (change.type === "ACCEPT_JOB") {
    Object.assign(found, { state: "QUEUED", reasons: [], needs_accept: false });
  } else if (change.type === "CANCEL_JOB") {
    Object.assign(found, { state: "CANCELLED", reasons: [], ended_at: Date.now() });
  } else if (change.type === "REMOVE_JOB") {
    jobs.splice(at, 1);
  } else if (change.type === "MOVE_JOB") {
    jobs.splice(at, 1);
    const place = jobs.findIndex((entry) => entry.id === change.before);
    jobs.splice(place < 0 ? jobs.length : place, 0, found);
  }
  const rank = (entry: JobView) => (isActive(entry) ? 0 : isWaiting(entry) ? 1 : 2);
  jobs.sort((a, b) => rank(a) - rank(b) || (isFinished(a) ? (b.ended_at ?? 0) - (a.ended_at ?? 0) : 0));
  return structuredClone({ machineId, jobs, queue });
}
