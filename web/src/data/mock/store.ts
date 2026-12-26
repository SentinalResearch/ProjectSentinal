import type { PairingCodeStatus } from "../../protocol/PairingCodeStatus";
import type { RegistryMachine } from "../../protocol/RegistryMachine";
import raw from "./fixtures.json";
import { config } from "../config";
import type {
  AuthState,
  HistoryEntry,
  JournalNotification,
  Machine,
  NotificationRules,
  Recipe,
  Session,
  SessionEvent,
} from "../types";

export function delay<T>(value: T, minMs = 300, maxMs = 800): Promise<T> {
  if (import.meta.env.MODE === "test") return Promise.resolve(value);
  const ms = minMs + Math.random() * (maxMs - minMs);
  return new Promise((resolve) => setTimeout(() => resolve(value), ms));
}

interface Fixtures {
  machines: Machine[];
  sessions: (Omit<Session, "events"> & { events?: [string, string, string][] })[];
  history: { ok: boolean | null; command: string; duration: string }[];
  recipes: Recipe[];
  notifications: string[];
}

const fixtures = raw as unknown as Fixtures;

/**
 * Demo of the intelligence layer (design L4): what a local model might have
 * read off the stalled run's screen, marked as guesses.
 */
const MOCK_GUESSES: Record<string, Pick<Session, "summary" | "events">> = {
  compression: {
    summary: { text: "Compressing shard 14 of 40; no output for 6 minutes, disk is busy.", inferred: true },
    events: [
      ["13:20", "COMMAND_STARTED", "python compress.py --shards 40"],
      ["13:52", "PROGRESS", "shard 14/40", undefined, true],
      ["14:07", "WARNING", "disk write slow, 3 MB/s", undefined, true],
    ],
  },
};

/**
 * The three intelligence examples (design B3), in the demo only so tests keep
 * their fixed fixtures: progress read off an adopted run's log, a failure
 * explained with a suggested command, and an agent asking to run a risky one.
 */
const DEMO_GUESSES: Record<string, Partial<Session>> = {
  "adopted-train": {
    progress: { current: 4300, total: 12000, unit: "step", inferred: true },
    summary: { text: "Loss falling (0.412 → 0.401); last checkpoint step 4000; about 2 h 40 m left.", inferred: true },
    events: [
      ["09:10", "PROCESS_STARTED", "python train.py --resume"],
      ["12:05", "CHECKPOINT_CREATED", "out/run7/step_4000.pt", undefined, true],
      ["12:21", "PROGRESS", "step 4300/12000", undefined, true],
    ],
  },
  pytest: {
    summary: { text: "All 3 failures need atom_map, which was renamed in the last commit.", inferred: true },
    suggestions: [
      { command: "pytest tests/test_match.py -x", why: "re-runs only the failing file, stops at the first failure", inferred: true },
      { command: "git log -1 --stat", why: "shows the commit that renamed atom_map", inferred: true },
    ],
  },
};

const DEMO_AGENT: Session = {
  id: "claude-web",
  machine: "mini",
  name: "claude · website",
  command: "claude",
  cwd: "~/code/website",
  project: "website",
  state: "WAITING",
  runningFor: "6m",
  prompt: "Bash(rm -rf dist && pnpm build) Do you want to proceed?",
  promptOptions: [
    { label: "Yes", keys: "1" },
    { label: "Yes, and don't ask again for rm commands", keys: "2" },
    { label: "No, tell Claude what to do differently", keys: "3" },
  ],
  codingAgent: { agent: "CLAUDE", working: false, toolUses: 14 },
  origin: "UI",
  capture: "FULL",
  updatedAt: Date.now(),
};

/** An agent reporting itself with `sentinal agent-state` (6.4), in a sandbox. */
const DEMO_REPORTING_AGENT: Session = {
  id: "codex-api",
  machine: "rtx",
  name: "codex · service-api",
  command: "codex",
  cwd: "~/.local/share/sentinal/sandbox/42",
  project: "service-api",
  state: "RUNNING",
  runningFor: "18m",
  codingAgent: { agent: "CODEX", working: true, toolUses: 31 },
  agentState: {
    status: "BLOCKED",
    detail: "needs the staging API key to run the metrics test",
    task: "metrics endpoint",
    step: 5,
    steps: 7,
    taskStartedAt: Date.now() - 18 * 60_000,
    reportedAt: Date.now(),
  },
  sandbox: true,
  origin: "WATCH",
  capture: "FULL",
  updatedAt: Date.now(),
};

