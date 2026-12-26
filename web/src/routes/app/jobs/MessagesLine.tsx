import { useState, type FormEvent } from "react";
import { Link } from "react-router-dom";

import { Input } from "../../../components/Input";
import { clockOf, messagesText, minutesOf } from "../../../data/jobMessages";
import type { JobChange, MachineJobs } from "../../../data/jobs";
import type { JobMessages } from "../../../protocol/JobMessages";
import page from "../page/Page.module.css";
import styles from "./Jobs.module.css";

/** When one Machine writes to the owner about its Jobs, and how to change that (J3.3). */
export function MessagesLine({ list, machine, busy, onChange }: {
  list: MachineJobs;
  machine: string;
  busy: boolean;
  /** Resolves to true when the Machine did it. */
  onChange: (change: JobChange) => Promise<boolean>;
}) {
  const [open, setOpen] = useState(false);
  const messages = list.queue?.messages;
  // A Machine on an older release writes nothing.
  if (!messages) return null;
  if (open) {
    return (
      <MessagesForm
        machine={machine}
        messages={messages}
        busy={busy}
        onSave={(next) => void onChange({ type: "SET_JOB_MESSAGES", messages: next }).then((saved) => saved && setOpen(false))}
        onClose={() => setOpen(false)}
      />
    );
  }
  return (
    <div className={styles.queue} role="group" aria-label={`Messages from ${machine}`}>
      <span className={page.where}>{machine}</span>
      <p className={styles.note}>{messagesText(messages)}</p>
      {!list.queue?.messages_reach && (
        <p className={styles.note}>
          Nothing can be sent yet. <Link to="/app/settings/notifications">Turn on notifications</Link> first.
        </p>
      )}
      <div className={styles.actions}>
        <button type="button" className={page.action} aria-label={`Change messages: ${machine}`} onClick={() => setOpen(true)}>
          Change messages
        </button>
      </div>
    </div>
  );
}

function MessagesForm({ machine, messages, busy, onSave, onClose }: {
  machine: string;
  messages: JobMessages;
  busy: boolean;
  onSave: (messages: JobMessages) => void;
  onClose: () => void;
}) {
  const [on, setOn] = useState({ evening: messages.evening !== null, morning: messages.morning !== null, remind: messages.remind_after !== null });
  const [evening, setEvening] = useState(clockOf(messages.evening ?? 21 * 60));
  const [morning, setMorning] = useState(clockOf(messages.morning ?? 8 * 60));
  const [hours, setHours] = useState(String(Math.round(((messages.remind_after ?? 120) / 60) * 100) / 100));
  const [problem, setProblem] = useState<string | null>(null);

  function submit(event: FormEvent) {
    event.preventDefault();
    const at = { evening: minutesOf(evening), morning: minutesOf(morning) };
    const after = Math.round(Number(hours.replace(",", ".")) * 60);
    if ((on.evening && at.evening === null) || (on.morning && at.morning === null)) {
      setProblem("Write the time as 21:00.");
    } else if (on.remind && !(after >= 1 && after <= 7 * 24 * 60)) {
      setProblem("Write the hours as a number, for example 2.");
    } else {
      setProblem(null);
      onSave({
        evening: on.evening ? at.evening : null,
        morning: on.morning ? at.morning : null,
        remind_after: on.remind ? after : null,
      });
    }
  }

  const check = (key: keyof typeof on, label: string) => (
    <label>
      <input type="checkbox" checked={on[key]} onChange={() => setOn({ ...on, [key]: !on[key] })} />
      {label}
    </label>
  );
  return (
    <form className={styles.form} aria-label={`Messages from ${machine}`} onSubmit={submit}>
      <p className={styles.note}>Questions from a job are always sent. Times are on the clock of {machine}.</p>
      <div className={styles.after}>
        {check("evening", "In the evening, if jobs wait and no list is approved")}
        {check("morning", "In the morning, what an approved list did")}
        {check("remind", "A reminder if you forget to press \"I'm done\"")}
      </div>
      <div className={styles.pair}>
        {on.evening && <Input label="Evening" type="time" value={evening} onChange={(event) => setEvening(event.target.value)} />}
        {on.morning && <Input label="Morning" type="time" value={morning} onChange={(event) => setMorning(event.target.value)} />}
        {on.remind && (
          <Input label="Remind me after, in hours" inputMode="decimal" hint="Counted while the GPU does nothing." value={hours} onChange={(event) => setHours(event.target.value)} />
        )}
      </div>
      {problem && <p className={styles.problem} role="alert">{problem}</p>}
      <div className={styles.actions}>
        <button type="submit" className={styles.primary} disabled={busy}>Save</button>
        <button type="button" className={page.action} onClick={onClose}>Close</button>
      </div>
    </form>
  );
}
