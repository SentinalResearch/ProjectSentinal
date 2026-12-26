import { exitText } from "./failure";
import type { AgentAction } from "../protocol/AgentAction";
import { estimateShort } from "./estimate";
import type { CodingAgentView, Machine, Session, SessionProgress } from "./types";

// QUESTION: fixtures only carry a project name, never an id, and the prototype's own
// ids ("tim", "maa") don't obviously derive from the names either. See QUESTIONS.md #9 —
// reuse this function anywhere a project id is needed so they stay consistent.
/** Stable id for a project name, used for `/app/projects/:id` links (sidebar + Overview). */
export function slugifyProject(name: string): string {
  return name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)/g, "");
}

/** The single-line "what's happening" fact shown next to a session (row / needs-you card). */
/** Loss as from → to: the watcher's training summary, else the mock's metrics. */
export function lossOf(session: Session): { from?: number; to: number } | undefined {
  const loss = session.training?.loss;
  if (loss !== undefined) return { from: session.training?.firstLoss, to: loss };
  return session.metrics?.loss;
}

/** Compact learning rate, e.g. 0.0002 → "2e-4". */
export function formatLearningRate(rate: number): string {
  return rate >= 0.01 ? String(rate) : rate.toExponential();
}

/** 24-hour HH:mm:ss timestamp for events and logs. */
export function formatEventTime(at: number | Date): string {
  const d = typeof at === "number" ? new Date(at) : at;
  const h = String(d.getHours()).padStart(2, "0");
  const m = String(d.getMinutes()).padStart(2, "0");
  const s = String(d.getSeconds()).padStart(2, "0");
  return `${h}:${m}:${s}`;
}

/**
 * Only a percentage: what Health knows when the program's own counts have not
 * arrived (the control's dashboard carries no more). Never "% 17.5/100".
 */
export function isPercentOnly(progress: Pick<SessionProgress, "total" | "unit">): boolean {
  return progress.unit === "%" && progress.total === 100;
}

/** The program's own count, "epoch 7/40", or nothing when only a percentage is known. */
export function progressCount(progress: SessionProgress): string | undefined {
  return isPercentOnly(progress) ? undefined : `${progress.unit} ${progress.current}/${progress.total}`.trim();
}

/**
 * The progress to keep when an update arrives. A bare percentage never replaces
 * the program's own counts: the dashboard carries only Health's percentage,
 * while the counts come with each progress Event.
 */
export function mergeProgress(
  previous: SessionProgress | undefined,
  next: SessionProgress | undefined,
  health?: Session["health"],
): SessionProgress | undefined {
  // Health that says nothing of progress: a new Command began. Without Health, nothing is known.
  if (!next) return health && health.progress === undefined ? undefined : previous;
  if (previous && isPercentOnly(next) && !isPercentOnly(previous)) return previous;
  return next;
}

/** "epoch 7/40", or "17.5 %" when only a percentage is known. */
export function progressText(progress: SessionProgress): string {
  return progressCount(progress) ?? `${Math.round(progress.current * 10) / 10} %`;
}

export function formatSessionFact(session: Session): string {
  const parts: string[] = [];
  if (session.progress) {
    parts.push(progressText(session.progress));
  }
  // B1: the time left, from counts or history.
  const left = estimateShort(session.estimate);
  if (left) {
    parts.push(left);
  }
  const loss = lossOf(session);
  if (loss) parts.push(`loss ${loss.to}`);
  if (session.result) parts.push(`${session.result.failed} failed · ${session.result.passed} passed`);
  if (session.prompt) parts.push(session.prompt);
  if (session.details) parts.push(session.details);
  return parts.length > 0 ? parts.join(" · ") : "—";
}

export function formatSessionDuration(session: Session): string {
  return session.runningFor ?? session.result?.duration ?? "—";
}

/** "exit 1 · out of GPU memory" for a failed Command, or undefined when only that it failed is known. */
export function failedCommandText({ failedCommand }: Session): string | undefined {
  return failedCommand?.exitCode === undefined ? undefined : exitText(failedCommand.exitCode, failedCommand.reason);
}

