import type { ReactNode } from "react";

import { useIsPhone } from "../hooks/useViewport";
import { BottomSheet } from "./BottomSheet";
import { ConfirmDialog } from "./ConfirmDialog";
import parts from "../routes/app/page/Parts.module.css";

export interface ConfirmProps {
  open: boolean;
  overline: string;
  question: string;
  consequence: ReactNode;
  confirmLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Ask before something that cannot be taken back: a sheet on a phone, a dialog elsewhere. */
export function Confirm({ open, question, consequence, confirmLabel, onConfirm, onCancel, overline }: ConfirmProps) {
  const phone = useIsPhone();
  if (!phone) {
    return <ConfirmDialog focusCancel {...{ open, overline, question, consequence, confirmLabel, onConfirm, onCancel }} />;
  }
  return (
    <BottomSheet open={open} title={question} onClose={onCancel}>
      <div className={parts.stack}>
        <p>{consequence}</p>
        <button type="button" className={`${parts.stop} ${parts.full}`} onClick={onConfirm}>{confirmLabel}</button>
        <button type="button" className={`${parts.pill} ${parts.full}`} onClick={onCancel}>Cancel</button>
      </div>
    </BottomSheet>
  );
}
