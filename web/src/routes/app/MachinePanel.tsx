import { ConfirmDialog } from "../../components/ConfirmDialog";
import { useSessionRemoval } from "./useSessionRemoval";
import { useEffect, useState } from "react";
import { Link } from "react-router-dom";

import { dataAdapter } from "../../data";
import { useIsPhone } from "../../hooks/useViewport";
import type { Machine, MachineInsight, MachineMetricSample, MetricRangeKey, Session } from "../../data/types";
import type { SessionOrigin } from "../../protocol/SessionOrigin";
import { GpuUseCard, PauseChecksCard } from "./GpuUseCards";
import styles from "./MachinePanel.module.css";
import { gigabytes, since } from "./machineText";
import { MachineLine } from "./jobs/MachineLine";
import { useJobs } from "./jobs/useJobs";
import { MetricsChart } from "./MetricsChart";
import { useNewSession } from "./NewSession";

const DETAILS_REFRESH_MS = 5_000;
const HISTORY_REFRESH_MS = 30_000;
const FINISHED = new Set(["COMPLETED", "FAILED", "INTERRUPTED"]);

const RANGES: { key: MetricRangeKey; label: string }[] = [
  { key: "HOUR", label: "1h" },
  { key: "DAY", label: "24h" },
  { key: "WEEK", label: "7d" },
];

const ORIGIN_LABEL: Record<SessionOrigin, string> = {
  UI: "Sentinal terminal",
  WATCH: "sentinal watch",
  SHELL_HOOK: "Shell hook",
  AUTO_WRAP: "Auto-wrapped shell",
  ADOPTED: "Adopted process",
};

/**
 * The single-Machine view under a filtered Overview: host and daemon facts,
 * Machine history, capture sources, and per-Session processes. Each refresh
 * keeps the previous data on screen until the new reply arrives.
 */