/** An agent reporting steps and an ETA (6.5), beside Sentinal's own pace. */
const DEMO_PROGRESS_AGENT: Session = {
  id: "claude-core",
  machine: "mini",
  name: "claude · core",
  command: "claude",
  cwd: "~/code/core",
  project: "core",
  state: "RUNNING",
  runningFor: "4m",
  codingAgent: { agent: "CLAUDE", working: true, toolUses: 22 },
  agentState: {
    status: "WORKING",
    detail: "editing the fixtures",
    task: "migrate tests",
    step: 3,
    steps: 8,
    etaSecs: 720,
    estimatedLeftSecs: 900,
    taskStartedAt: Date.now() - 4 * 60_000,
    reportedAt: Date.now(),
  },
  origin: "UI",
  capture: "FULL",
  updatedAt: Date.now(),
};

function cloneSessions(): Session[] {
  const demo = import.meta.env.MODE !== "test";
  const sessions: Session[] = fixtures.sessions.map((s) => ({
    ...structuredClone(s),
    events: s.events ? (structuredClone(s.events) as SessionEvent[]) : undefined,
    ...(MOCK_GUESSES[s.id] ? structuredClone(MOCK_GUESSES[s.id]) : {}),
    ...(demo && DEMO_GUESSES[s.id] ? structuredClone(DEMO_GUESSES[s.id]) : {}),
  }));
  return demo ? [...sessions, structuredClone(DEMO_AGENT), structuredClone(DEMO_REPORTING_AGENT), structuredClone(DEMO_PROGRESS_AGENT)] : sessions;
}

// QUESTION: fixtures.json's `history` array only carries {ok, command, duration} —
// no machine/project/sessionId, so the History screen's Machine/Project filter chips
// would have nothing to filter by. SentinalHistory.dc.html's own working prototype
// (not just the static fixture) has a richer 6-row demo dataset that enriches exactly
// these commands with machine/project/id — mirrored here rather than inventing new
// values, plus daysAgo taken from that same prototype's `dateMax` bucket data. See
// QUESTIONS.md.
const HISTORY_ENRICHMENT: Record<string, { machine: string; project?: string; sessionId?: string; daysAgo: number }> =
  {
    "cargo build": { machine: "mbp", daysAgo: 3 }, // config.cargoBuildMachine assumption: MacBook
    "pytest tests/": { machine: "rtx", project: "MentalAnimAItion", sessionId: "pytest", daysAgo: 0 },
    "python benchmark.py": { machine: "rtx", project: "TIM", daysAgo: 1 },
    "python train.py": { machine: "rtx", project: "TIM", sessionId: "qwen", daysAgo: 0 },
  };

/** Example explanations (6.6), in the daemon's own shape. */
const MOCK_FAILURES: Record<string, Pick<HistoryEntry, "exitCode" | "failure">> = {
  "pytest tests/": {
    exitCode: 1,
    failure: { reason: "TEST_FAILED", source: "RULE", proof: "FAILED tests/test_match.py::test_pair - AssertionError: assert 3 == 4" },
  },
};

const DAYS_AGO_TO_DATE_LABEL = ["Today", "Yesterday", "3 days ago"];

function dateLabelForDaysAgo(daysAgo: number): string {
  return DAYS_AGO_TO_DATE_LABEL[daysAgo] ?? config.historyRelativeDates[daysAgo % config.historyRelativeDates.length];
}

// The prototype's demo dataset also surfaces each *live* RUNNING/WAITING session's
// current command as a history row (not just completed commands) — vllm and npm
// aren't in fixtures.json's history array, so add them the same way.
const LIVE_SESSION_HISTORY_ROWS: { sessionId: string; project?: string }[] = [
  { sessionId: "vllm" },
  { sessionId: "npm" },
];