/**
 * What a Ctrl-C reaches: the Command running now. A terminal keeps the name of
 * its first Command, so its name is used only when it says the same.
 */
export function interruptTarget(session: Session): string {
  const { commandLabel: label, name } = session;
  if (label === undefined || (label && name.includes(label))) return name;
  return label ?? `the Command in ${name}`;
}

/** A session that belongs in Overview's "Needs you" grid and the sidebar's Overview badge count. */
export function needsAttention(session: Session): boolean {
  if (session.state === "FAILED") return !session.dismissed;
  if (session.failedCommand) return true;
  return session.state === "WAITING" || session.state === "STALLED";
}

export type SessionKind = "training" | "failed" | "waiting" | "stalled" | "server" | "idle";

/**
 * Session Detail's top block is kind-specific (training/failed/waiting/stalled/server/idle)
 * per SentinalSession.dc.html, but the data model has no explicit `kind` field — derive it
 * from which fields are present, same signal the design's own demo data was keyed by.
 */
export function sessionKind(session: Session): SessionKind {
  if (session.state === "FAILED" && session.result) return "failed";
  if (session.state === "WAITING" && session.prompt) return "waiting";
  if (session.state === "STALLED") return "stalled";
  if (session.progress && (session.metrics || session.training)) return "training";
  if (extractPort(session) !== null) return "server";
  return "idle";
}

/** Port a session's command is serving on, if any (`vllm serve ... --port 8000` → "8000"). */
export function extractPort(session: Session): string | null {
  const source = `${session.command ?? ""} ${session.details ?? ""}`;
  const match = /--port[ =](\d+)/.exec(source) ?? /:(\d{2,5})\b/.exec(source) ?? /port (\d{2,5})\b/i.exec(source);
  return match ? match[1] : null;
}

/** Color-square + label-color pair for an event row, keyed by event kind (README: info/warning/error/routine). */
export interface EventColor {
  square: string;
  text: string;
}

const EVENT_COLORS: Record<string, EventColor> = {
  COMMAND_STARTED: { square: "var(--text-1)", text: "var(--text-1)" },
  INPUT_SENT: { square: "var(--text-1)", text: "var(--text-1)" },
  PROGRESS: { square: "var(--line-strong)", text: "var(--text-2)" },
  PROGRESS_UPDATED: { square: "var(--line-strong)", text: "var(--text-2)" },
  CHECKPOINT_CREATED: { square: "var(--accent-fg)", text: "var(--accent-fg)" },
  AGENT_TURN_FINISHED: { square: "var(--accent-fg)", text: "var(--accent-fg)" },
  RESOURCE_HIGH: { square: "var(--s-waiting)", text: "var(--s-waiting-fg)" },
  WARNING: { square: "var(--s-waiting)", text: "var(--s-waiting-fg)" },
  WARNING_DETECTED: { square: "var(--s-waiting)", text: "var(--s-waiting-fg)" },
  INPUT_REQUESTED: { square: "var(--s-waiting)", text: "var(--s-waiting-fg)" },
  STALL_SUSPECTED: { square: "var(--s-waiting)", text: "var(--s-waiting-fg)" },
  POSSIBLY_STALLED: { square: "var(--s-waiting)", text: "var(--s-waiting-fg)" },
  COMMAND_FAILED: { square: "var(--s-attention)", text: "var(--s-attention-fg)" },
  ERROR: { square: "var(--s-attention)", text: "var(--s-attention-fg)" },
  ERROR_DETECTED: { square: "var(--s-attention)", text: "var(--s-attention-fg)" },
  COMMAND_INTERRUPTED: { square: "var(--s-interrupted)", text: "var(--s-interrupted-fg)" },
  INTERRUPTED: { square: "var(--s-interrupted)", text: "var(--s-interrupted-fg)" },
};

const DEFAULT_EVENT_COLOR: EventColor = { square: "var(--line-strong)", text: "var(--text-2)" };

