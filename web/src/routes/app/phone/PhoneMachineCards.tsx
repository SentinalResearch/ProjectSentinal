import { useState } from "react";

import { BottomSheet } from "../../../components/BottomSheet";
import { dataAdapter } from "../../../data";
import { useLiveData } from "../../../data/LiveDataContext";
import type { RegistryMachine } from "../../../protocol/RegistryMachine";
import { MachinePanel } from "../MachinePanel";
import { machineSummary } from "../../../data/format";
import styles from "./phoneSettings.module.css";

const STATUS: Record<RegistryMachine["status"], string> = {
  ONLINE: "Online",
  OFFLINE: "Offline",
  DISCONNECTED: "Disconnected",
  REVOKED: "Revoked",
};

/** What ends a Machine: a revoked one is deleted from the list, any other is revoked. */
const ending = (machine: RegistryMachine | null) => (machine?.status === "REVOKED" ? "Delete" : "Revoke");

/** E2 · Machine cards on phones; Revoke and Delete always go through a confirmation sheet. */
export function PhoneMachineCards({ machines, onChanged }: { machines: RegistryMachine[]; onChanged: () => Promise<void> }) {
  const [asking, setAsking] = useState<RegistryMachine | null>(null);
  const [details, setDetails] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const live = useLiveData();

  async function confirm() {
    if (!asking) return;
    const target = asking;
    setAsking(null);
    setError(null);
    try {
      await dataAdapter.registry[target.status === "REVOKED" ? "remove" : "revoke"](target.machine_id);
      await onChanged();
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : "The control refused the change.");
    }
  }

  return (
    <div className={styles.cards}>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      {machines.map((machine) => {
        const liveMachine = live.machines.find((candidate) => candidate.id === machine.machine_id);
        const expanded = details === machine.machine_id;
        return (
          <article key={machine.machine_id} className={styles.card} aria-label={machine.display_name}>
            <div className={styles.cardTop}>
              <strong className={styles.cardName}>{machine.display_name}</strong>
              <span className={styles.roleTag}>{machine.role}</span>
            </div>
            <span className={styles.cardMeta}>{(liveMachine ? machineSummary(liveMachine) : undefined) ?? (machine.os === "LINUX" ? "Linux" : machine.os === "MACOS" ? "macOS" : "—")}</span>
            <span className={styles.cardStatus} data-online={machine.status === "ONLINE"}>
              {STATUS[machine.status]}
            </span>
            <div className={styles.cardActions}>
              {liveMachine && (
                <button type="button" className={styles.textButton} aria-expanded={expanded} onClick={() => setDetails(expanded ? null : machine.machine_id)}>
                  {expanded ? "Hide details" : "Load and processes"}
                </button>
              )}
              {machine.role === "WORKER" && (
                <button type="button" className={styles.destructiveText} onClick={() => setAsking(machine)}>
                  {ending(machine)}…
                </button>
              )}
            </div>
            {expanded && liveMachine && (
              <MachinePanel machine={liveMachine} sessions={live.terminals.filter((session) => session.machine === liveMachine.id)} />
            )}
          </article>
        );
      })}
      <BottomSheet open={asking !== null} title={`${ending(asking)} ${asking?.display_name ?? ""}?`} onClose={() => setAsking(null)}>
        <p className={styles.sheetText}>
          {asking?.status === "REVOKED"
            ? "It leaves this list with its health history here. Nothing on the Machine itself is deleted. To use it again, pair it with a new code."
            : "Its token stops working immediately. Other Machines are not affected. To use it again, pair it with a new code."}
        </p>
        <button type="button" className={styles.destructiveButton} onClick={() => void confirm()}>
          {ending(asking)}
        </button>
        <button type="button" className={styles.outlineButton} onClick={() => setAsking(null)}>
          Cancel
        </button>
      </BottomSheet>
    </div>
  );
}
