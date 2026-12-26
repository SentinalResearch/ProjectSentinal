import { useEffect, useState } from "react";

import { dataAdapter } from "../../data";
import { RegistryError } from "../../data/adapter";
import { useLiveData } from "../../data/LiveDataContext";
import { loadTimeline, type LoadTiming } from "../../data/load-timing";
import { machineStatusLabel } from "../../data/machine-status";
import type { HealthIncident } from "../../protocol/HealthIncident";
import type { HealthMetric } from "../../protocol/HealthMetric";
import type { HealthRange } from "../../protocol/HealthRange";
import type { HealthSummary } from "../../protocol/HealthSummary";
import type { MachineHealth } from "../../protocol/MachineHealth";
import { emptyText, goodText, incidentText, lastedText, reading, verdict } from "./health-view";
import { HealthChart } from "./HealthChart";
import { NetworkTest, useNetworkTest } from "./NetworkTest";
import { Choices, PageSection } from "./page/Page";
import page from "./page/Page.module.css";
import parts from "./page/Parts.module.css";

const RANGES: { value: HealthRange; label: string }[] = [
  { value: "1h", label: "1 h" },
  { value: "24h", label: "24 h" },
  { value: "7d", label: "7 d" },
  { value: "30d", label: "30 d" },
];

const CHECKS: { metric: HealthMetric; label: string }[] = [
  { metric: "TYPING_ECHO_MS", label: "Typing delay" },
  { metric: "TERMINAL_OPEN_MS", label: "Opening a terminal" },
  { metric: "UPLOAD_DELAY_MS", label: "News reaching this page" },
  { metric: "LINK_RTT_MS", label: "Link to the control" },
  { metric: "DAEMON_RSS_BYTES", label: "Memory Sentinal uses" },
];
const labelOf = (metric: HealthMetric) => CHECKS.find((check) => check.metric === metric)?.label ?? metric;

function timelineText(steps: LoadTiming[]): string {
  return steps
    .map((step) => `${step.label} ${Math.round(step.ms)} ms${step.serverMs === undefined ? "" : ` (control ${step.serverMs} ms)`}`)
    .join(" · ");
}

