import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";

import { dataAdapter } from "../../data";
import { changedText, failureTitle, smallerBatch } from "../../data/failure";
import type { HistoryEntry, Session } from "../../data/types";
import styles from "./FailureExplanation.module.css";

/**
 * Why a Command failed (6.6): the reason, the output line that proves it, and
 * what changed since it last worked. The line is untrusted text, shown as it is.
 */
export function FailureExplanation({ entry }: { entry: HistoryEntry }) {
  const navigate = useNavigate();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const failure = entry.failure;
  if (!failure) return null;
  const changed = failure.changed ?? [];
  const suggestion = entry.machine ? smallerBatch(entry.command, failure) : undefined;

  /** Types the Command without Enter: the owner starts it. */
  async function open(command: string) {
    setBusy(true);
    setError(null);
    try {
      const created = await dataAdapter.createSession({ machineId: entry.machine, cwd: entry.cwd, title: command.slice(0, 40) });
      await dataAdapter.sendInput(created.id, command);
      navigate(`/app/sessions/${encodeURIComponent(created.id)}`);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Could not open a terminal. Try again.");
      setBusy(false);
    }
  }

  return (
    <div className={styles.explanation}>
      <strong className={styles.reason}>{failureTitle(failure, entry.exitCode)}</strong>
      {failure.proof && failure.source === "MODEL" && (
        <span className={styles.guess} title="No fixed rule knows this failure. The model on that Machine chose this line. It can be wrong.">
          <span className={styles.ring} aria-hidden="true" />
          Sentinal thinks this line shows why
        </span>
      )}
      {failure.proof && <code className={styles.proof} data-guess={failure.source === "MODEL" || undefined}>{failure.proof}</code>}
      {changed.length > 0 && (
        <span className={styles.changed}>Changed since it last worked: {changed.map(changedText).join(", ")}</span>
      )}
      {suggestion && (
        <button
          type="button"
          className={styles.button}
          disabled={busy}
          title="Opens a new terminal with the Command typed. You press Enter."
          onClick={() => void open(suggestion.command)}
        >
          {busy ? "Opening…" : suggestion.label}
        </button>
      )}
      {error && (
        <span className={styles.error} role="alert">
          {error}
        </span>
      )}
    </div>
  );
}

/** The explanation of a Session's newest Command, if that one failed. */
export function SessionFailure({ session }: { session: Session }) {
  const [entry, setEntry] = useState<HistoryEntry | null>(null);

  // A Command that starts or ends changes one of these. The local model's
  // answer changes none of them; it only updates the Command.
  useEffect(() => {
    let cancelled = false;
    const load = () => void dataAdapter
      .getHistory({ sessionId: session.id })
      .then((history) => {
        const newest = history.find((candidate) => candidate.sessionId === session.id);
        if (!cancelled) setEntry(newest?.ok === false && newest.failure ? newest : null);
      })
      // The Commands list below says when history cannot be read.
      .catch(() => undefined);
    load();
    const unsubscribe = dataAdapter.subscribe((event) => {
      if (event.type === "COMMAND_UPDATED" && event.sessionId === session.id) load();
    });
    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, [session.id, session.state, session.command]);

  if (!entry || entry.sessionId !== session.id) return null;
  return (
    <section className={styles.card} aria-label="Why it failed">
      <h2 className={styles.head}>Why it failed</h2>
      <code className={styles.command}>{entry.command}</code>
      <FailureExplanation key={entry.id} entry={entry} />
      <Rating key={`rate-${entry.id}`} commandId={entry.id} />
    </section>
  );
}

function Rating({ commandId }: { commandId: string }) {
  const [state, setState] = useState<"asking" | "saving" | "saved">("asking");
  const [error, setError] = useState<string | null>(null);

  async function rate(right: boolean) {
    setState("saving");
    setError(null);
    try {
      await dataAdapter.rateFailure(commandId, right);
      setState("saved");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Your answer could not be saved.");
      setState("asking");
    }
  }

  if (state === "saved") {
    return (
      <p className={styles.rating} role="status">
        Saved on that Machine only.
      </p>
    );
  }
  return (
    <div className={styles.rating} role="group" aria-label="Was this right?">
      <span title="Your answer is saved on this Machine with the Command and its last lines, secrets hidden. Nothing leaves the Machine.">
        Was this right?
      </span>
      <button type="button" className={styles.answer} disabled={state === "saving"} onClick={() => void rate(true)}>
        Yes
      </button>
      <button type="button" className={styles.answer} disabled={state === "saving"} onClick={() => void rate(false)}>
        No
      </button>
      <span className={styles.note}>Saves its last lines on that Machine, secrets hidden.</span>
      {error && (
        <span className={styles.error} role="alert">
          {error}
        </span>
      )}
    </div>
  );
}