export function MachinePanel({ machine, sessions }: { machine: Machine; sessions: Session[] }) {
  const [insight, setInsight] = useState<MachineInsight | null>(null);
  const [detailsError, setDetailsError] = useState<string | null>(null);
  const [range, setRange] = useState<MetricRangeKey>("HOUR");
  const [samples, setSamples] = useState<{ range: MetricRangeKey; points: MachineMetricSample[] } | null>(null);
  const [now, setNow] = useState(() => Date.now());
  // A bare shell on this Machine, opened straight into its terminal.
  const isPhone = useIsPhone();
  const removal = useSessionRemoval();
  const [confirmClear, setConfirmClear] = useState(false);
  const newSession = useNewSession((id) => (isPhone ? `/app/sessions/${id}/terminal` : `/app/sessions/${id}`));

  useEffect(() => {
    let cancelled = false;
    const load = () => {
      dataAdapter.machineInsights.details(machine.id).then(
        (next) => {
          if (cancelled) return;
          setInsight(next);
          setDetailsError(null);
          setNow(Date.now());
        },
        (error: unknown) => {
          if (!cancelled) setDetailsError(error instanceof Error ? error.message : "Machine details unavailable.");
        },
      );
    };
    load();
    const timer = setInterval(load, DETAILS_REFRESH_MS);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [machine.id]);

  useEffect(() => {
    let cancelled = false;
    const load = () => {
      dataAdapter.machineInsights.metrics(machine.id, range).then(
        (points) => {
          if (!cancelled) setSamples({ range, points });
        },
        () => {
          if (!cancelled) setSamples((current) => current ?? { range, points: [] });
        },
      );
    };
    load();
    const timer = setInterval(load, HISTORY_REFRESH_MS);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [machine.id, range]);

  const { lists, error: jobsError, busy, change } = useJobs();
  const jobs = lists?.find((list) => list.machineId === machine.id && list.queue?.use_settings);

  const live = sessions.filter((session) => !FINISHED.has(session.state));
  const finished = sessions.filter((session) => FINISHED.has(session.state) && !session.dismissed);
  const online = machine.status === "ONLINE";
  const processes = (insight?.processes ?? []).filter((entry) => entry.processes.length > 0);

  return (
    <div className={styles.panel}>
      <div className={styles.actions}>
        <button
          type="button"
          className={styles.newTerminal}
          disabled={!online}
          onClick={() => newSession.start(machine.id)}
          title={online ? undefined : `${machine.name} is ${machine.status.toLowerCase()}`}
        >
          ＋ New terminal on {machine.name}
        </button>
        {newSession.chooser}
        {finished.length > 0 && (
          <button type="button" className={styles.clearFinished} disabled={removal.busy} onClick={() => setConfirmClear(true)}>
            Clear {finished.length} finished…
          </button>
        )}
        {removal.error && (
          <p className={styles.notice} role="alert">
            {removal.error}
          </p>
        )}
        <ConfirmDialog
          open={confirmClear}
          overline="Clear finished"
          question={`Hide ${finished.length} finished Session${finished.length === 1 ? "" : "s"} on ${machine.name}?`}
          consequence="They leave your lists but stay searchable. You can restore or delete them from Hidden Sessions."
          confirmLabel="Hide them"
          onConfirm={() => {
            setConfirmClear(false);
            void removal.hide(finished.map((session) => session.id));
          }}
          onCancel={() => setConfirmClear(false)}
        />
      </div>
      {machine.instanceConflict && (
        <p className={styles.notice} role="alert">
          Another Sentinal install tried to use {machine.name}'s identity and was refused
          {machine.instanceConflict.port ? ` (port ${machine.instanceConflict.port}` : " ("}
          {machine.instanceConflict.daemonVersion ? `, version ${machine.instanceConflict.daemonVersion}` : ""}
          {machine.instanceConflict.buildCommit ? `, build ${machine.instanceConflict.buildCommit}` : ""}). Stop it, or give
          it its own config.
        </p>
      )}
      {detailsError && !insight && (
        <p className={styles.notice} role="alert">
          {detailsError}
        </p>
      )}
      <div className={styles.cards}>
        <section className={styles.card} aria-label="System">
          <h2 className={styles.cardTitle}>System</h2>
          <dl className={styles.facts}>
            <dt>Hostname</dt>
            <dd>{insight?.hostname || "—"}</dd>
            <dt>OS</dt>
            <dd>{insight?.osVersion ?? machine.os}</dd>
            <dt>Kernel</dt>
            <dd>{insight?.kernelVersion ?? "—"}</dd>
            <dt>Hardware</dt>
            <dd>{machine.hardware || "—"}</dd>
          </dl>
        </section>
        <section className={styles.card} aria-label="Sentinal daemon">
          <h2 className={styles.cardTitle}>Sentinal daemon</h2>
          <dl className={styles.facts}>
            <dt>Version</dt>
            <dd className="mono">
              {insight?.daemonVersion ?? machine.daemonVersion ?? "—"}
              {machine.buildCommit ? ` (${machine.buildCommit})` : ""}
            </dd>
            <dt>Uptime</dt>
            <dd>{insight ? since(insight.startedAt, now) : "—"}</dd>
            <dt>Listening</dt>
            <dd className="mono">{insight?.bind ?? machine.endpoint ?? "—"}</dd>
            <dt>Link</dt>
            <dd>
              {!insight?.link || insight.link.state === "NOT_CONNECTED"
                ? "Not linked to a control"
                : `${insight.link.state}${insight.link.lastHeartbeatAt ? ` · heartbeat ${since(insight.link.lastHeartbeatAt, now)} ago` : ""}`}
            </dd>
          </dl>
        </section>
      </div>

      <section className={styles.card} aria-label="Metrics">
        <div className={styles.cardHead}>
          <h2 className={styles.cardTitle}>Machine load</h2>
          <div className={styles.rangeGroup}>
            {RANGES.map((option) => (
              <button
                key={option.key}
                type="button"
                className={styles.rangeButton}
                aria-pressed={range === option.key}
                onClick={() => setRange(option.key)}
              >
                {option.label}
              </button>
            ))}
          </div>
        </div>
        {samples ? (
          <MetricsChart samples={samples.points} range={samples.range} />
        ) : (
          <div className={styles.chartEmpty}>Loading history…</div>
        )}
      </section>

      {jobs && (
        <section className={styles.card} aria-label="Use this Machine">
          <h2 className={styles.cardTitle}>Use this Machine</h2>
          <MachineLine list={jobs} machine={machine.name} now={now} busy={busy} onChange={(request) => change(machine.id, request)} />
          {jobs.jobs.some((job) => job.question) && <p><Link to="/app/jobs">A job waits for your answer</Link></p>}
          {jobsError && <p className={styles.notice} role="alert">{jobsError}</p>}
        </section>
      )}

      <GpuUseCard gpus={insight?.gpus ?? []} sessions={sessions} />
      <PauseChecksCard checks={insight?.pauseChecks ?? []} sessions={sessions} now={now} />

      <section className={styles.card} aria-label="Capture sources">
        <h2 className={styles.cardTitle}>Capture sources</h2>
        {live.length === 0 ? (
          <p className={styles.muted}>Nothing is being watched on this Machine right now.</p>
        ) : (
          <ul className={styles.list}>
            {live.map((session) => (
              <li key={session.id} className={styles.listRow}>
                <span className={styles.listName}>{session.name}</span>
                <span className={styles.muted}>{ORIGIN_LABEL[session.origin ?? "UI"]}</span>
                <span className="mono">{session.capture ?? "FULL"}</span>
                <span className={styles.muted}>{session.state}</span>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className={styles.card} aria-label="Processes">
        <h2 className={styles.cardTitle}>Processes</h2>
        {processes.length === 0 ? (
          <p className={styles.muted}>No sampled Session processes.</p>
        ) : (
          processes.map((entry) => (
            <div key={entry.sessionId} className={styles.processGroup}>
              <span className={styles.listName}>
                {sessions.find((session) => session.id === entry.sessionId)?.name ?? entry.sessionId}
              </span>
              <ul className={styles.list}>
                {entry.processes.map((process) => (
                  <li key={process.pid} className={styles.listRow}>
                    <span className={styles.gpuCommand}>{process.command ?? process.name}</span>
                    <span className="mono">{process.pid}</span>
                    <span className="mono">{process.cpuPct.toFixed(1)} % CPU</span>
                    <span className="mono">
                      {gigabytes(process.rssBytes)}
                      {process.gpuMemBytes ? ` · ${gigabytes(process.gpuMemBytes)} GPU` : ""}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          ))
        )}
      </section>
    </div>
  );
}
