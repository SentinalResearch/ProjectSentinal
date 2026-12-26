import { useState } from "react";

import { clockOf, minutesOf } from "../../data/jobMessages";
import type { JobMessages as Messages } from "../../protocol/JobMessages";
import { useLiveData } from "../../data/LiveDataContext";
import { useJobs } from "./jobs/useJobs";
import { PageSection } from "./page/Page";
import { Row, Switch } from "./page/Parts";
import parts from "./page/Parts.module.css";

const USUAL = { evening: 21 * 60, morning: 8 * 60, remind_after: 120 };
const hoursOf = (minutes: number) => String(Math.round((minutes / 60) * 100) / 100);

/** When each Machine writes to the owner about its Jobs (J3.3). A Machine on an older release writes nothing. */
export function JobMessages() {
  const { machines } = useLiveData();
  const { lists, error, busy, change } = useJobs();
  const writers = (lists ?? []).flatMap(({ machineId, queue }) => (queue?.messages ? [{ machineId, messages: queue.messages, reach: queue.messages_reach }] : []));
  if (writers.length === 0) return null;
  const nameOf = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;
  return (
    <PageSection name="Jobs" note="Questions about a job are always sent.">
      <div className={parts.stack}>
        {error && <p className={parts.problem} role="alert">{error}</p>}
        {writers.some(({ reach }) => !reach) && <p>Nothing can be sent yet. Turn on a device above first.</p>}
        {writers.map(({ machineId, messages }) => (
          <MachineMessages
            // Its fields start again from what the Machine keeps.
            key={`${machineId}:${JSON.stringify(messages)}`}
            machine={nameOf(machineId)}
            messages={messages}
            busy={busy}
            onSave={(next) => void change(machineId, { type: "SET_JOB_MESSAGES", messages: next })}
          />
        ))}
      </div>
    </PageSection>
  );
}

function MachineMessages({ machine, messages, busy, onSave }: { machine: string; messages: Messages; busy: boolean; onSave: (messages: Messages) => void }) {
  const [text, setText] = useState({
    evening: clockOf(messages.evening ?? USUAL.evening),
    morning: clockOf(messages.morning ?? USUAL.morning),
    remind_after: hoursOf(messages.remind_after ?? USUAL.remind_after),
  });
  const [problem, setProblem] = useState<string | null>(null);
  type Key = keyof typeof text;

  function valueOf(key: Key): number | null {
    if (key !== "remind_after") return minutesOf(text[key]);
    const after = Math.round(Number(text[key].replace(",", ".")) * 60);
    return after >= 1 && after <= 7 * 24 * 60 ? after : null;
  }
  function save(key: Key, on: boolean) {
    const value = valueOf(key);
    if (on && value === null) {
      setProblem(key === "remind_after" ? "Write the hours as a number, for example 2." : "Write the time as 21:00.");
      return;
    }
    setProblem(null);
    const next = { ...messages, [key]: on ? value : null };
    if (next[key] !== messages[key]) onSave(next);
  }

  const row = (key: Key, title: string, detail: string, field: string) => {
    const on = messages[key] !== null;
    return (
      <Row title={title} detail={detail}>
        {on && (
          <label className={parts.inline}>
            {key === "remind_after" && <span>Hours</span>}
            <input
              className={parts.time}
              type={key === "remind_after" ? "text" : "time"}
              size={key === "remind_after" ? 4 : undefined}
              inputMode={key === "remind_after" ? "decimal" : undefined}
              aria-label={field}
              value={text[key]}
              onChange={(event) => setText({ ...text, [key]: event.target.value })}
              onBlur={() => save(key, true)}
              onKeyDown={(event) => event.key === "Enter" && save(key, true)}
            />
          </label>
        )}
        <Switch label={title} on={on} disabled={busy} onChange={(next) => save(key, next)} />
      </Row>
    );
  };
  return (
    <div role="group" aria-label={`Messages from ${machine}`}>
      <p className={parts.dim}>From {machine}, on its clock.</p>
      <div className={parts.rows}>
        {row("evening", "In the evening", "If jobs wait and no list is approved.", "Evening")}
        {row("morning", "In the morning", "What an approved list did.", "Morning")}
        {row("remind_after", "If you forget \"I'm done\"", "Counted while the GPU does nothing.", "Remind me after, in hours")}
      </div>
      {problem && <p className={parts.problem} role="alert">{problem}</p>}
    </div>
  );
}
