import { useCallback, useEffect, useState, type FormEvent } from "react";

import { dataAdapter } from "../../data";
import { RegistryError } from "../../data/adapter";
import { useLiveData } from "../../data/LiveDataContext";
import { isDelayed, lastSeenText, machineStatusLabel } from "../../data/machine-status";
import type { RegistryMachine } from "../../protocol/RegistryMachine";
import { AddMachineDialog } from "./AddMachineDialog";
import { ControlReleaseCard } from "./ControlReleaseCard";
import { PairingRequestsCard } from "./PairingRequestsCard";
import { WorkerUpdatesCard } from "./WorkerUpdatesCard";
import { useIsPhone } from "../../hooks/useViewport";
import { PhoneMachineCards } from "./phone/PhoneMachineCards";
import { machineSummary } from "../../data/format";
import styles from "./SettingsPage.module.css";

export interface MachinesTabProps {
  /** Pairing-code polling interval (tests shorten it). */
  pollMs?: number;
}

type Load =
  | { kind: "loading" }
  | { kind: "ready"; machines: RegistryMachine[] }
  | { kind: "notControl"; message: string }
  | { kind: "error"; message: string };

/**
 * The control Machine's registry. Rows are keyed and acted on by the
 * immutable Machine ID; the display name is only a label. Revoke uses the
 * inline Revoke?/Revoke/Keep confirm from the design, never one click. A
 * revoked Machine can be deleted from the list, with the same confirm.
 */
export function MachinesTab({ pollMs }: MachinesTabProps) {
  const [load, setLoad] = useState<Load>({ kind: "loading" });
  const [adding, setAdding] = useState(false);
  const isPhone = useIsPhone();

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

  if (load.kind === "loading") return <div className={styles.tabLoading}>Loading…</div>;
  if (load.kind === "notControl") return <NotControl />;

  return (
    <>
      <header className={styles.tabHeader}>
        <div className={styles.tabHeaderText}>
          <h2 className={styles.tabTitle}>Machines</h2>
          <span className={styles.tabSubtitle}>
            Machines enrolled with this control. Each has a permanent ID and its own revocable credential.
          </span>
        </div>
        <button type="button" className={styles.primaryBtn} onClick={() => setAdding(true)}>
          Add Machine
        </button>
      </header>

      <PairingRequestsCard />
      <ControlReleaseCard />
      <WorkerUpdatesCard />

      {load.kind === "error" ? (
        <p className={styles.tabLoading} role="alert">
          {load.message}
        </p>
      ) : (
        isPhone ? (
          <PhoneMachineCards machines={load.machines} onChanged={reload} />
        ) : (
          <RegistryTable machines={load.machines} onChanged={reload} />
        )
      )}

      {adding && (
        <AddMachineDialog onClose={() => setAdding(false)} onConnected={() => void reload()} pollMs={pollMs} />
      )}
    </>
  );
}

function RegistryTable({ machines, onChanged }: { machines: RegistryMachine[]; onChanged: () => Promise<void> }) {
  const counts = new Map<string, number>();
  for (const machine of machines) counts.set(machine.display_name, (counts.get(machine.display_name) ?? 0) + 1);

  return (
    <div className={styles.tableScroll} role="table" aria-label="Machines">
      <div className={styles.machineHeadRow} role="row">
        <span role="columnheader">Machine</span>
        <span role="columnheader">Role</span>
        <span role="columnheader">Status</span>
        <span role="columnheader">Address</span>
        <span role="columnheader" aria-label="Actions" />
      </div>
      {machines.map((machine) => (
        <RegistryRow
          key={machine.machine_id}
          machine={machine}
          duplicateName={(counts.get(machine.display_name) ?? 0) > 1}
          onChanged={onChanged}
        />
      ))}
      {machines.length === 0 && <div className={styles.tabLoading}>No Machines yet.</div>}
    </div>
  );
}

