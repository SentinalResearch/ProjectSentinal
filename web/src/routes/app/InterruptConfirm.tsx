import { ConfirmDialog } from "../../components/ConfirmDialog";
import { dataAdapter } from "../../data";
import { confirmConsequence, interruptTarget } from "../../data/format";
import type { Session } from "../../data/types";

/**
 * The one Ctrl-C confirmation (Session page, prompt `kill`, dashboard Kill…):
 * nothing interrupts a program on a single click.
 */
export function InterruptConfirm({
  session,
  machineName,
  onClose,
}: {
  /** The Session to interrupt; the dialog is closed while undefined. */
  session: Session | undefined;
  machineName: string;
  onClose: () => void;
}) {
  return (
    <ConfirmDialog
      open={Boolean(session)}
      overline={`Interrupt · ${machineName}`}
      question={`Send Ctrl‑C to ${session ? interruptTarget(session) : ""}?`}
      consequence={session ? confirmConsequence(session, machineName) : ""}
      confirmLabel="Send Ctrl‑C"
      onConfirm={() => {
        if (session) void dataAdapter.sendSignal(session.id, "SIGINT");
        onClose();
      }}
      onCancel={onClose}
    />
  );
}
