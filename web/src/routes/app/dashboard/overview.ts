import { canAnswer } from "../../../data/actions";
import { agentPercent, reporterName } from "../../../data/agentState";
import { finishClock } from "../../../data/estimate";
import { extractPort, FINISHED_STATES, needsAttention } from "../../../data/format";
import { isDelayed, machineStatusLabel } from "../../../data/machine-status";
import type { Machine, MachineMetricSample, Session } from "../../../data/types";

/** How the dashboard names a Machine's connection. */
export const STATUS_WORD: Record<Machine["status"], string> = {
  ONLINE: "Online",
  OFFLINE: "Offline",
  DISCONNECTED: "Disconnected",
  AUTH_EXPIRED: "Authentication expired",
  REVOKED: "Revoked",
};

function needRank(session: Session): number {
  if (session.state === "WAITING") return canAnswer(session) ? 0 : 1;
  return session.state === "FAILED" || session.failedCommand ? 2 : 3;
}

/** What needs you: questions you can answer here, other questions, failures, stalls; newest first within each. */
export function orderNeeds(sessions: Session[]): Session[] {
  return sessions
    .filter(needsAttention)
    .sort((left, right) => needRank(left) - needRank(right) || (right.updatedAt ?? 0) - (left.updatedAt ?? 0));
}

export interface SessionParts {
  needs: Session[];
  running: Session[];
  idle: Session[];
  /** Live Sessions that do not need you, grouped ones included. */
  fine: number;
}

/** Each live Session in one part of the page. Grouped ones show in their run's card, finished ones under Done. */
export function splitSessions(sessions: Session[]): SessionParts {
  const calm = sessions.filter((session) => !needsAttention(session) && !FINISHED_STATES.has(session.state));
  const alone = calm.filter((session) => !session.group);
  const isIdle = (session: Session) => session.state === "IDLE" || session.state === "CREATED";
  return {
    needs: orderNeeds(sessions),
    running: alone.filter((session) => !isIdle(session)),
    idle: alone.filter(isIdle),
    fine: calm.length,
  };
}

/** The page's title: the heavy words, then the light ones. */
export function headline(needs: number, fine: number): [string, string] {
  const rest = fine === 0 ? "" : `${fine} ${fine === 1 ? "is" : "are"} fine`;
  if (needs > 0) return [`${needs} need${needs === 1 ? "s" : ""} you`, rest];
  return ["All quiet", rest || "no sessions"];
}

export interface RunningRow {
  percent: number | null;
  /** Where the percent comes from: counted by the program, read off the screen, or the agent's own word. */
  kind: "measured" | "guess" | "reported";
  /** Shown instead of dots when there is no progress. */
  words: string;
  /** The right-hand column. */
  end: string;
  /** The dots, said aloud. */
  label: string;
}

export function runningRow(session: Session, machine: Machine | undefined, now: number): RunningRow {
  const plain = { percent: null, kind: "measured" as const, label: "" };
  const where = machine?.name ?? session.machine;
  if (session.state === "DISCONNECTED" || (machine && machine.status !== "ONLINE")) {
    const status = machine && machine.status !== "ONLINE" ? STATUS_WORD[machine.status].toLowerCase() : "out of reach";
    return { ...plain, words: `${where} is ${status}`, end: machine?.lastSeen ? `seen ${machine.lastSeen} ago` : "" };
  }
  const { progress, agentState } = session;
  if (progress && progress.total > 0) {
    const percent = Math.min(100, Math.round((progress.current / progress.total) * 100));
    if (progress.inferred) {
      return { percent, kind: "guess", words: "", end: `≈ ${percent} %`, label: `about ${percent} % done (Sentinal thinks, read off the screen)` };
    }
    const clock = finishClock(session.estimate, now);
    return { percent, kind: "measured", words: "", end: clock ? `ends ${clock}` : `${percent} %`, label: `${percent} % done` };
  }
  const reported = agentState?.status === "WORKING" ? agentPercent(agentState) : undefined;
  if (reported !== undefined) {
    const who = reporterName(session.codingAgent);
    const label = `step ${agentState?.step} of ${agentState?.steps} (${who} says, not measured)`;
    return { percent: reported, kind: "reported", words: "", end: `${who} says ${agentState?.step}/${agentState?.steps}`, label };
  }
  const port = extractPort(session);
  return { ...plain, words: port ? `Port ${port}` : (session.command ?? session.cwd ?? where), end: session.runningFor ?? "" };
}

/** A Machine's one line and how full its memory is; no number when there is nothing recent to draw. */
export function machineFact(machine: Machine, load: MachineMetricSample | undefined, now: number): { percent: number | null; text: string } {
  if (machine.status !== "ONLINE") {
    return { percent: null, text: `${STATUS_WORD[machine.status]} · ${machine.lastSeen ? `last seen ${machine.lastSeen} ago` : "not seen yet"}` };
  }
  if (isDelayed(machine)) return { percent: null, text: machineStatusLabel(machine, now) };
  const whole = (value: number) => `${Math.round(value)} %`;
  if (load?.vramPct !== undefined) {
    return { percent: load.vramPct, text: [`GPU memory ${whole(load.vramPct)}`, load.gpuPct !== undefined && `GPU ${whole(load.gpuPct)}`].filter(Boolean).join(", ") };
  }
  if (load?.ramPct !== undefined) return { percent: load.ramPct, text: `Memory ${whole(load.ramPct)}, CPU ${whole(load.cpuPct)}` };
  return { percent: null, text: load ? `CPU ${whole(load.cpuPct)}` : "Online" };
}

/** Dots to fill for a percent: a start always shows one, and only 100 % fills the last. */
export function cells(percent: number, total: number): number {
  if (percent <= 0) return 0;
  if (percent >= 100) return total;
  return Math.min(total - 1, Math.max(1, Math.round((percent / 100) * total)));
}