function RegistryRow({
  machine,
  duplicateName,
  onChanged,
}: {
  machine: RegistryMachine;
  duplicateName: boolean;
  onChanged: () => Promise<void>;
}) {
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(machine.display_name);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const online = machine.status === "ONLINE";
  // The registry knows the heartbeat; the live projection knows whether its Sessions are current.
  const projected = useLiveData().machines.find((entry) => entry.id === machine.machine_id);
  const delayed = online && projected !== undefined && isDelayed(projected);
  const now = Date.now();
  const status: StatusText =
    delayed && projected ? { label: machineStatusLabel(projected, now) } : statusLabel(machine, now);
  const revoked = machine.status === "REVOKED";
  const ending = revoked ? "Delete" : "Revoke";

  async function act(action: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await action();
      setRenaming(false);
      setConfirming(false);
      await onChanged();
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : "The control refused the change.");
    } finally {
      setBusy(false);
    }
  }

  function saveName(event: FormEvent) {
    event.preventDefault();
    void act(() => dataAdapter.registry.rename(machine.machine_id, name));
  }

  return (
    <div className={styles.machineRow} role="row">
      <div className={styles.machineNameCol} role="cell">
        {renaming ? (
          <form onSubmit={saveName}>
            <input
              aria-label="Display name"
              className={styles.renameInput}
              value={name}
              maxLength={64}
              onChange={(event) => setName(event.target.value)}
            />
            <button type="submit" className={styles.keepBtn} disabled={busy}>
              Save
            </button>
            <button type="button" className={styles.keepBtn} onClick={() => setRenaming(false)}>
              Cancel
            </button>
          </form>
        ) : (
          <span className={styles.machineName}>{machine.display_name}</span>
        )}
        <span className={styles.machineOs}>
          {machine.os === "LINUX" ? "Linux" : machine.os === "MACOS" ? "macOS" : "—"}
          {duplicateName && (
            <>
              {" · "}
              <span className="mono" title={machine.machine_id}>
                {machine.machine_id.slice(0, 6)}
              </span>
            </>
          )}
          {machine.capabilities.length > 0 && ` · ${machine.capabilities.join(", ")}`}
          {machine.credential && ` · credential ${machine.credential.expires_at <= Date.now() ? "expired" : "active"}`}
        </span>
        {error && (
          <span className={styles.rowError} role="alert">
            {error}
          </span>
        )}
      </div>
      <span className={styles.machineHw} role="cell">
        {machine.role}
      </span>
      <span className={styles.machineStatus} role="cell" style={{ color: online ? "var(--text-1)" : "var(--text-3)" }}>
        <span
          className={styles.statusDot}
          style={{
            background: online ? (delayed ? "var(--s-waiting)" : "var(--s-running)") : "transparent",
            boxShadow: online ? "none" : "inset 0 0 0 1.5px var(--s-disconnected-fg)",
          }}
        />
        <span className={styles.machineStatusText} title={status.title}>
          <span>{status.label}</span>
          {status.detail && <span className={styles.machineStatusDetail}>{status.detail}</span>}
        </span>
      </span>
      <span
        className={`${styles.machineToken} mono`}
        role="cell"
        title={machine.endpoint ? `${machine.endpoint.address}:${machine.endpoint.port}` : undefined}
      >
        {machine.endpoint ? `${machine.endpoint.address}:${machine.endpoint.port}` : "—"}
      </span>
      <div className={styles.machineActions} role="cell">
        {confirming ? (
          <>
            <span className={styles.revokeConfirmLabel}>{ending} {machine.display_name}?</span>
            <button
              type="button"
              className={styles.revokeBtn}
              disabled={busy}
              onClick={() => void act(() => dataAdapter.registry[revoked ? "remove" : "revoke"](machine.machine_id))}
            >
              {ending}
            </button>
            <button type="button" className={styles.keepBtn} onClick={() => setConfirming(false)}>
              Keep
            </button>
          </>
        ) : (
          <>
            {!renaming && !revoked && (
              <button
                type="button"
                className={styles.rotateBtn}
                onClick={() => {
                  setName(machine.display_name);
                  setRenaming(true);
                }}
              >
                Rename
              </button>
            )}
            {!online && !revoked && (
              <button type="button" className={styles.rotateBtn} disabled={busy} onClick={() => void onChanged()}>
                Reconnect
              </button>
            )}
            {machine.role === "WORKER" && (
              <button type="button" className={styles.revokeEntry} onClick={() => setConfirming(true)}>
                {ending}…
              </button>
            )}
          </>
        )}
      </div>
    </div>
  );
}

type StatusText = { label: string; detail?: string; title?: string };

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
    <>
      <header className={styles.tabHeader}>
        <div className={styles.tabHeaderText}>
          <h2 className={styles.tabTitle}>Machines</h2>
          <span className={styles.tabSubtitle}>The Machine served by the daemon configured for this web app.</span>
        </div>
      </header>
      <div className={styles.unavailablePanel}>
        <strong>This daemon is not a control Machine.</strong>
        <span>
          Enable <code>[control]</code> in the daemon.toml of the Machine you choose as control to add other Machines.
        </span>
      </div>
      <div className={styles.connectedMachineList}>
        {machines.map((machine) => (
          <div key={machine.id} className={styles.connectedMachine}>
            <div className={styles.machineNameCol}>
              <span className={styles.machineName}>{machine.name}</span>
              <span className={styles.machineOs}>{machine.os}</span>
            </div>
            <span className={styles.machineHw}>{machineSummary(machine)}</span>
          </div>
        ))}
      </div>
    </>
  );
}