const CODING_AGENT_NAMES: Record<CodingAgentView["agent"], string> = {
  CLAUDE: "Claude Code",
  CODEX: "Codex",
  AIDER: "aider",
  GEMINI: "Gemini CLI",
  VIBE: "Mistral Vibe",
  ANTIGRAVITY: "Antigravity",
};

/** "Claude Code", "Codex", … (6.1). */
export function codingAgentName(agent: CodingAgentView["agent"]): string {
  return CODING_AGENT_NAMES[agent];
}

/**
 * Display name for a Session: its title, else the agent name plus the project
 * folder ("Claude Code · sentinal") when a coding agent runs in it, else
 * "Session N" (P5). The control's dashboard projection carries no paths, so
 * there an agent Session is "Claude Code · Session N" (X20). An untitled
 * shell Session is named after the Command running in it (Q12).
 */
export function sessionDisplayName(session: {
  id: string | number;
  name?: string;
  title?: string | null;
  cwd?: string;
  codingAgent?: CodingAgentView;
  commandLabel?: string | null;
}): string {
  if (session.title) return session.title;
  if (session.codingAgent) {
    const folder = session.cwd?.split("/").filter(Boolean).pop();
    const agent = codingAgentName(session.codingAgent.agent);
    return `${agent} · ${folder ?? `Session ${session.id}`}`;
  }
  if (session.commandLabel) return session.commandLabel;
  return `Session ${session.id}`;
}

const AGENT_ACTION_WORDS: Record<AgentAction, string> = {
  RAN_COMMAND: "ran",
  RAN_TESTS: "ran tests",
  EDITED_FILE: "edited",
  READ_FILE: "read",
  SEARCHED: "searched",
  USED_TOOL: "used a tool",
};

/** What an agent's tool call did, in a few words. */
export function agentActionWord(action: AgentAction): string {
  return AGENT_ACTION_WORDS[action];
}

/** "agent finished · 4 tool calls" */
export function agentFinishedText(toolUses: number): string {
  return `agent finished · ${toolUses} tool call${toolUses === 1 ? "" : "s"}`;
}

/** "12 tool calls · 120k tokens · $1.25", from what the agent printed. */
export function agentUsageText(view: CodingAgentView): string {
  const parts = [`${view.toolUses} tool call${view.toolUses === 1 ? "" : "s"}`];
  if (view.tokens !== undefined) {
    parts.push(`${view.tokens >= 1000 ? `${Math.round(view.tokens / 100) / 10}k` : view.tokens} tokens`);
  }
  if (view.costUsd !== undefined) parts.push(`$${view.costUsd.toFixed(2)}`);
  return parts.join(" · ");
}

const EVENT_LABELS: Record<string, string> = {
  COMMAND_STARTED: "Command started",
  COMMAND_FINISHED: "Command finished",
  PROCESS_STARTED: "Process started",
  PROCESS_EXITED: "Process exited",
  PROGRESS: "Progress",
  PROGRESS_UPDATED: "Progress",
  WARNING: "Warning",
  WARNING_DETECTED: "Warning",
  ERROR: "Error",
  ERROR_DETECTED: "Error",
  RESOURCE_HIGH: "Resource high",
  WAITING_FOR_INPUT: "Waiting for input",
  // The control dashboard's names for the same Events.
  WAITING: "Waiting for input",
  CHECKPOINT: "Checkpoint saved",
  POSSIBLY_STALLED: "Possibly stalled",
  CHECKPOINT_CREATED: "Checkpoint saved",
  SERVER_STARTED: "Server started",
  AGENT_ACTIVITY: "Agent activity",
  AGENT_TURN_FINISHED: "Agent turn finished",
  METRIC_REPORTED: "Metric",
};

/** An Event kind in words: `CHECKPOINT_CREATED` → "Checkpoint saved"; unknown kinds in sentence case. */
export function eventKindLabel(kind: string): string {
  const known = EVENT_LABELS[kind];
  if (known) return known;
  const words = kind.toLowerCase().replace(/_/g, " ").trim();
  return words.length === 0 ? "Event" : words[0].toUpperCase() + words.slice(1);
}

