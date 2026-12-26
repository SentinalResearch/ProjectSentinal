import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";

import { AgentBadge } from "../../../components/AgentBadge";
import { AgentStateChip } from "../../../components/AgentStateChip";
import { PromptChoices } from "../../../components/PromptChoices";
import { answerPrompt, canAnswer, canInterrupt, noAnswerReason, offeredChoices } from "../../../data/actions";
import { failedCommandText, formatSessionFact } from "../../../data/format";
import { riskOf } from "../../../data/risk";
import type { Session } from "../../../data/types";
import { useSessionRemoval } from "../useSessionRemoval";
import styles from "./NeedsYou.module.css";

/** After an answer the next question takes this one's place: ignore taps this long, so a double tap cannot answer it. */
export const ANSWER_LOCK_MS = 800;

const WHY: Partial<Record<Session["state"], string>> = { WAITING: "waiting", FAILED: "failed", STALLED: "stalled" };

/** One question of one Session: the same Session asking again is a new question. */
function questionKey(session: Session): string {
  return `${session.id}\n${session.prompt ?? ""}`;
}

const why = (session: Session) => (session.failedCommand ? "failed" : WHY[session.state]);

function factOf(session: Session): string {
  if (session.failedCommand) return failedCommandText(session) ?? "";
  const fact = session.state === "FAILED" ? (session.result?.summary ?? formatSessionFact(session)) : formatSessionFact(session);
  return fact === "—" ? "" : fact;
}

/**
 * What needs you: one Session open and answerable, the rest in a list beside
 * it. Answer one and the next takes its place.
 */
export function NeedsYou({
  sessions,
  machineName,
  onInterrupt,
}: {
  /** Already in order (`orderNeeds`); not empty. */
  sessions: Session[];
  machineName: (id: string) => string;
  onInterrupt: (session: Session) => void;
}) {
  // The open one stays open while it still needs you, whatever else arrives.
  const [current, setCurrent] = useState(sessions[0].id);
  const focus = sessions.find((session) => session.id === current) ?? sessions[0];
  if (focus.id !== current) setCurrent(focus.id);
  // The question you opened the page on or chose yourself; any other one arrived by itself.
  const expected = useRef(questionKey(focus));
  const top = useRef<HTMLElement>(null);
  const key = questionKey(focus);

  return (
    <section ref={top} className={styles.needs} aria-label="Needs you">
      <FocusedNeed
        key={key}
        session={focus}
        machineName={machineName(focus.machine)}
        arrived={key !== expected.current}
        onInterrupt={() => onInterrupt(focus)}
      />
      {sessions.length > 1 && (
        <div className={styles.queue} role="group" aria-label="Choose one">
          {sessions.map((session) => (
            <button
              key={session.id}
              type="button"
              className={styles.queued}
              aria-pressed={session.id === focus.id}
              onClick={() => {
                expected.current = questionKey(session);
                setCurrent(session.id);
                // On a phone the open one is above the list, out of view.
                top.current?.scrollIntoView?.({ block: "nearest" });
              }}
            >
              <span className={styles.queuedName}>{session.name}</span>
              <span className={styles.queuedWhy}>
                {why(session)} · {(session.state === "WAITING" && session.prompt) || factOf(session) || machineName(session.machine)}
              </span>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

function FocusedNeed({
  session,
  machineName,
  arrived,
  onInterrupt,
}: {
  session: Session;
  machineName: string;
  /** It took another question's place by itself, so it starts locked. */
  arrived: boolean;
  onInterrupt: () => void;
}) {
  const removal = useSessionRemoval();
  const [locked, setLocked] = useState(arrived);
  useEffect(() => {
    if (!locked) return;
    const timer = setTimeout(() => setLocked(false), ANSWER_LOCK_MS);
    return () => clearTimeout(timer);
  }, [locked]);
  const href = `/app/sessions/${encodeURIComponent(session.id)}`;
  const answerable = session.state === "WAITING" && canAnswer(session);
  const choices = answerable && offeredChoices(session).length > 0;
  const risk = answerable && !choices ? riskOf(`${session.prompt ?? ""} ${session.command ?? ""}`) : null;
  const reason = noAnswerReason(session);
  const said = session.state === "WAITING" ? (session.prompt ?? "Waiting for input") : factOf(session);
  const answer = (key: "y" | "n") => {
    if (locked) return;
    setLocked(true);
    void answerPrompt(session.id, key);
  };

  return (
    <article className={styles.focus} aria-label={session.name}>
      <header>
        <p className={styles.meta}>
          <span>
            <span className={styles.state}>{why(session)}</span>
            {session.runningFor ? ` ${session.runningFor}` : ""}, {machineName}
          </span>
          {session.codingAgent && <AgentBadge agent={session.codingAgent} />}
        </p>
        <h2 className={styles.name}>
          <Link to={href}>{session.name}</Link>
        </h2>
      </header>
      <div className={styles.screen}>
        {session.command && <p className={styles.command}>$ {session.command}</p>}
        {said && <p className={styles.said}>{said}</p>}
      </div>
      {session.agentState && <AgentStateChip session={session} />}
      {risk && (
        <p className={styles.note} role="note">
          This {risk}.
        </p>
      )}
      {reason && <p className={styles.quietNote}>{reason}</p>}
      {choices && (
        // Its answers arrive locked too: a stray second tap must not pick one.
        <div className={styles.choices} inert={locked ? true : undefined}>
          <PromptChoices session={session} />
        </div>
      )}
      {removal.error && (
        <p className={styles.note} role="alert">
          {removal.error}
        </p>
      )}
      <div className={styles.actions}>
        {answerable && !choices && (
          <span className={styles.answers}>
            {/* aria-disabled, not disabled: keyboard focus stays put while it is locked. */}
            <button type="button" className={risk ? styles.key : styles.yes} aria-disabled={locked} onClick={() => answer("y")} aria-label={`Answer y to ${session.name}`}>
              y
            </button>
            <button type="button" className={styles.key} aria-disabled={locked} onClick={() => answer("n")} aria-label={`Answer n to ${session.name}`}>
              n
            </button>
          </span>
        )}
        <Link className={styles.action} to={href}>
          Open terminal →
        </Link>
        {session.state === "STALLED" && canInterrupt(session) && (
          <button type="button" className={styles.action} onClick={onInterrupt}>
            Kill…
          </button>
        )}
        {session.state === "FAILED" && session.command && (
          <Link className={styles.action} to={`/app/history?${new URLSearchParams({ q: session.command, result: "ok" }).toString()}`}>
            Last passing run
          </Link>
        )}
        {session.state === "FAILED" && (
          <button type="button" className={styles.action} disabled={removal.busy} onClick={() => void removal.hide([session.id])} aria-label={`Hide ${session.name}`}>
            Hide
          </button>
        )}
      </div>
    </article>
  );
}
