import type { ClientRequest } from "../protocol/ClientRequest";
import type { Job } from "../protocol/Job";
import type { JobRun } from "../protocol/JobRun";
import type { JobQueue } from "../protocol/JobQueue";
import type { MachineUse } from "../protocol/MachineUse";
import type { JobSpec } from "../protocol/JobSpec";
import type { JobState } from "../protocol/JobState";

/** One time a Job ran. */
export type JobRunView = Omit<JobRun, "session_id"> & { sessionId?: string };

/** A Job as the app shows it: its Sessions named as the rest of the app names them. */
export type JobView = Omit<Job, "session_id" | "runs"> & { sessionId?: string; runs: JobRunView[] };

/** A queue as the app shows it: the owner's model named as other Sessions are. */
export type QueueView = Omit<JobQueue, "in_use"> & { in_use: (Omit<MachineUse, "model"> & { modelSessionId?: string }) | null };

/** One Machine's Jobs, or why they cannot be read. */
export interface MachineJobs {
  machineId: string;
  jobs: JobView[];
  /** What the Machine starts by itself; null from an older one that starts nothing. */
  queue?: QueueView | null;
  problem?: "OLDER" | "UNREACHABLE";
}

/** What the owner can do to a Machine's Jobs. */
export type JobChange = Extract<
  ClientRequest,
  {
    type: "ADD_JOB" | "CHECK_JOBS" | "START_JOB" | "ACCEPT_JOB" | "MOVE_JOB" | "CANCEL_JOB" | "REMOVE_JOB"
      | "APPROVE_JOB_LIST" | "END_JOB_LIST" | "SET_HANDS_OFF"
      | "PAUSE_JOB" | "RESUME_JOB" | "ANSWER_JOB"
      | "TAKE_MACHINE" | "GIVE_BACK_MACHINE" | "ANSWER_MACHINE_USE" | "SET_MACHINE_USE"
      | "SET_JOB_MESSAGES";
  }
>;

const ACTIVE: JobState[] = ["STARTING", "RUNNING", "FINISHING", "PAUSING", "PAUSED", "RESUMING"];
const FINISHED: JobState[] = ["DONE", "FAILED", "CANCELLED"];

export const isActive = (job: JobView): boolean => ACTIVE.includes(job.state);
export const isFinished = (job: JobView): boolean => FINISHED.includes(job.state);
/** Nothing starts beside it. One that was stopped to go on later makes room. */
export const holdsMachine = (job: JobView): boolean =>
  isActive(job) && (job.state !== "PAUSED" || job.pause?.how === "FREEZE");
export const isWaiting = (job: JobView): boolean => !isActive(job) && !isFinished(job);

const GIB = 1024 ** 3;
const MINUTE = 60_000;
const MOST_RETRIES = 5;
const LONGEST_LIMIT = 30 * 24 * 60 * MINUTE;

/** What the form holds: plain text, until it is a Job. */
export interface JobDraft {
  name: string;
  cwd: string;
  command: string;
  gpu: string;
  inputs: string;
  proof: string;
  retries: string;
  limit: string;
  resume: string;
  checkpoints: string;
  term: boolean;
  ask: boolean;
  after: number[];
}

export const EMPTY_DRAFT: JobDraft = { name: "", cwd: "", command: "", gpu: "", inputs: "", proof: "", retries: "", limit: "", resume: "", checkpoints: "", term: false, ask: false, after: [] };

/** The form filled in from a Job that ran before. */
export function draftOf(spec: JobSpec): JobDraft {
  return {
    name: spec.name,
    cwd: spec.cwd,
    command: spec.command,
    gpu: spec.gpu_memory_bytes === null ? "" : String(Math.round((spec.gpu_memory_bytes / GIB) * 100) / 100),
    inputs: spec.inputs.join(", "),
    proof: spec.proof ?? "",
    retries: spec.retries === undefined ? "" : String(spec.retries),
    limit: spec.time_limit_ms === undefined ? "" : span(spec.time_limit_ms),
    resume: spec.resume ?? "",
    checkpoints: spec.checkpoints ?? "",
    term: spec.stop_with_term ?? false,
    ask: spec.ask_first ?? false,
    after: [],
  };
}