/** Settings → Diagnostics: whether everything works, what the control measured (4.H), and a test on demand. */
export function DiagnosticsTab() {
  const { machines } = useLiveData();
  const [range, setRange] = useState<HealthRange>("24h");
  const [summary, setSummary] = useState<HealthSummary | null>(null);
  const [incidents, setIncidents] = useState<HealthIncident[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const [controlId, setControlId] = useState<string | null>(null);
  const [notControl, setNotControl] = useState(false);
  const test = useNetworkTest(machines, controlId);
  // Re-read on every render: steps keep arriving while live data loads.
  const timeline = loadTimeline();

  useEffect(() => {
    let gone = false;
    dataAdapter.registry.list().then(
      (rows) => !gone && setControlId(rows.find((row) => row.role === "CONTROL")?.machine_id ?? null),
      // Not a control: only this browser's round trip can be measured.
      (failure: unknown) => !gone && setNotControl(failure instanceof RegistryError && failure.code === "NOT_CONTROL"),
    );
    return () => {
      gone = true;
    };
  }, []);

  useEffect(() => {
    let gone = false;
    Promise.all([dataAdapter.health.summary(range), dataAdapter.health.incidents(range)]).then(
      ([next, happened]) => {
        if (gone) return;
        setSummary(next);
        setIncidents(happened.incidents);
        setProblem(null);
      },
      (failure: unknown) => !gone && setProblem(failure instanceof Error ? failure.message : String(failure)),
    );
    return () => {
      gone = true;
    };
  }, [range]);

  const offline = machines.filter((machine) => machine.status !== "ONLINE").map((machine) => machine.name);
  const state = summary && verdict(summary.machines, CHECKS.map(({ metric }) => metric), offline);
  return (
    <>
      <PageSection
        name="Diagnostics"
        note="How fast Sentinal answers, on each Machine."
        tools={
          <button type="button" className={parts.go} disabled={test.running} onClick={() => void test.run()}>
            {test.running ? "Testing…" : "Run network test"}
          </button>
        }
      >
        <div className={parts.stack}>
          {notControl && <p className={page.empty}>The control measures every Machine. Open Diagnostics there.</p>}
          {problem && !notControl && <p className={parts.problem} role="alert">{problem}</p>}
          {state && (
            <div>
              <p className={parts.big}>{state.headline}</p>
              {state.reasons.map((reason) => <p key={reason}>{reason}</p>)}
            </div>
          )}
          {!notControl && <Choices label="Range" options={RANGES} value={range} onChange={setRange} />}
          {summary && <Checks machines={summary.machines} statusOf={(id) => {
            const live = machines.find((machine) => machine.id === id);
            return live ? machineStatusLabel(live, Date.now()) : "Unknown";
          }} />}
        </div>
      </PageSection>
      {(test.running || test.ranAt) && (
        <PageSection name="Network test">
          <NetworkTest machines={machines} controlId={controlId} results={test.results} ranAt={test.ranAt} />
        </PageSection>
      )}
      {summary && <OverTime machines={summary.machines} />}
      {summary && (
        <PageSection name="What went wrong">
          <Incidents incidents={incidents} machines={summary.machines} />
        </PageSection>
      )}
      {!notControl && (
        <PageSection name="Report" note="Numbers and codes only, no commands and no output.">
          <Report range={range} />
        </PageSection>
      )}
      {timeline.length > 0 && (
        <PageSection name="This page">
          <p className={parts.dim}>Last page load: {timelineText(timeline)}. Times count from when this page started loading.</p>
        </PageSection>
      )}
    </>
  );
}

/** Every check on every Machine, and below what a value is good. */
function Checks({ machines, statusOf }: { machines: MachineHealth[]; statusOf: (id: string) => string }) {
  const empty = machines.flatMap((machine) => {
    const text = emptyText(machine);
    return text ? [`${machine.display_name}: ${text}`] : [];
  });
  return (
    <>
      <table className={`${parts.table} ${parts.wide}`} aria-label="Health">
        <thead>
          <tr>
            <th scope="col">Check</th>
            {machines.map((machine) => <th key={machine.machine_id} scope="col">{machine.display_name}</th>)}
            <th scope="col">Good is</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <th scope="row">Connection</th>
            {machines.map((machine) => (
              <td key={machine.machine_id} data-name={machine.display_name}>{statusOf(machine.machine_id)}</td>
            ))}
            <td className={parts.soft} data-name="Good is">online</td>
          </tr>
          {CHECKS.map(({ metric, label }) => (
            <tr key={metric}>
              <th scope="row">{label}</th>
              {machines.map((machine) => {
                const value = reading(machine.stats, metric);
                const itself = metric === "LINK_RTT_MS" && machine.role === "CONTROL" && !value;
                return (
                  <td key={machine.machine_id} data-name={machine.display_name} className={value?.level === "bad" ? parts.bad : value?.level === "warn" ? parts.warn : undefined}>
                    {value?.value ?? (itself ? "is the control" : "—")}
                  </td>
                );
              })}
              <td className={parts.soft} data-name="Good is">{goodText(metric)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {empty.map((text) => <p key={text} className={parts.dim}>{text}</p>)}
    </>
  );
}

function OverTime({ machines }: { machines: MachineHealth[] }) {
  const [machineId, setMachineId] = useState<string | null>(null);
  const [metric, setMetric] = useState<HealthMetric>("TYPING_ECHO_MS");
  const withData = machines.filter((machine) => machine.series.length > 0);
  const machine = withData.find((entry) => entry.machine_id === machineId) ?? withData[0];
  if (!machine) return null;
  const series = machine.series.find((entry) => entry.metric === metric) ?? machine.series[0];
  return (
    <PageSection name="Over time">
      <div className={parts.stack}>
        <div>
          {withData.length > 1 && (
            <Choices label="Machine" value={machine.machine_id} options={withData.map((entry) => ({ value: entry.machine_id, label: entry.display_name }))} onChange={setMachineId} />
          )}
          {machine.series.length > 1 && (
            <Choices label="Check" value={series.metric} options={machine.series.map((entry) => ({ value: entry.metric, label: labelOf(entry.metric) }))} onChange={setMetric} />
          )}
        </div>
        <h3 className={parts.rowTitle}>{labelOf(series.metric)} on {machine.display_name}</h3>
        <HealthChart metric={series.metric} title={`${labelOf(series.metric)} on ${machine.display_name}`} points={series.points} />
      </div>
    </PageSection>
  );
}

function Incidents({ incidents, machines }: { incidents: HealthIncident[]; machines: MachineHealth[] }) {
  if (incidents.length === 0) return <p className={page.empty}>Nothing in this time.</p>;
  const now = Date.now();
  return (
    <table className={`${parts.table} ${parts.wide}`} aria-label="Incidents">
      <thead>
        <tr>
          <th scope="col">When</th>
          <th scope="col">What</th>
          <th scope="col">Lasted</th>
        </tr>
      </thead>
      <tbody>
        {incidents.map((incident) => (
          <tr key={`${incident.machine_id}-${incident.kind}-${incident.started_at}`}>
            <td className={parts.soft}>{new Date(incident.started_at).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" })}</td>
            <td>{incidentText(incident, machines.find((machine) => machine.machine_id === incident.machine_id)?.display_name ?? "A Machine")}</td>
            <td data-name="Lasted">{lastedText(incident, now)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Report({ range }: { range: HealthRange }) {
  const [realNames, setRealNames] = useState(false);
  const url = dataAdapter.health.reportUrl(range, realNames ? "real" : "anonymous");
  if (!url) return <p>Reports download from a real control, not in demo mode.</p>;
  return (
    <div className={parts.stack}>
      <p>Machines are called "Machine 1, 2, …", so it is safe to share.</p>
      <div className={parts.tools}>
        <a className={parts.pill} href={url} download>Download report</a>
        <label className={parts.inline}>
          <input type="checkbox" checked={realNames} onChange={(event) => setRealNames(event.target.checked)} />
          Use real Machine names
        </label>
      </div>
    </div>
  );
}
