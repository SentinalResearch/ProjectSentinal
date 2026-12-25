import type { ClientRequest } from "../protocol/ClientRequest";
import type { Job } from "../protocol/Job";
import type { JobSpec } from "../protocol/JobSpec";
import type { JobState } from "../protocol/JobState";

/** A Job as the app shows it: its Session named as the rest of the app names it. */
export type JobView = Omit<Job, "session_id"> & { sessionId?: string };

/** One Machine's Jobs, or why they cannot be read. */
export interface MachineJobs {
  machineId: string;
  jobs: JobView[];
  problem?: "OLDER" | "UNREACHABLE";
}

/** What the owner can do to a Machine's Jobs. */
export type JobChange = Extract<
  ClientRequest,
  { type: "ADD_JOB" | "CHECK_JOBS" | "START_JOB" | "ACCEPT_JOB" | "MOVE_JOB" | "CANCEL_JOB" | "REMOVE_JOB" }
>;

const ACTIVE: JobState[] = ["STARTING", "RUNNING", "FINISHING"];
const FINISHED: JobState[] = ["DONE", "FAILED", "CANCELLED"];

export const isActive = (job: JobView): boolean => ACTIVE.includes(job.state);
export const isFinished = (job: JobView): boolean => FINISHED.includes(job.state);
export const isWaiting = (job: JobView): boolean => !isActive(job) && !isFinished(job);

const GIB = 1024 ** 3;

/** What the form holds: plain text, until it is a Job. */
export interface JobDraft {
  name: string;
  cwd: string;
  command: string;
  gpu: string;
  inputs: string;
  proof: string;
  after: number[];
}

export const EMPTY_DRAFT: JobDraft = { name: "", cwd: "", command: "", gpu: "", inputs: "", proof: "", after: [] };

/** The form filled in from a Job that ran before. */
export function draftOf(spec: JobSpec): JobDraft {
  return {
    name: spec.name,
    cwd: spec.cwd,
    command: spec.command,
    gpu: spec.gpu_memory_bytes === null ? "" : String(Math.round((spec.gpu_memory_bytes / GIB) * 100) / 100),
    inputs: spec.inputs.join(", "),
    proof: spec.proof ?? "",
    after: [],
  };
}

/** The Job a form describes, or what is wrong with it. */
export function specOf(draft: JobDraft): { spec: JobSpec } | { problem: string } {
  const cwd = draft.cwd.trim();
  const gpu = draft.gpu.trim() === "" ? null : Number(draft.gpu.replace(/\s*gb$/i, ""));
  if (!draft.command.trim()) return { problem: "Write the command to run." };
  if (!/^(\/|~\/|~$)/.test(cwd)) return { problem: "Give the folder in full, starting with / or ~/." };
  if (gpu !== null && !(gpu > 0)) return { problem: "Write the GPU memory as a number of GB, or leave it empty." };
  return {
    spec: {
      name: draft.name.trim() || draft.command.trim().slice(0, 60),
      cwd,
      command: draft.command.trim(),
      inputs: draft.inputs.split(",").map((input) => input.trim()).filter(Boolean),
      after: draft.after,
      gpu_memory_bytes: gpu === null ? null : Math.round(gpu * GIB),
      proof: draft.proof.trim() || null,
    },
  };
}
