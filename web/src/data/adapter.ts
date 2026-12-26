import type { LinkFailureCode } from "../protocol/LinkFailureCode";
import type { PairingCode } from "../protocol/PairingCode";
import type { PairingCodeStatus } from "../protocol/PairingCodeStatus";
import type { RegistryMachine } from "../protocol/RegistryMachine";
import type { ChatEntry } from "../protocol/ChatEntry";
import type { Completion } from "../protocol/Completion";
import type { JobChange, MachineJobs } from "./jobs";
import type { LocalModel } from "../protocol/LocalModel";
import type { LocalModelChange } from "./localModel";
import type { SearchQuery, SearchResults } from "./search";
import type {
  AuthState,
  HistoryResults,
  JournalNotification,
  Machine,
  NotificationRuleSet,
  NotificationRules,
  Recipe,
  Session,
  SessionEvent,
} from "./types";

export interface HistoryFilters {
  sessionId?: string;
  machine?: string;
  project?: string;
  result?: "ok" | "failed" | "running";
  query?: string;
}

export interface CreateSessionOptions {
  /** The Machine to start the shell on; the control when omitted. */
  machineId?: string;
  shell?: string;
  cwd?: string;
  title?: string;
  cols?: number;
  rows?: number;
}

export interface OutputReplayResult {
  warning?: string;
  bytesRead: number;
  truncated?: boolean;
}

export interface OutputReplayOptions {
  maxBytes?: number;
}

export interface TerminalRoute {
  websocketUrl: string;
  localSessionId: number;
  machineId: string;
}

export type LiveEvent =
  | { type: "DATA_RESET"; machines: Machine[]; sessions: Session[] }
  | { type: "SESSION_UPDATED"; session: Session }
  | { type: "SESSIONS_REMOVED"; sessionIds: string[] }
  | { type: "COMMAND_UPDATED"; sessionId: string; command: string | undefined }
  | { type: "SESSION_METRICS"; sessionId: string; metrics: Session["metrics"] }
  | { type: "EVENT_APPENDED"; sessionId: string; event: SessionEvent; sessionPatch?: Partial<Session> }
  | { type: "MACHINE_UPDATED"; machine: Machine }
  | { type: "NOTIFICATION"; notification: JournalNotification }
  /** The browser lost the control, or has it again. `heardAt`: when it was last heard. */
  | { type: "CONNECTION"; live: boolean; heardAt: number }
  /** An agent Session's conversation, from its own file (AC2). */
  | { type: "CHAT"; sessionId: string; linked: boolean; fromStart: boolean; entries: ChatEntry[] };

/** An agent Session's conversation as its owning Machine keeps it (AC2). */
export interface AgentChat {
  /** A conversation file is linked; without one there is only the terminal. */
  linked: boolean;
  entries: ChatEntry[];
}

/** A refused registry request, carrying the daemon's stable failure code. */
export class RegistryError extends Error {
  constructor(
    readonly code: LinkFailureCode,
    message: string,
  ) {
    super(message);
    this.name = "RegistryError";
  }
}

export class NotImplemented extends Error {
  constructor(method: string) {
    super(`${method} is not implemented by the real data adapter yet`);
    this.name = "NotImplemented";
  }
}

/**
 * The single seam between UI components and data. `src/data/mock` implements this
 * against `fixtures.json`; `src/data/api` implements the Milestone 1 daemon
 * real HTTP/WebSocket API. Select which one loads via `VITE_DATA=mock|api`.
 */
export interface DataAdapter {
  getMachines(): Promise<Machine[]>;
  getSessions(): Promise<Session[]>;
  createSession(options?: CreateSessionOptions): Promise<Session>;
  /**
   * Start a new shell in a finished Session, which keeps its text. A Machine
   * on an older Sentinal answers with a new Session continued from it.
   */
  resumeSession(sessionId: string): Promise<Session>;
  replayOutput(
    sessionId: string,
    onChunk: (chunk: Uint8Array) => void,
    options?: OutputReplayOptions,
  ): Promise<OutputReplayResult>;
  getRecipes(): Promise<Recipe[]>;
  getHistory(filters?: HistoryFilters): Promise<HistoryResults>;
  /** Hide a finished Session (and its earlier generations) on every device. */
  dismissSession(sessionId: string): Promise<void>;
  /** Show a hidden Session again. */
  restoreSession(sessionId: string): Promise<void>;
  /** Permanently erase a finished Session (and its earlier generations). */
  deleteSession(sessionId: string): Promise<void>;
  /** Let search read a FULL Session's saved output, or stop (5.S). */
  setOutputSearch(sessionId: string, enabled: boolean): Promise<void>;
  /** Answer "Was this right?" for a failure; saved only on its own Machine (6.6). */
  rateFailure(commandId: string, right: boolean): Promise<void>;
  /** Completions for the line typed in a Session, from its own Machine (5.A). */
  complete(sessionId: string, prefix: string, limit?: number): Promise<Completion[]>;
  /** Search every Machine (or `query.machine` only) and merge the hits best first (5.S). */
  search(query: SearchQuery): Promise<SearchResults>;

  /** Resolve a browser composite Session ID to its owning Machine route. */
  resolveTerminal(sessionId: string): TerminalRoute;