/** See SentinalSession.dc.html's `evColor` map — routine events fall back to the neutral pair. */
export function eventColor(kind: string): EventColor {
  return EVENT_COLORS[kind] ?? DEFAULT_EVENT_COLOR;
}

/** `HEALTHY`/`WAITING`/etc. → the `--s-*` token slug used for the health card's fill and accents. */
export function healthColorSlug(overall: string): string {
  const upper = overall.toUpperCase();
  if (upper === "HEALTHY") return "running";
  if (upper === "WAITING") return "waiting";
  if (upper === "WARNING") return "waiting";
  if (upper === "FAILED") return "failed";
  if (upper.includes("STALL")) return "stalled";
  if (upper === "INTERRUPTED") return "interrupted";
  return "idle";
}

/** The most recent CHECKPOINT_CREATED event's path, if any — used in the interrupted notice and Ctrl-C consequence. */
export function lastCheckpointPath(session: Session): string | null {
  const events = session.events ?? [];
  for (let i = events.length - 1; i >= 0; i -= 1) {
    const [, kind, detail] = events[i];
    if (kind === "CHECKPOINT_CREATED") return detail;
  }
  return null;
}

/**
 * The Ctrl-C confirm dialog's consequence sentence — kind-aware, mirroring
 * SentinalSession.dc.html's per-session `cons` copy without hardcoding its
 * literal demo strings. Shared by Session Detail and Split View.
 */
export function confirmConsequence(session: Session, machineName: string): string {
  const target = interruptTarget(session);
  // Another Command than the terminal is named after: say where it runs.
  if (target !== session.name) return `Stops ${target}${session.commandLabel ? ` in ${session.name}` : ""} on ${machineName}.`;
  const kind = sessionKind(session);
  if (kind === "training" && session.progress) {
    const checkpoint = lastCheckpointPath(session);
    const base = `Stops ${session.command ?? session.name} on ${machineName}${
      session.runningFor ? ` after ${session.runningFor}` : ""
    } at ${progressText(session.progress)}.`;
    return checkpoint ? `${base} Last checkpoint ${checkpoint}.` : base;
  }
  if (kind === "server") {
    const port = extractPort(session);
    return `Stops the server${port ? ` on :${port}` : ""} on ${machineName}. Requests in flight will fail.`;
  }
  if (kind === "waiting") {
    return `Cancels ${session.command ?? session.name} on ${machineName} at the prompt.`;
  }
  if (kind === "stalled") {
    const [duration] = (session.details ?? "").split(", ");
    return `Stops ${session.name} on ${machineName}.${duration ? ` It has produced ${duration}.` : ""}`;
  }
  return `Sends SIGINT to ${session.name} on ${machineName}.`;
}

/** One-line summary under a Machine's name: its hardware, else its Sentinal version, else its OS. */
export function machineSummary(machine: Pick<Machine, "hardware" | "daemonVersion" | "buildCommit" | "os">): string {
  if (machine.hardware) return machine.hardware;
  if (machine.daemonVersion) {
    return `Sentinal ${machine.daemonVersion}${machine.buildCommit ? ` (${machine.buildCommit})` : ""}`;
  }
  return machine.os;
}

/** States in which a Session has stopped for good (the daemon's `SessionState::is_finished`). */
export const FINISHED_STATES: ReadonlySet<string> = new Set(["COMPLETED", "FAILED", "INTERRUPTED"]);

/**
 * How long a Session ran: until now while it is live, and until it finished
 * once it has stopped, so an ended Session's duration does not keep growing.
 * `finishedAt` falls back to `updatedAt`, which a finished Session last
 * changed when it reached its final state.
 */
export function sessionElapsedMs(
  session: {
    state: string;
    createdAt: number;
    updatedAt: number;
    finishedAt?: number | null;
    /** An adopted process's real start, before Sentinal saw it. */
    processStartedAt?: number | null;
  },
  now: number,
): number {
  const end = FINISHED_STATES.has(session.state) ? (session.finishedAt ?? session.updatedAt) : now;
  return Math.max(0, end - (session.processStartedAt ?? session.createdAt));
}
