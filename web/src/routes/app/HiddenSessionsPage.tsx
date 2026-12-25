import { useState } from "react";
import { Link } from "react-router-dom";

import { ConfirmDialog } from "../../components/ConfirmDialog";
import { StateTag } from "../../components/StateTag";
import { useLiveData } from "../../data/LiveDataContext";
import { Page, PageHeading } from "./page/Page";
import page from "./page/Page.module.css";
import styles from "./HiddenSessionsPage.module.css";
import { useSessionRemoval } from "./useSessionRemoval";

/** Sessions the owner hid: still searchable, restorable, or deletable for good. */
export function HiddenSessionsPage() {
  const { hidden, machines } = useLiveData();
  const removal = useSessionRemoval();
  const [confirming, setConfirming] = useState(false);
  const machineName = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;

  return (
    <Page>
      <PageHeading heavy="Hidden Sessions" light={hidden.length > 0 ? String(hidden.length) : undefined} compact />
      {hidden.length > 0 && (
        <button type="button" className={`${page.action} ${styles.remove}`} disabled={removal.busy} onClick={() => setConfirming(true)}>
          Delete all {hidden.length}…
        </button>
      )}
      {removal.error && (
        <p className={styles.error} role="alert">
          {removal.error}
        </p>
      )}
      {hidden.length === 0 ? (
        <p className={styles.empty}>No hidden Sessions. Hide a finished Session to clear it from your lists.</p>
      ) : (
        <ul className={styles.list}>
          {hidden.map((session) => (
            <li key={session.id} className={styles.row}>
              <StateTag state={session.state} size="sm" variant="line" />
              <Link className={styles.name} to={`/app/sessions/${session.id}`}>
                {session.name}
              </Link>
              <span className={styles.machine}>{machineName(session.machine)}</span>
              <button type="button" className={page.action} disabled={removal.busy} onClick={() => void removal.restore([session.id])}>
                Restore
              </button>
            </li>
          ))}
        </ul>
      )}
      <ConfirmDialog
        open={confirming}
        overline="Delete hidden Sessions"
        question={`Permanently delete ${hidden.length} hidden Session${hidden.length === 1 ? "" : "s"}?`}
        consequence="Their saved output, Commands, and Events are erased from their Machines. This cannot be undone."
        confirmLabel="Delete all"
        onConfirm={() => {
          setConfirming(false);
          void removal.remove(hidden.map((session) => session.id));
        }}
        onCancel={() => setConfirming(false)}
      />
    </Page>
  );
}