  /**
   * Fetch this Session fresh from its owning worker and merge the result in
   * — for fields the control projection omits (e.g. cwd), so a reduced-capture
   * Session's detail view still gets them without an attach. Best-effort: a
   * no-op if the Machine isn't currently live/authoritative.
   */
  refreshSessionDetail(sessionId: string): Promise<void>;

  /** Subscribe to live updates (epoch ticks, event appends, state transitions). Returns an unsubscribe function. */
  subscribe(listener: (event: LiveEvent) => void): () => void;

  sendInput(sessionId: string, data: string): Promise<void>;

  /**
   * Choose `option` (0-based) of the menu in the question Event `eventId`
   * (T3.4). The daemon moves the selector from where it is now and presses
   * Enter, or refuses when the question on screen changed.
   */
  answerPrompt(sessionId: string, eventId: number, option: number): Promise<void>;

  /** The conversation an agent Session's own file holds (AC2); not linked when unknown. */
  getChat(sessionId: string): Promise<AgentChat>;
  sendSignal(sessionId: string, signal: "SIGINT" | "KILL"): Promise<void>;

  runRecipe(recipeId: string, params: Record<string, string>, machineId: string): Promise<{ sessionId: string }>;
  saveRecipe(machineId: string, recipe: Recipe): Promise<void>;

  /** The Jobs of every Machine that is online (J2). */
  getJobs(): Promise<MachineJobs[]>;
  /** Change one Machine's Jobs; the answer is its list afterwards. Refusals say why. */
  changeJobs(machineId: string, change: JobChange): Promise<MachineJobs>;

  /** One Machine's local model, after `change` when there is one. Refusals say why. */
  localModel(machineId: string, change?: LocalModelChange): Promise<LocalModel>;

  /**
   * The control Machine's registry. Throws `RegistryError` with code
   * `NOT_CONTROL` when the daemon is not a control Machine.
   */
  registry: {
    list(): Promise<RegistryMachine[]>;
    /** One-time code; the code is returned only here and must stay in memory. */
    createCode(): Promise<PairingCode>;
    codeStatus(codeId: string): Promise<PairingCodeStatus>;
    cancelCode(codeId: string): Promise<void>;
    rename(machineId: string, displayName: string): Promise<RegistryMachine>;
    revoke(machineId: string): Promise<void>;
    /** Delete a revoked Machine from the control's list; refused for any other. */
    remove(machineId: string): Promise<void>;
  };

  /**
   * AI agent tokens on the control (6.0). Owner only. The token in
   * `create`'s result is shown once and never stored by the client.
   */
  agents: {
    list(): Promise<import("../protocol/AgentInfo").AgentInfo[]>;
    create(
      name: string,
      level: import("../protocol/AgentLevel").AgentLevel,
    ): Promise<import("../protocol/CreatedAgent").CreatedAgent>;
    revoke(id: string): Promise<void>;
    /** What one agent has done, attributed "via name (level N)" (6.0). */
    activity(id: string): Promise<import("../protocol/AgentActivity").AgentActivity>;
  };

  auth: {
    getState(): Promise<AuthState>;
    login(password: string): Promise<AuthState>;
    setup(bootstrapToken: string, password: string): Promise<AuthState>;
    changePassword(current: string, next: string): Promise<void>;
    logout(): Promise<void>;
    /** End every browser, app and `sentinal login` sign-in, this one included. */
    logoutEverywhere(): Promise<void>;
    /** Apps (iPhone, Mac) signed in as the owner, newest first. */
    devices(): Promise<import("../protocol/DeviceSignIn").DeviceSignIn[]>;
    /** End one app's sign-in. */
    revokeDevice(id: string): Promise<void>;
  };

  /** Machine view facts, asked only of the owning Machine. */
  machineInsights: {
    details(machineId: string): Promise<import("./types").MachineInsight>;
    metrics(machineId: string, range: import("./types").MetricRangeKey): Promise<import("./types").MachineMetricSample[]>;
  };

  /** Settings → Diagnostics: fresh measurements, never cached. */
  diagnostics: {
    /** This browser to the Machine, through the control for a worker. */
    ping(machineId: string, samples?: number): Promise<import("./types").PingResult>;
    /** The control to a worker, with the Tailscale path between them. */
    controlPing(machineId: string): Promise<import("./types").ControlPingResult>;
  };

  /** Settings → Diagnostics health page (4.H): what the control has measured. */
  health: {
    summary(range: import("../protocol/HealthRange").HealthRange): Promise<import("../protocol/HealthSummary").HealthSummary>;
    incidents(range: import("../protocol/HealthRange").HealthRange): Promise<import("../protocol/HealthIncidents").HealthIncidents>;
    /** Same-origin download link for the shareable report, or undefined without a control. */
    reportUrl(
      range: import("../protocol/HealthRange").HealthRange,
      names: import("../protocol/ReportNames").ReportNames,
    ): string | undefined;
  };

  notifications: {
    getRules(): Promise<NotificationRules>;
    setRule(sessionId: string, rules: NotificationRuleSet): Promise<void>;
    getJournal(): Promise<JournalNotification[]>;
    getStatus(): Promise<import("./types").NotificationDeliveryStatus[]>;
  };
}
