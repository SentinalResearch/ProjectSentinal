import { useState } from "react";

import { dataAdapter } from "../../data";
import type { ControlPingResult, Machine, PingResult } from "../../data/types";
import parts from "./page/Parts.module.css";

/** Above this, a round trip is worth a note: typing starts to feel late. */
const SLOW_MS = 120;

interface Measurement {
  browser?: PingResult;
  control?: ControlPingResult;
  error?: string;
}

function median(values: number[]): number | undefined {
  if (values.length === 0) return undefined;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

function RoundTrip({ result }: { result?: PingResult }) {
  if (!result) return <>—</>;
  const middle = median(result.roundTripsMs);
  if (middle === undefined) return <span className={parts.bad}>Unreachable</span>;
  const range = `${Math.min(...result.roundTripsMs).toFixed(1)} to ${Math.max(...result.roundTripsMs).toFixed(1)} ms`;
  return (
    <span title={`${result.roundTripsMs.length} samples, ${range}`}>
      <strong>{middle.toFixed(1)} ms</strong>
      {result.failed > 0 && <span className={parts.soft}> {result.failed} failed</span>}
    </span>
  );
}

function pathLabel(control?: ControlPingResult): string {
  if (!control) return "—";
  if (control.path === "DIRECT") return "Direct";
  if (control.path === "RELAYED") return control.relay ? `Relayed · ${control.relay}` : "Relayed";
  return "Unknown";
}

function note(machine: Machine, isControl: boolean, measurement?: Measurement): string {
  if (!measurement) return "";
  if (measurement.error) return measurement.error;
  const { browser, control } = measurement;
  if (browser && browser.roundTripsMs.length === 0) {
    return isControl
      ? "This browser cannot reach the control."
      : `Not reachable through the control. On ${machine.name}, run: sentinal connection status`;
  }
  if (control?.path === "RELAYED") {
    return `A Tailscale relay adds delay. On the control, run: tailscale ping ${machine.name} — a direct path usually needs UDP 41641 allowed.`;
  }
  const slowest = Math.max(median(browser?.roundTripsMs ?? []) ?? 0, median(control?.roundTripsMs ?? []) ?? 0);
  if (slowest > SLOW_MS) return "High delay: terminal typing will feel late.";
  return isControl ? "Round trip from this browser to the control." : "";
}

/** How long each hop takes, measured when asked: one Machine at a time, so the samples do not compete. */
export function useNetworkTest(machines: Machine[], controlId: string | null) {
  const [results, setResults] = useState<Record<string, Measurement>>({});
  const [running, setRunning] = useState(false);
  const [ranAt, setRanAt] = useState<Date | null>(null);

  async function measure(machine: Machine): Promise<Measurement> {
    try {
      const browser = await dataAdapter.diagnostics.ping(machine.id);
      if (machine.id === controlId || controlId === null) return { browser };
      return { browser, control: await dataAdapter.diagnostics.controlPing(machine.id) };
    } catch (failure) {
      return { error: failure instanceof Error ? failure.message : String(failure) };
    }
  }
  async function run() {
    setRunning(true);
    setResults({});
    for (const machine of machines) {
      const measurement = await measure(machine);
      setResults((previous) => ({ ...previous, [machine.id]: measurement }));
    }
    setRanAt(new Date());
    setRunning(false);
  }
  return { results, running, ranAt, run };
}

export function NetworkTest({ machines, controlId, results, ranAt }: { machines: Machine[]; controlId: string | null; results: Record<string, Measurement>; ranAt: Date | null }) {
  return (
    <div className={parts.stack}>
      <table className={`${parts.table} ${parts.wide}`} aria-label="Network test">
        <thead>
          <tr>
            <th scope="col">Machine</th>
            <th scope="col">From this browser</th>
            <th scope="col">From the control</th>
            <th scope="col">Path</th>
            <th scope="col">What to do</th>
          </tr>
        </thead>
        <tbody>
          {machines.map((machine) => {
            const isControl = machine.id === controlId;
            const measurement = results[machine.id];
            return (
              <tr key={machine.id}>
                <th scope="row">{machine.name}</th>
                <td data-name="From this browser">{measurement ? <RoundTrip result={measurement.browser} /> : "Testing…"}</td>
                <td data-name="From the control">{isControl ? "It is the control" : <RoundTrip result={measurement?.control} />}</td>
                <td data-name="Path">{isControl ? "—" : pathLabel(measurement?.control)}</td>
                <td className={parts.soft}>{note(machine, isControl, measurement)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {ranAt && (
        <p className={parts.dim}>
          Measured {ranAt.toLocaleTimeString()}. Each value is the median of 5 round trips. From this browser to a worker goes through the
          control, so it is what a terminal there feels like.
        </p>
      )}
    </div>
  );
}
