import type { ControlProjectionMessage } from "../../protocol/ControlProjectionMessage";
import type { ControlProjectionSnapshot } from "../../protocol/ControlProjectionSnapshot";
import type { ControlProjectedMachine } from "../../protocol/ControlProjectedMachine";
import type { ProjectedEventFacts } from "../../protocol/ProjectedEventFacts";
import type { ProjectedEventSummary } from "../../protocol/ProjectedEventSummary";
import { exitText } from "../failure";
import type { ProjectedHealth } from "../../protocol/ProjectedHealth";
import type { ProjectedMetrics } from "../../protocol/ProjectedMetrics";
import type { ProjectedSession } from "../../protocol/ProjectedSession";
import type { LiveEvent } from "../adapter";
import type { Machine, MachineStatus, Session, SessionEvent, SessionHealth, SessionMetrics } from "../types";
import { agentActionWord, agentFinishedText, formatEventTime, mergeProgress, sessionDisplayName, sessionElapsedMs } from "../format";
import { compositeId } from "./machine-connections";
import { mapAgentState } from "../agentState";

/** In-memory privacy-minimized dashboard projection. */
export interface ProjectionView {
  controlMachineId: string;
  revision: number;
  machines: Map<string, { machine: Machine; sessions: Session[] }>;
  legacyMachineIds: Set<string>;
}

