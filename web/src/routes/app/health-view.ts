/**
 * Words and thresholds for the health page (4.H §2.2). Thresholds are
 * documented here and in docs/SETUP.md; a value past one is highlighted
 * with the reason.
 */
import type { HealthIncident } from "../../protocol/HealthIncident";
import type { HealthMetric } from "../../protocol/HealthMetric";
import type { MachineHealth } from "../../protocol/MachineHealth";
import type { MetricStat } from "../../protocol/MetricStat";

export type Level = "ok" | "warn" | "bad";

export interface Reading {
  value: string;
  level: Level;
  reason?: string;
}

const MB = 1024 * 1024;

export function formatValue(metric: HealthMetric, value: number): string {
  switch (metric) {
    case "DAEMON_RSS_BYTES":
    case "LOG_DISK_BYTES":
      return value >= 1024 * MB ? `${(value / 1024 / MB).toFixed(1)} GB` : `${Math.round(value / MB)} MB`;
    case "DAEMON_CPU_PERCENT":
      return `${value.toFixed(1)} %`;
    case "LIVE_SESSIONS":
    case "UPLOAD_FAILURES":
    case "WS_RECONNECTS":
    case "VIEWER_RESYNCS":
    case "ERRORS":
      return `${Math.round(value)}`;
    default:
      return value >= 1_000 ? `${(value / 1_000).toFixed(1)} s` : `${Math.round(value)} ms`;
  }
}

/** Highlight thresholds on the median. A page says a value is good below `warn`. */
const LIMITS: Partial<Record<HealthMetric, { warn: number; bad: number; reason: (value: string) => string }>> = {
  TYPING_ECHO_MS: {
    warn: 50,
    bad: 100,
    reason: (value) => `Typing feels late: ${value} per key. Usually distance or a relayed Tailscale path.`,
  },
  TERMINAL_OPEN_MS: { warn: 500, bad: 1_500, reason: (value) => `Terminals take ${value} to open.` },
  LINK_RTT_MS: { warn: 60, bad: 120, reason: (value) => `${value} from the control: far away or a slow path.` },
  UPLOAD_DELAY_MS: { warn: 3_000, bad: 10_000, reason: (value) => `Dashboard updates arrive ${value} late.` },
  DAEMON_RSS_BYTES: { warn: 300 * MB, bad: 1_024 * MB, reason: (value) => `sentinald uses ${value} of memory.` },
};

export function find(stats: MetricStat[], metric: HealthMetric): MetricStat | undefined {
  return stats.find((entry) => entry.metric === metric && entry.label === undefined);
}

export function reading(stats: MetricStat[], metric: HealthMetric): Reading | undefined {
  const entry = find(stats, metric);
  if (!entry || entry.stat.count === 0) return undefined;
  const value = formatValue(metric, entry.stat.p50);
  const limit = LIMITS[metric];
  if (!limit) return { value, level: "ok" };
  const level: Level = entry.stat.p50 >= limit.bad ? "bad" : entry.stat.p50 >= limit.warn ? "warn" : "ok";
  return level === "ok" ? { value, level } : { value, level, reason: limit.reason(value) };
}

/** Below this a value is good; "—" for one that has no limit. */
export function goodText(metric: HealthMetric): string {
  const limit = LIMITS[metric];
  return limit ? `under ${formatValue(metric, limit.warn)}` : "—";
}

/** The whole page in one sentence, and what stands behind it. */
export function verdict(machines: MachineHealth[], metrics: HealthMetric[], offline: string[]): { headline: string; reasons: string[] } {
  const reasons = machines.flatMap((machine) => metrics.flatMap((metric) => {
    const reason = reading(machine.stats, metric)?.reason;
    return reason ? [`${machine.display_name}: ${reason}`] : [];
  }));
  const away = offline.length > 0 ? [`Not online: ${offline.join(", ")}.`] : [];
  if (reasons.length === 0 && away.length === 0) {
    const measured = machines.some((machine) => machine.stats.length > 0);
    return { headline: measured ? "Everything works." : "Nothing measured yet.", reasons: [] };
  }
  const headline = reasons.length === 0
    ? (offline.length === 1 ? "One Machine is not online." : `${offline.length} Machines are not online.`)
    : reasons.length === 1 ? "One thing is slower than it should be." : `${reasons.length} things are slower than they should be.`;
  return { headline, reasons: [...reasons, ...away] };
}

/** The open relay incident for a Machine, as "Relayed · fra". */
export function pathText(incidents: HealthIncident[], machineId: string): string | undefined {
  const relayed = incidents.find((incident) =>
    incident.machine_id === machineId && incident.kind === "RELAYED" && incident.ended_at === null);
  if (!relayed) return undefined;
  return relayed.detail ? `Relayed · ${relayed.detail}` : "Relayed";
}

/** "3 min", or since when it goes on. */
export function lastedText({ started_at: from, ended_at: to, kind }: HealthIncident, now: number): string {
  // These happen at one moment.
  if (kind === "RESTARTED" || kind === "UPDATE_FAILED") return "—";
  const ms = (to ?? now) - from;
  const minutes = Math.round(ms / 60_000);
  const lasted = minutes < 1 ? `${Math.max(1, Math.round(ms / 1_000))} s` : minutes < 120 ? `${minutes} min` : `${Math.round(minutes / 60)} h`;
  return to === null ? `${lasted}, still going on` : lasted;
}

export function incidentText({ kind, detail }: HealthIncident, name: string): string {
  switch (kind) {
    case "OFFLINE":
      return `${name} was not online.`;
    case "DELAYED":
      return `News from ${name} came late.`;
    case "RELAYED":
      return `${name} was reached through ${detail ? `the relay ${detail}` : "a relay"}, which adds delay.`;
    case "RESTARTED":
      return `${name} restarted${detail ? ` with ${detail}` : ""}.`;
    case "UPDATE_FAILED":
      return `The update of ${name}${detail ? ` to ${detail}` : ""} failed.`;
    case "ERROR_BURST":
      return `${name} had many errors (${detail ?? "unknown"}).`;
  }
}

/** Empty-state text for a Machine with nothing to show, or undefined. */
export function emptyText(machine: MachineHealth): string | undefined {
  if (machine.stats.length > 0) return undefined;
  if (machine.role === "WORKER" && !machine.reports_health) {
    return "This worker runs an older Sentinal and does not report health. Update it under Machines.";
  }
  return "No data yet: health data appears after a few minutes of use.";
}