function buildHistory(): HistoryEntry[] {
  const fromFixtures = fixtures.history.map((h, i): HistoryEntry => {
    const enrichment = HISTORY_ENRICHMENT[h.command];
    const daysAgo = enrichment?.daysAgo ?? i;
    return {
      id: `h${i}`,
      ok: h.ok,
      command: h.command,
      duration: h.duration,
      ...MOCK_FAILURES[h.command],
      machine: enrichment?.machine,
      project: enrichment?.project,
      sessionId: enrichment?.sessionId,
      daysAgo,
      date: dateLabelForDaysAgo(daysAgo),
    };
  });

  const fromLiveSessions = LIVE_SESSION_HISTORY_ROWS.flatMap(({ sessionId, project }): HistoryEntry[] => {
    const session = fixtures.sessions.find((s) => s.id === sessionId);
    if (!session?.command) return [];
    return [
      {
        id: `h-live-${sessionId}`,
        ok: null,
        command: session.command,
        duration: session.state === "WAITING" ? "waiting" : "running",
        machine: session.machine,
        project: project ?? session.project,
        sessionId,
        daysAgo: 0,
        date: dateLabelForDaysAgo(0),
      },
    ];
  });

  return [...fromFixtures, ...fromLiveSessions];
}

export const store = {
  machines: structuredClone(fixtures.machines) as Machine[],
  sessions: cloneSessions(),
  history: buildHistory(),
  recipes: structuredClone(fixtures.recipes) as Recipe[],
  journal: fixtures.notifications.map((text, i): JournalNotification => ({ id: `n${i}`, text })),
  notificationRules: {} as NotificationRules,
  registry: fixtures.machines.map(
    (m, i): RegistryMachine => ({
      machine_id: m.id,
      display_name: m.name,
      role: i === 1 ? "CONTROL" : "WORKER",
      status: m.status === "ONLINE" ? "ONLINE" : "OFFLINE",
      last_seen: Date.now() - (m.status === "ONLINE" ? 5_000 : 14 * 60_000),
      endpoint: i === 1 ? null : { address: `100.64.0.${10 + i}`, port: 7420, dns_name: null },
      os: m.os === "Linux" ? "LINUX" : "MACOS",
      daemon_version: "0.0.1",
      capabilities: ["SESSIONS", "EVENTS", "METRICS", "ADOPT"],
      credential:
        i === 1
          ? null
          : { link_id: `lk_mock${i}`, created_at: Date.now() - 86_400_000, expires_at: Date.now() + 80 * 86_400_000, last_used_at: null },
    }),
  ),
  pairingCodes: [] as PairingCodeStatus[],
  auth: {
    status: "signedOut",
    attempts: 0,
    lockUntil: null,
  } as AuthState,
};

/** Fixture-backed state that may be replaced by the user-testing harness. */
export type MockStoreSnapshot = Pick<
  typeof store,
  "machines" | "sessions" | "history" | "recipes" | "journal" | "notificationRules" | "registry"
>;

/** Return an isolated copy of the current fixture-backed product state. */
export function snapshotStore(): MockStoreSnapshot {
  return structuredClone({
    machines: store.machines,
    sessions: store.sessions,
    history: store.history,
    recipes: store.recipes,
    journal: store.journal,
    notificationRules: store.notificationRules,
    registry: store.registry,
  });
}

/** Replace simulated product state while preserving the facilitator's auth state. */
export function replaceStore(snapshot: MockStoreSnapshot): void {
  const next = structuredClone(snapshot);
  store.machines = next.machines;
  store.sessions = next.sessions;
  store.history = next.history;
  store.recipes = next.recipes;
  store.journal = next.journal;
  store.notificationRules = next.notificationRules;
  store.registry = next.registry;
  emit({
    type: "DATA_RESET",
    machines: structuredClone(store.machines),
    sessions: structuredClone(store.sessions),
  });
}

type Listener = (event: import("../adapter").LiveEvent) => void;
const listeners = new Set<Listener>();

export function subscribe(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function emit(event: import("../adapter").LiveEvent) {
  for (const listener of listeners) listener(event);
}

export function findSession(id: string): Session {
  const session = store.sessions.find((s) => s.id === id);
  if (!session) throw new Error(`unknown session '${id}'`);
  return session;
}

export function updateSession(id: string, patch: Partial<Session>) {
  const session = findSession(id);
  Object.assign(session, patch);
  emit({ type: "SESSION_UPDATED", session });
}

export function appendEvent(id: string, event: SessionEvent) {
  const session = findSession(id);
  session.events = [...(session.events ?? []), event];
  emit({ type: "EVENT_APPENDED", sessionId: id, event });
}
