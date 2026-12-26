import { mockHealth } from "./health";
import { config } from "../config";
import { RegistryError, type DataAdapter, type HistoryFilters, type LiveEvent } from "../adapter";
import { previewTemplate } from "../recipeTemplate";
import type { AuthState, NotificationRuleSet, Session } from "../types";
import { mockInsight, mockMetrics } from "./insights";
import { acquireLiveUpdates, resolvePrompt } from "./live";
import { mockChangeJobs, mockJobs } from "./jobs";
import { mockLocalModel } from "./localModel";
import { mockComplete, mockSearch } from "./search";
import { delay, emit, findSession, store, subscribe as subscribeStore, updateSession, appendEvent } from "./store";

/**
 * Demo convenience (`.env.demo` sets VITE_DEMO_AUTO_SIGN_IN=true): the mock
 * starts signed in, so testing the UI needs no machine token or password.
 * Mock data only; a real daemon's sign-in is never bypassed. After signing
 * out, the demo password is DEMO_PASSWORD.
 */
export const DEMO_PASSWORD = "demo-password-123";
const autoSignIn = import.meta.env.VITE_DEMO_AUTO_SIGN_IN === "true";

let passwordHash: string | null = autoSignIn ? DEMO_PASSWORD : null;
/** Sample apps signed in as the owner (Settings → Account). */
let mockDevices: import("../../protocol/DeviceSignIn").DeviceSignIn[] = [
  {
    id: "3f9a1c2b7d4e5f60",
    name: "Owner's iPhone",
    created_at: Date.now() - 12 * 24 * 60 * 60 * 1000,
    last_active_at: Date.now() - 2 * 60 * 60 * 1000,
    expires_at: Date.now() + 30 * 24 * 60 * 60 * 1000,
  },
];
store.auth.status = autoSignIn ? "signedIn" : "setup";

const CONNECT_DELAY_MS = 5000;

/** Mock only: one agent so Settings → Agents is not empty in the demo. */
const mockAgents: import("../../protocol/AgentInfo").AgentInfo[] = [
  { id: "agt_3f9c1a2b4d5e6f70", name: "claude", level: "OBSERVE", created_at: Date.now() - 3 * 86_400_000, last_used_at: Date.now() - 12 * 60_000 },
];

