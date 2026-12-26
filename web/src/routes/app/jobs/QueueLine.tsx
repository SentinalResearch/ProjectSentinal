import { listSentence } from "../../../data/jobQueue";
import type { JobChange, JobView, MachineJobs } from "../../../data/jobs";
import page from "../page/Page.module.css";
import styles from "./Jobs.module.css";
import { dayClock } from "./JobRow";

/** What one Machine's queue does by itself, and how to change that (J3). */
export function QueueLine({
  list,
  machine,
  ready,
  now,
  busy,
  onChange,
  onOpen,
}: {
  list: MachineJobs;
  machine?: string;
  /** Its Jobs that could be approved. */
  ready: JobView[];
  now: number;
  busy: boolean;
  onChange: (change: JobChange) => void;
  onOpen: (ready: JobView[]) => void;
}) {
  const { queue, jobs } = list;
  if (!queue) return null;
  const runs = queue.list !== null && queue.list.ended === null;
  const sentence = listSentence(queue, jobs, now, dayClock);
  const where = machine ? ` on ${machine}` : "";
  // A Machine that starts nothing and has nothing to start needs no line.
  if (!sentence && !queue.hands_off && queue.notes.length === 0 && ready.length === 0) return null;
  return (
    <div className={styles.queue} role="group" aria-label={`Queue${where}`}>
      {machine && <span className={page.where}>{machine}</span>}
      {queue.hands_off && <p className={styles.queueState}>Hands off. Nothing starts by itself{where}.</p>}
      {sentence && <p>{sentence}</p>}
      {queue.notes.map((note) => <p key={note} className={styles.note}>{note}</p>)}
      <div className={styles.actions}>
        {ready.length > 0 && (
          <button type="button" className={page.action} disabled={busy} aria-label={`Run a list${where}`} onClick={() => onOpen(ready)}>
            {runs ? "Approve a new list" : "Run a list"}
          </button>
        )}
        {runs && (
          <button type="button" className={page.action} disabled={busy} aria-label={`End the list${where}`} onClick={() => onChange({ type: "END_JOB_LIST" })}>
            End the list
          </button>
        )}
        {(runs || queue.hands_off) && (
          <button
            type="button"
            className={page.action}
            disabled={busy}
            aria-label={`${queue.hands_off ? "Let the queue go on" : "Hands off"}${where}`}
            onClick={() => onChange({ type: "SET_HANDS_OFF", on: !queue.hands_off })}
          >
            {queue.hands_off ? "Let the queue go on" : "Hands off"}
          </button>
        )}
      </div>
    </div>
  );
}
