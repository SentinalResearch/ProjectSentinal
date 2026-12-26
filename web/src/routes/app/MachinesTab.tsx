import { useCallback, useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { dataAdapter } from "../../data";
import { RegistryError } from "../../data/adapter";
import { machineSummary } from "../../data/format";
import { useLiveData } from "../../data/LiveDataContext";
import { isDelayed, lastSeenText, machineStatusLabel } from "../../data/machine-status";
import type { Machine } from "../../data/types";
import type { RegistryMachine } from "../../protocol/RegistryMachine";
import { AddMachineDialog } from "./AddMachineDialog";
import { MachineAbout } from "./MachineAbout";
import page from "./page/Page.module.css";
import { PageSection } from "./page/Page";
import { PickList, Row } from "./page/Parts";
import parts from "./page/Parts.module.css";
import { PairingRequestsCard } from "./PairingRequestsCard";

export interface MachinesTabProps {
  /** Pairing-code polling interval (tests shorten it). */
  pollMs?: number;
}

type Load =
  | { kind: "loading" }
  | { kind: "ready"; machines: RegistryMachine[] }
  | { kind: "notControl"; message: string }
  | { kind: "error"; message: string };

const OS: Record<string, string> = { LINUX: "Linux", MACOS: "macOS" };

/**
 * Settings → Machines: the control's registry, and the chosen Machine in full.
 * Machines are told apart by their immutable ID; the display name is a label.
 */
export function MachinesTab({ pollMs }: MachinesTabProps) {
  const [load, setLoad] = useState<Load>({ kind: "loading" });
  const [adding, setAdding] = useState(false);
  const [params, setParams] = useSearchParams();
  const { machines: live } = useLiveData();

  const reload = useCallback(async () => {
    try {
      setLoad({ kind: "ready", machines: await dataAdapter.registry.list() });
    } catch (error) {
      if (error instanceof RegistryError && error.code === "NOT_CONTROL") {
        setLoad({ kind: "notControl", message: error.message });
      } else {
        setLoad({ kind: "error", message: error instanceof Error ? error.message : "Could not load Machines." });
      }
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  if (load.kind === "loading") return <PageSection name="Machines"><p className={page.empty}>Loading…</p></PageSection>;
  if (load.kind === "notControl") return <NotControl />;

  const machines = load.kind === "ready" ? load.machines : [];
  const chosen = machines.find((machine) => machine.machine_id === params.get("machine")) ?? machines[0];
  const release = machines.find((machine) => machine.role === "CONTROL")?.daemon_version;
  const now = Date.now();
  return (
    <>
      <PageSection
        name="Machines"
        note="Each has its own key, which you can take away."
        tools={
          <>
            <button type="button" className={parts.go} onClick={() => setAdding(true)}>Add a Machine</button>
            <Link className={page.tool} to="/app/settings/setup">How to set one up</Link>
          </>
        }
      >
        <div className={parts.stack}>
          <PairingRequestsCard />
          {load.kind === "error" && <p className={parts.problem} role="alert">{load.message}</p>}
          {load.kind === "ready" && machines.length === 0 && <p className={page.empty}>No Machines yet.</p>}
          {machines.length > 0 && (
            <PickList
              label="Machine"
              value={chosen.machine_id}
              options={machines.map((machine) => {
                const namesake = machines.some((other) => other !== machine && other.display_name === machine.display_name);
                const status = statusOf(machine, live.find((entry) => entry.id === machine.machine_id), now);
                const old = machine.role === "WORKER" && machine.daemon_version && release && machine.daemon_version !== release;
                return {
                  value: machine.machine_id,
                  title: machine.display_name,
                  detail: [machine.role === "CONTROL" ? "Control" : "Worker", machine.os && OS[machine.os], namesake && machine.machine_id.slice(0, 6)].filter(Boolean).join(", "),
                  side: (
                    <>
                      <span title={status.title}>{status.label}</span>
                      <span className={parts.dim}>{status.detail ?? machine.daemon_version ?? ""}{old && !status.detail ? `, the control has ${release}` : ""}</span>
                    </>
                  ),
                };
              })}
              onChange={(id) => setParams({ machine: id }, { replace: true })}
            />
          )}
        </div>
      </PageSection>
      {chosen && (
        <MachineAbout
          key={chosen.machine_id}
          machine={chosen}
          live={live.find((entry) => entry.id === chosen.machine_id)}
          onChanged={reload}
        />
      )}
      {adding && (
        <AddMachineDialog onClose={() => setAdding(false)} onConnected={() => void reload()} pollMs={pollMs} />
      )}
    </>
  );
}

type StatusText = { label: string; detail?: string; title?: string };

/** The registry knows the heartbeat; the live projection knows whether its Sessions are current. */
function statusOf(machine: RegistryMachine, live: Machine | undefined, now: number): StatusText {
  if (machine.status === "ONLINE" && live && isDelayed(live)) return { label: machineStatusLabel(live, now) };
  return statusLabel(machine, now);
}

function statusLabel(machine: RegistryMachine, now: number): StatusText {
  const seen = machine.last_seen
    ? { detail: lastSeenText(machine.last_seen, now), title: new Date(machine.last_seen).toLocaleString() }
    : {};
  if (machine.credential && machine.credential.expires_at <= now) {
    return { label: "Authentication expired", ...seen };
  }
  switch (machine.status) {
    case "ONLINE":
      return { label: "Online" };
    case "OFFLINE":
      return machine.last_seen ? { label: "Offline", ...seen } : { label: "Offline", detail: "never seen" };
    case "DISCONNECTED":
      return { label: "Disconnected", ...seen };
    case "REVOKED":
      return { label: "Revoked" };
  }
}

function NotControl() {
  const { machines } = useLiveData();
  return (
    <PageSection name="Machines" note="The Machine served by the daemon configured for this web app.">
      <div className={parts.stack}>
        <p><strong>This daemon is not a control Machine.</strong></p>
        <p className={parts.dim}>
          Enable <code>[control]</code> in the daemon.toml of the Machine you choose as control to add other Machines.
        </p>
        <div className={parts.rows}>
          {machines.map((machine) => <Row key={machine.id} title={machine.name} detail={`${machine.os}, ${machineSummary(machine)}`} />)}
        </div>
      </div>
    </PageSection>
  );
}