/** `90m`, `12h` or `2d`: the largest unit that says it exactly. */
function span(ms: number): string {
  const minutes = Math.round(ms / MINUTE);
  if (minutes % (24 * 60) === 0) return `${minutes / (24 * 60)}d`;
  return minutes % 60 === 0 ? `${minutes / 60}h` : `${minutes}m`;
}

/** `90m`, `12 h` or `2d` in milliseconds; NaN when it is none of them. */
function parseSpan(text: string): number {
  const [, number, unit] = /^(\d+)\s*(m|min|h|d)$/i.exec(text) ?? [];
  if (!number) return NaN;
  const minutes = { m: 1, h: 60, d: 24 * 60 }[unit[0].toLowerCase()] ?? NaN;
  return Number(number) * minutes * MINUTE;
}

/** What Sentinal may do to this Job by itself, or null for nothing. */
export function limitsText({ retries, time_limit_ms: limit, resume, ask_first: asks }: JobSpec): string | null {
  const said = [
    retries ? `Tried again ${retries === 1 ? "once" : `up to ${retries} times`} if it fails.` : null,
    limit ? `${asks ? "Asks you" : "Stopped"} after ${span(limit)}.` : asks ? "Asks you before it is paused." : null,
    resume ? "Can stop and go on from a checkpoint." : null,
  ].filter(Boolean);
  return said.length > 0 ? said.join(" ") : null;
}

/** The runs before the one a Job shows itself. */
export function earlierRuns(job: JobView): JobRunView[] {
  return isFinished(job) ? job.runs.slice(0, -1) : job.runs;
}

/** The Job a form describes, or what is wrong with it. */
export function specOf(draft: JobDraft): { spec: JobSpec } | { problem: string } {
  const cwd = draft.cwd.trim();
  const gpu = draft.gpu.trim() === "" ? null : Number(draft.gpu.replace(/\s*gb$/i, ""));
  if (!draft.command.trim()) return { problem: "Write the command to run." };
  if (!/^(\/|~\/|~$)/.test(cwd)) return { problem: "Give the folder in full, starting with / or ~/." };
  if (gpu !== null && !(gpu > 0)) return { problem: "Write the GPU memory as a number of GB, or leave it empty." };
  const retries = draft.retries.trim() === "" ? null : Number(draft.retries);
  if (retries !== null && !(Number.isInteger(retries) && retries >= 0 && retries <= MOST_RETRIES)) {
    return { problem: `Try it again 1 to ${MOST_RETRIES} times, or leave it empty.` };
  }
  if (draft.ask && retries) return { problem: "A job that asks you first is not tried again by itself. Leave out one of the two." };
  const limit = draft.limit.trim() === "" ? null : parseSpan(draft.limit.trim());
  if (limit !== null && !(limit >= MINUTE && limit <= LONGEST_LIMIT)) {
    return { problem: "Write the time limit as 90m, 12h or 2d, up to 30d, or leave it empty." };
  }
  const resume = draft.resume.trim();
  const checkpoints = draft.checkpoints.trim();
  if (checkpoints && !resume) return { problem: "Write the command that goes on from a checkpoint too, or leave the folder empty." };
  return {
    spec: {
      name: draft.name.trim() || draft.command.trim().slice(0, 60),
      cwd,
      command: draft.command.trim(),
      inputs: draft.inputs.split(",").map((input) => input.trim()).filter(Boolean),
      after: draft.after,
      gpu_memory_bytes: gpu === null ? null : Math.round(gpu * GIB),
      proof: draft.proof.trim() || null,
      // Left out when unset: the Machine's approvals stand for exactly this.
      ...(retries ? { retries } : {}),
      ...(limit !== null ? { time_limit_ms: limit } : {}),
      ...(resume ? { resume } : {}),
      ...(checkpoints ? { checkpoints } : {}),
      ...(resume && draft.term ? { stop_with_term: true } : {}),
      ...(draft.ask ? { ask_first: true } : {}),
    },
  };
}