function nowTime(): string {
  const now = new Date();
  return `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
}


export const mockAdapter: DataAdapter = {
  async getMachines() {
    return delay(store.machines.map((m) => ({ ...m })));
  },

  async getSessions() {
    return delay(store.sessions.map((s) => ({ ...s })));
  },

  async createSession(options = {}) {
    await delay(undefined);
    const machine = store.machines.find(
      (entry) => entry.status === "ONLINE" && (options.machineId === undefined || entry.id === options.machineId),
    );
    if (!machine) throw new Error("cannot create session: no online machine");
    const id = `session-${Date.now()}`;
    const session: Session = {
      id,
      machine: machine.id,
      name: options.title ?? "New session",
      cwd: options.cwd,
      shell: options.shell,
      state: "CREATED",
      origin: "UI",
      capture: "FULL",
      runningFor: "0s",
      events: [[nowTime(), "SESSION_CREATED", "terminal session created"]],
    };
    store.sessions.push(session);
    updateSession(id, { state: "CREATED" });
    return { ...session };
  },

  async resumeSession(sessionId) {
    await delay(undefined);
    updateSession(sessionId, {
      state: "IDLE",
      exitCode: null,
      command: undefined,
      health: undefined,
      dismissed: undefined,
      updatedAt: Date.now(),
    });
    return { ...findSession(sessionId) };
  },

  async replayOutput() {
    return { bytesRead: 0 };
  },

  resolveTerminal() {
    throw new Error("mock Sessions do not have daemon terminal routes");
  },

  async refreshSessionDetail() {
    // Mock Sessions already carry every field (including cwd) from fixtures.json.
  },

  async getRecipes() {
    return delay(store.recipes.map((r) => ({ ...r })));
  },

  async getHistory(filters?: HistoryFilters) {
    let entries = store.history;
    if (filters?.sessionId) entries = entries.filter((h) => h.sessionId === filters.sessionId);
    if (filters?.machine) entries = entries.filter((h) => h.machine === filters.machine);
    if (filters?.project) entries = entries.filter((h) => h.project === filters.project);
    if (filters?.result === "ok") entries = entries.filter((h) => h.ok === true);
    if (filters?.result === "failed") entries = entries.filter((h) => h.ok === false);
    if (filters?.result === "running") entries = entries.filter((h) => h.ok === null);
    if (filters?.query) {
      const q = filters.query.toLowerCase();
      entries = entries.filter((h) => h.command.toLowerCase().includes(q));
    }
    return delay(entries.map((e) => ({ ...e })));
  },

  async dismissSession(sessionId: string) {
    await delay(undefined, 50, 120);
    updateSession(sessionId, { dismissed: true });
  },

  async restoreSession(sessionId: string) {
    await delay(undefined, 50, 120);
    updateSession(sessionId, { dismissed: false });
  },

  async deleteSession(sessionId: string) {
    await delay(undefined, 50, 120);
    store.sessions = store.sessions.filter((session) => session.id !== sessionId);
    emit({ type: "SESSIONS_REMOVED", sessionIds: [sessionId] });
  },

  async setOutputSearch(sessionId: string, enabled: boolean) {
    await delay(undefined, 50, 120);
    updateSession(sessionId, { outputSearch: enabled });
  },

  async rateFailure() {
    await delay(undefined, 50, 120);
  },

  async complete(_sessionId: string, prefix: string, limit?: number) {
    return delay(mockComplete(prefix, limit));
  },

  async search(query) {
    return delay(mockSearch(query));
  },

  subscribe(listener: (event: LiveEvent) => void) {
    const releaseTicks = acquireLiveUpdates();
    const unsubscribeStore = subscribeStore(listener);
    return () => {
      unsubscribeStore();
      releaseTicks();
    };
  },

  async getChat() {
    return { linked: false, entries: [] };
  },

  async answerPrompt(sessionId: string, _eventId: number, option: number) {
    const choice = findSession(sessionId)?.promptOptions?.[option];
    if (!choice) throw new Error("option is not in the menu");
    await mockAdapter.sendInput(sessionId, choice.keys);
  },

  async sendInput(sessionId: string, data: string) {
    await delay(undefined, 100, 250);
    const session = findSession(sessionId);
    const trimmed = data.trim().toLowerCase();
    if (session.state === "WAITING" && (trimmed === "y" || trimmed === "n")) {
      resolvePrompt(sessionId, trimmed);
    }
  },

  async sendSignal(sessionId: string, signal: "SIGINT" | "KILL") {
    await delay(undefined, 200, 500);
    updateSession(sessionId, { state: "INTERRUPTED", prompt: undefined });
    appendEvent(sessionId, [nowTime(), "COMMAND_INTERRUPTED", signal === "SIGINT" ? "Ctrl-C sent" : "killed"]);
  },

  async runRecipe(recipeId: string, params: Record<string, string>, machineId: string) {
    await delay(undefined, 300, 600);
    const recipe = store.recipes.find((r) => r.id === recipeId);
    if (!recipe) throw new Error(`unknown recipe '${recipeId}'`);
    const command = previewTemplate(recipe.template, params);
    const id = `${recipeId}-${Date.now()}`;
    const session: Session = {
      id,
      machine: machineId,
      name: recipe.name,
      command,
      state: "CREATED",
      runningFor: "0s",
      events: [[nowTime(), "COMMAND_STARTED", command]],
    };
    store.sessions.push(session);
    updateSession(id, { state: "CREATED" });
    setTimeout(() => updateSession(id, { state: "RUNNING" }), 1200);
    return { sessionId: id };
  },

  getJobs: mockJobs,
  localModel: mockLocalModel,
  changeJobs: mockChangeJobs,

  async saveRecipe(machineId: string, recipe: import("../types").Recipe) {
    await delay(undefined, 100, 200);
    const stored = { ...recipe, machine: machineId, machineIds: [machineId] };
    const index = store.recipes.findIndex((item) => item.id === recipe.id);
    if (index >= 0) store.recipes[index] = stored;
    else store.recipes.push(stored);
  },

  registry: {
    async list() {
      return delay(structuredClone(store.registry));
    },

    async createCode() {
      await delay(undefined, 200, 400);
      const symbols = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
      const raw = Array.from({ length: 10 }, () => symbols[Math.floor(Math.random() * 32)]).join("");
      const code_id = `pc_mock${Date.now()}`;
      const expires_at = Date.now() + 10 * 60_000;
      store.pairingCodes.push({ code_id, state: "WAITING", expires_at, machine_id: null });
      // Mock only: pretend a worker typed the code a few seconds later.
      setTimeout(() => {
        const pending = store.pairingCodes.find((entry) => entry.code_id === code_id);
        if (!pending || pending.state !== "WAITING") return;
        const machine_id = `01MOCK${Date.now().toString(36).toUpperCase().padStart(20, "0")}`.slice(0, 26);
        pending.state = "CONNECTED";
        pending.machine_id = machine_id;
        store.registry.push({
          machine_id,
          display_name: "New worker",
          role: "WORKER",
          status: "ONLINE",
          last_seen: Date.now(),
          endpoint: { address: "100.64.0.42", port: 7420, dns_name: null },
          os: "LINUX",
          daemon_version: "0.0.1",
          capabilities: ["SESSIONS", "EVENTS", "METRICS", "ADOPT"],
          credential: { link_id: `lk_${code_id}`, created_at: Date.now(), expires_at: Date.now() + 90 * 86_400_000, last_used_at: Date.now() },
        });
        const machine = { id: machine_id, name: "New worker", os: "Linux" as const, hardware: "Connected worker", status: "ONLINE" as const };
        store.machines.push(machine);
        emit({ type: "MACHINE_UPDATED", machine });
      }, CONNECT_DELAY_MS);
      return {
        code_id,
        code: `${raw.slice(0, 5)}-${raw.slice(5)}`,
        expires_at,
        connect_command: "sentinal connect https://sentinal-control.example.ts.net",
      };
    },

    async codeStatus(codeId: string) {
      const entry = store.pairingCodes.find((code) => code.code_id === codeId);
      if (!entry) throw new RegistryError("NOT_FOUND", "unknown pairing code");
      if (entry.state === "WAITING" && Date.now() >= entry.expires_at) entry.state = "EXPIRED";
      return delay({ ...entry }, 50, 100);
    },

    async cancelCode(codeId: string) {
      const entry = store.pairingCodes.find((code) => code.code_id === codeId && code.state === "WAITING");
      if (!entry) throw new RegistryError("NOT_FOUND", "no outstanding pairing code with that ID");
      entry.state = "CANCELLED";
    },

    async rename(machineId: string, displayName: string) {
      await delay(undefined, 150, 300);
      const name = displayName.trim();
      if (!name || name.length > 64) throw new RegistryError("INVALID_REQUEST", "display_name must be 1 to 64 characters");
      const entry = store.registry.find((machine) => machine.machine_id === machineId);
      if (!entry) throw new RegistryError("NOT_FOUND", "unknown Machine");
      entry.display_name = name;
      return structuredClone(entry);
    },

    async revoke(machineId: string) {
      await delay(undefined, 150, 300);
      const entry = store.registry.find((machine) => machine.machine_id === machineId);
      if (!entry) throw new RegistryError("NOT_FOUND", "unknown Machine");
      if (entry.role === "CONTROL") throw new RegistryError("INVALID_REQUEST", "the control Machine cannot be revoked");
      entry.status = "REVOKED";
      entry.credential = null;
      entry.endpoint = null;
    },

    async remove(machineId: string) {
      await delay(undefined, 150, 300);
      const index = store.registry.findIndex((machine) => machine.machine_id === machineId);
      if (index < 0) throw new RegistryError("NOT_FOUND", "unknown Machine");
      if (store.registry[index].status !== "REVOKED") {
        throw new RegistryError("INVALID_REQUEST", "revoke this Machine before deleting it");
      }
      store.registry.splice(index, 1);
    },
  },

  agents: {
    async list() {
      return delay(structuredClone(mockAgents));
    },
    async activity(id) {
      const agent = mockAgents.find((candidate) => candidate.id === id);
      if (!agent) throw new RegistryError("NOT_FOUND", "no agent with that ID");
      const at = Date.now();
      return delay({
        agent: structuredClone(agent),
        via: `via ${agent.name} (level ${["OBSERVE", "ANNOTATE", "SUGGEST"].indexOf(agent.level)})`,
        total_calls: 2,
        calls: [
          { at: at - 60_000, tool: "updates", outcome: "ALLOWED" as const },
          { at: at - 120_000, tool: "snapshot", outcome: "ALLOWED" as const },
        ],
      });
    },
    async create(name, level) {
      await delay(undefined, 150, 300);
      if (mockAgents.some((agent) => agent.name === name)) throw new RegistryError("INVALID_REQUEST", `an agent named '${name}' already exists`);
      if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$/.test(name)) {
        throw new RegistryError("INVALID_REQUEST", "agent name may contain only letters, digits, '.', '_' and '-'");
      }
      const hex = (n: number) => Array.from({ length: n }, () => Math.floor(Math.random() * 16).toString(16)).join("");
      const agent = { id: `agt_${hex(16)}`, name, level, created_at: Date.now() };
      mockAgents.unshift(agent);
      return { agent: structuredClone(agent), token: `sat_${agent.id}_${hex(64)}` };
    },
    async revoke(id) {
      await delay(undefined, 100, 200);
      const index = mockAgents.findIndex((agent) => agent.id === id);
      if (index < 0) throw new RegistryError("NOT_FOUND", "no agent with that ID");
      mockAgents.splice(index, 1);
    },
  },

  auth: {
    async getState() {
      return delay({ ...store.auth });
    },

    async login(password: string): Promise<AuthState> {
      await delay(undefined, 400, 800);
      if (store.auth.status === "locked" && store.auth.lockUntil !== null) {
        if (Date.now() < store.auth.lockUntil) {
          return { ...store.auth };
        }
        store.auth = { status: "signedOut", attempts: 0, lockUntil: null };
      }
      if (password === passwordHash) {
        store.auth = { status: "signedIn", attempts: 0, lockUntil: null };
        return { ...store.auth };
      }
      const attempts = store.auth.attempts + 1;
      if (attempts >= config.loginMaxAttempts) {
        store.auth = { status: "locked", attempts, lockUntil: Date.now() + config.loginLockMs };
      } else {
        store.auth = { status: "wrong", attempts, lockUntil: null };
      }
      return { ...store.auth };
    },

    async setup(_bootstrapToken: string, password: string): Promise<AuthState> {
      await delay(undefined, 400, 800);
      if (password.length < config.setupMinPasswordLength) {
        throw new Error(`password must be at least ${config.setupMinPasswordLength} characters`);
      }
      passwordHash = password;
      store.auth = { status: "signedIn", attempts: 0, lockUntil: null };
      return { ...store.auth };
    },

    async changePassword(current: string, next: string) {
      await delay(undefined, 400, 800);
      if (current !== passwordHash) throw new Error("current password is incorrect");
      if (next.length < config.setupMinPasswordLength) {
        throw new Error(`password must be at least ${config.setupMinPasswordLength} characters`);
      }
      passwordHash = next;
    },

    async logout() {
      await delay(undefined, 150, 300);
      store.auth = { status: "signedOut", attempts: 0, lockUntil: null };
    },

    async logoutEverywhere() {
      await delay(undefined, 150, 300);
      mockDevices = [];
      store.auth = { status: "signedOut", attempts: 0, lockUntil: null };
    },

    async devices() {
      await delay(undefined, 150, 300);
      return mockDevices.map((device) => ({ ...device }));
    },

    async revokeDevice(id: string) {
      await delay(undefined, 150, 300);
      mockDevices = mockDevices.filter((device) => device.id !== id);
    },
  },

  machineInsights: {
    details: mockInsight,
    metrics: mockMetrics,
  },

  health: mockHealth,

  diagnostics: {
    async ping(machineId, samples = 5) {
      const machine = store.machines.find((entry) => entry.id === machineId);
      if (!machine) throw new Error(`unknown Machine '${machineId}'`);
      if (machine.status !== "ONLINE") return delay({ roundTripsMs: [], failed: samples, error: "the selected Machine is unreachable" });
      const base = machine.id === "rtx" ? 38 : 9;
      return delay({ roundTripsMs: Array.from({ length: samples }, (_, index) => base + index * 1.5), failed: 0 });
    },
    async controlPing(machineId) {
      const machine = store.machines.find((entry) => entry.id === machineId);
      if (!machine) throw new Error(`unknown Machine '${machineId}'`);
      if (machine.status !== "ONLINE") {
        return delay({ roundTripsMs: [], failed: 5, error: "the selected Machine is unreachable", path: "UNKNOWN" as const });
      }
      return delay(machine.id === "rtx"
        ? { roundTripsMs: [31, 29.5, 30.2, 29.8, 30.1], failed: 0, path: "RELAYED" as const, relay: "fra" }
        : { roundTripsMs: [3.1, 2.4, 2.2, 2.5, 2.3], failed: 0, path: "DIRECT" as const });
    },
  },

  notifications: {
    async getRules() {
      return delay({ ...store.notificationRules });
    },
    async setRule(sessionId: string, rules: NotificationRuleSet) {
      await delay(undefined, 150, 300);
      store.notificationRules[sessionId] = rules;
    },
    async getJournal() {
      return delay(store.journal.map((j) => ({ ...j })));
    },
    async getStatus() {
      return delay(store.machines.map((machine) => ({
        machineId: machine.id,
        configured: true,
        server: "https://ntfy.sh",
        topic: "sentinal-demo",
        tokenConfigured: false,
      })));
    },
  },
};
