import type { JobSpec } from "../../protocol/JobSpec";
import type { JobQueue } from "../../protocol/JobQueue";
import { isActive, isFinished, isWaiting, type JobChange, type JobView, type MachineJobs } from "../jobs";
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
    ...more,
  };
}

const lists: Record<string, JobView[]> = {
  rtx: [
    job(3, { name: "qwen-base", command: "python train.py --config base.yaml" }, {
      state: "RUNNING", sessionId: "qwen", started_at: Date.now() - 2 * HOUR, usual_ms: 6 * HOUR,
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

const queues: Record<string, JobQueue> = {};
const queueOf = (machineId: string): JobQueue => (queues[machineId] ??= { list: null, hands_off: false, notes: [] });

let nextId = 7;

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
  } else if (change.type === "ADD_JOB") {
    jobs.push(job(nextId++, change.spec, { code: null, added_at: Date.now() }));
  } else if (change.type === "START_JOB") {
    if (jobs.some(isActive)) throw new Error("Another Job is still running. One Job runs at a time.");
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