function duration(milliseconds: number): string {
  const seconds = Math.max(0, Math.floor(milliseconds / 1_000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? `${minutes}m` : `${Math.floor(minutes / 60)}h${minutes % 60}m`;
}

function machineStatus(machine: ControlProjectedMachine): MachineStatus {
  switch (machine.freshness) {
    case "LIVE": return "ONLINE";
    case "STALE": return "ONLINE";
    case "AUTH_EXPIRED": return "AUTH_EXPIRED";
    case "DISCONNECTED": return "DISCONNECTED";
    case "REVOKED": return "REVOKED";
    case "OFFLINE": return "OFFLINE";
  }
}

function mapHealth(health: ProjectedHealth | null): SessionHealth | undefined {
  if (health === null) return undefined;
  return {
    progress: health.progress === null ? undefined : `${Math.round(health.progress)}%`,
    activity: health.activity,
    resources: health.resources,
    stability: health.stability,
    errors: String(health.errors),
    overall: health.overall.replaceAll("_", " "),
  };
}

function eventDetail(facts: ProjectedEventFacts): string {
  switch (facts.category) {
    case "COMMAND_STARTED": return "Command started";
    case "COMMAND_FINISHED": return `${exitText(facts.exit_code, facts.reason)} · ${duration(facts.duration_ms)}`;
    case "PROCESS_STARTED": return "Process started";
    case "PROCESS_EXITED": return facts.exit_code === null ? "Process ended · exit unknown" : `exit ${facts.exit_code}`;
    case "PROGRESS": return `${facts.unit.toLowerCase()} ${facts.current}${facts.total === null ? "" : `/${facts.total}`}`;
    case "WARNING": return "Warning detected";
    case "ERROR": return "Error detected";
    case "RESOURCE_HIGH": return `${facts.resource} ${facts.percent.toFixed(1)}%`;
    case "WAITING": return "Waiting for input";
    case "STALLED": return `quiet for ${duration(facts.silent_for_ms)}`;
    case "CHECKPOINT": return "Checkpoint created";
    case "SERVER_STARTED": return facts.port === null ? "Server started" : `Server started on port ${facts.port}`;
    case "AGENT_ACTIVITY": return agentActionWord(facts.action);
    case "AGENT_TURN_FINISHED": return agentFinishedText(facts.tool_uses);
    case "METRIC_REPORTED": return `${facts.name} ${facts.value}`;
  }
}

function mapEvent(event: ProjectedEventSummary): SessionEvent {
  return [formatEventTime(event.at), event.facts.category, eventDetail(event.facts), event.at];
}

function metricView(metrics: ProjectedMetrics | undefined): SessionMetrics | undefined {
  if (!metrics) return undefined;
  const gb = (bytes: number) => Math.round((bytes / 1024 ** 3) * 10) / 10;
  return {
    cpuPct: Math.round(metrics.cpu_percent * 10) / 10,
    ramGB: gb(metrics.ram_used_bytes),
    ramTotalGB: metrics.ram_total_bytes === null ? undefined : gb(metrics.ram_total_bytes),
    gpuPct: metrics.gpu_percent === null ? undefined : Math.round(metrics.gpu_percent * 10) / 10,
    vramGB: metrics.vram_used_bytes === null ? undefined : gb(metrics.vram_used_bytes),
    vramTotalGB: metrics.vram_total_bytes === null ? undefined : gb(metrics.vram_total_bytes),
  };
}

/** As for notifications: a `sentinal watch` Session's Command always counts, any other from a minute on. */
const LONG_COMMAND_MS = 60_000;
/** Ctrl-C, Ctrl-Z, Ctrl-\\ and a closed pipe: someone ended it. */
const ENDED_BY_A_PERSON = new Set([130, 131, 141, 146, 148]);

/** What the last Command left behind, from its end; undefined when that is no failure to look into. */
function failureOf(facts: ProjectedEventFacts, origin: Session["origin"]): Session["failedCommand"] {
  if (facts.category !== "COMMAND_FINISHED" || facts.exit_code === 0 || ENDED_BY_A_PERSON.has(facts.exit_code)) return undefined;
  if (origin !== "WATCH" && facts.duration_ms < LONG_COMMAND_MS) return undefined;
  return { exitCode: facts.exit_code, ...(facts.reason ? { reason: facts.reason } : {}) };
}

const RUNS_A_COMMAND: ReadonlySet<string> = new Set(["RUNNING", "WAITING", "STALLED"]);

const isCommandEdge = (facts: ProjectedEventFacts) => facts.category === "COMMAND_FINISHED" || facts.category === "COMMAND_STARTED";

function mapSession(
  machineId: string,
  session: ProjectedSession,
  events: ProjectedEventSummary[],
  metrics: ProjectedMetrics[],
  now: number,
  /** From a snapshot, not one changed row: what is absent is really absent. */
  hydrating = false,
): Session {
  const relevantEvents = events
    .filter((event) => event.session_id === session.id)
    .sort((left, right) => left.at - right.at)
    .map(mapEvent);
  const promptEvent = events
    .filter((event) => event.session_id === session.id && event.facts.category === "WAITING")
    .reduce<number | undefined>((latest, event) => Math.max(latest ?? 0, Number(event.id)), undefined);
  const lastCommand = events
    .filter((event) => event.session_id === session.id && isCommandEdge(event.facts))
    .reduce<ProjectedEventSummary | undefined>((latest, event) => (latest && latest.at >= event.at ? latest : event), undefined);
  const failedCommand = lastCommand
    ? failureOf(lastCommand.facts, session.origin)
    // Its Event is no longer kept: Health still says that it failed.
    : hydrating && session.state === "IDLE" && session.origin === "WATCH" && session.health?.overall === "FAILED" ? {} : undefined;
  const latestMetrics = metrics
    .filter((entry) => entry.scope === "SESSION" && entry.session_id === session.id)
    .sort((left, right) => right.at - left.at)[0];
  const codingAgent = session.coding_agent
    ? {
        agent: session.coding_agent.agent,
        working: session.coding_agent.working,
        toolUses: session.coding_agent.tool_uses,
        tokens: session.coding_agent.tokens ?? undefined,
        costUsd: session.coding_agent.cost_usd ?? undefined,
      }
    : undefined;
  return {
    id: compositeId(machineId, session.id),
    machine: machineId,
    name: sessionDisplayName({
      id: session.id,
      title: session.title,
      codingAgent,
      commandLabel: session.current_command_label,
    }),
    state: session.state,
    runningFor: duration(
      sessionElapsedMs(
        {
          state: session.state,
          createdAt: session.created_at,
          updatedAt: session.updated_at,
          finishedAt: session.finished_at,
          processStartedAt: session.process_started_at,
        },
        now,
      ),
    ),
    events: relevantEvents,
    health: mapHealth(session.health),
    progress: session.health?.progress === null || session.health?.progress === undefined
      ? undefined : { current: session.health.progress, total: 100, unit: "%" },
    metrics: metricView(latestMetrics),
    dismissed: session.dismissed_at ? true : undefined,
    ...(promptEvent === undefined ? {} : { promptEventId: promptEvent }),
    ...(failedCommand === undefined ? {} : { failedCommand }),
    commandLabel: session.current_command_label ?? (RUNS_A_COMMAND.has(session.state) ? null : undefined),
    codingAgent,
    agentState: mapAgentState(session.agent_state),
    estimate: session.estimate ?? undefined,
    group: session.group ?? undefined,
    project: session.project_id ?? undefined,
    sandbox: session.sandbox || undefined,
    origin: session.origin,
    capture: session.capture,
    exitCode: session.exit_code,
    continuedFrom: session.continued_from === null
      ? undefined : compositeId(machineId, session.continued_from),
    createdAt: session.created_at,
    updatedAt: session.updated_at,
  };
}

function mapMachine(machine: ControlProjectedMachine, now: number): { machine: Machine; sessions: Session[] } {
  const lastSeen = machine.last_seen === null ? undefined : duration(now - machine.last_seen);
  return {
    machine: {
      id: machine.machine_id,
      name: machine.display_name,
      os: machine.os === "MACOS" ? "macOS" : "Linux",
      // The projection carries no hardware facts; never show the version as hardware.
      hardware: "",
      daemonVersion: machine.daemon_version ?? undefined,
      buildCommit: machine.build_commit ?? undefined,
      instanceConflict: machine.instance_conflict
        ? {
            daemonVersion: machine.instance_conflict.daemon_version ?? undefined,
            buildCommit: machine.instance_conflict.build_commit ?? undefined,
            port: machine.instance_conflict.port ?? undefined,
          }
        : undefined,
      status: machineStatus(machine),
      freshness: machine.freshness,
      lastSeen,
      syncedAt: machine.synced_at ?? undefined,
      capabilities: machine.capabilities,
      credentialStatus: machine.freshness === "AUTH_EXPIRED" ? "EXPIRED" : undefined,
    },
    sessions: machine.sessions.map((session) =>
      mapSession(machine.machine_id, session, machine.events, machine.metrics, now, true)),
  };
}

/** Convert one bounded control snapshot into immutable browser state. */
export function projectionView(snapshot: ControlProjectionSnapshot, now: number): ProjectionView | null {
  if (snapshot.control_machine_id === null || snapshot.control_machine_id === undefined) return null;
  return {
    controlMachineId: snapshot.control_machine_id,
    revision: snapshot.view_revision,
    machines: new Map(snapshot.machines.map((machine) => [machine.machine_id, mapMachine(machine, now)])),
    legacyMachineIds: new Set(snapshot.machines
      .filter((machine) => !machine.projection_available)
      .map((machine) => machine.machine_id)),
  };
}

function replaceSession(sessions: Session[], session: Session): Session[] {
  const index = sessions.findIndex((candidate) => candidate.id === session.id);
  if (index < 0) return [...sessions, session];
  const next = sessions.slice();
  next[index] = {
    ...sessions[index],
    ...session,
    events: sessions[index].events,
    progress: mergeProgress(sessions[index].progress, session.progress, session.health),
  };
  // A question that is over must never be answered as if it were still open.
  if (session.state !== "WAITING") {
    next[index] = { ...next[index], prompt: undefined, promptOptions: undefined, promptEventId: undefined };
  }
  return next;
}

/** Apply one ordered live delta, returning UI events or `null` when a resnapshot is required. */
export function applyProjectionMessage(
  view: ProjectionView,
  message: ControlProjectionMessage,
  now: number,
): LiveEvent[] | null {
  if (message.type === "SNAPSHOT_REQUIRED") return null;
  if (message.to_revision <= view.revision) return [];
  if (message.machine_id === null || message.machine_id === undefined || message.from_revision !== view.revision) {
    return null;
  }
  const current = view.machines.get(message.machine_id);
  if (!current) return null;
  const events: LiveEvent[] = [];
  for (const change of message.changes) {
    if (change.type === "SESSION_UPSERT") {
      const session = mapSession(message.machine_id, change.session, [], [], now);
      current.sessions = replaceSession(current.sessions, session);
      events.push({ type: "SESSION_UPDATED", session });
    } else if (change.type === "SESSION_TOMBSTONE") {
      const removedId = compositeId(message.machine_id as string, change.session_id);
      current.sessions = current.sessions.filter((session) => session.id !== removedId);
      events.push({ type: "SESSIONS_REMOVED", sessionIds: [removedId] });
    } else if (change.type === "EVENT_APPEND") {
      const sessionId = compositeId(message.machine_id, change.event.session_id);
      const event = mapEvent(change.event);
      // A new question: its text is on the owning Machine, not here.
      const question = change.event.facts.category === "WAITING"
        ? { promptEventId: Number(change.event.id), prompt: undefined, promptOptions: undefined } : {};
      // The program's own counts ("epoch 7/40"); the Session row has only Health's percentage.
      const facts = change.event.facts;
      const counted = facts.category === "PROGRESS" && facts.total !== null
        // A unit the dashboard does not know arrives as UNKNOWN: say no unit.
        ? { progress: { current: facts.current, total: facts.total, unit: facts.unit === "UNKNOWN" ? "" : facts.unit.toLowerCase() } } : undefined;
      const origin = current.sessions.find((session) => session.id === sessionId)?.origin;
      const failure = isCommandEdge(facts) ? { failedCommand: failureOf(facts, origin) } : undefined;
      current.sessions = current.sessions.map((session) => session.id === sessionId
        ? { ...session, ...question, ...counted, ...failure, events: [...(session.events ?? []), event] } : session);
      events.push({ type: "EVENT_APPENDED", sessionId, event, ...(counted || failure ? { sessionPatch: { ...counted, ...failure } } : {}) });
    } else if (change.metrics.scope === "SESSION" && change.metrics.session_id !== null) {
      const sessionId = compositeId(message.machine_id, change.metrics.session_id);
      const metrics = metricView(change.metrics);
      current.sessions = current.sessions.map((session) =>
        session.id === sessionId ? { ...session, metrics } : session);
      events.push({ type: "SESSION_METRICS", sessionId, metrics });
    }
  }
  current.machine = { ...current.machine, status: "ONLINE", freshness: "LIVE", syncedAt: now };
  events.push({ type: "MACHINE_UPDATED", machine: current.machine });
  view.revision = message.to_revision;
  return events;
}
