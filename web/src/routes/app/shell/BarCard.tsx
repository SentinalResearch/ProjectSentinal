import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";

import { dataAdapter } from "../../../data";
import { answerPrompt, canAnswer, endSession, offeredChoices } from "../../../data/actions";
import { interruptTarget } from "../../../data/format";
import { inboxItems, lifecycle, useLifecycle } from "../../../data/lifecycle";
import { useLiveData } from "../../../data/LiveDataContext";
import type { Session } from "../../../data/types";
import styles from "./BarCard.module.css";
import { IslandInbox } from "./IslandInbox";
import { usePopup } from "./usePopup";

const NOTICE_WORD: Partial<Record<Session["state"], string>> = {
  FAILED: "failed",
  STALLED: "stalled",
  WAITING: "is waiting",
  COMPLETED: "finished",
  INTERRUPTED: "stopped",
};

const FINISHED: ReadonlySet<string> = new Set(["COMPLETED", "FAILED", "INTERRUPTED"]);

/**
 * The card under the top bar, one thing at a time: a Kill… to confirm, the
 * inbox, or the newest notification. New ones show for a few seconds, then
 * tuck into the inbox (still unread); hovering holds the current one.
 */
export function BarCard({
  interrupting,
  ending,
  onCloseInterrupt,
  inboxOpen,
  onCloseInbox,
  quiet,
}: {
  /** A Kill… waiting for confirmation: asks before sending Ctrl-C. */
  interrupting: Session | null;
  /** The confirm ends the terminal (Ctrl-C, then close its shell) instead of only Ctrl-C. */
  ending: boolean;
  onCloseInterrupt?: () => void;
  inboxOpen: boolean;
  onCloseInbox: () => void;
  /** The page already shows what is new: notifications go straight to the inbox. */
  quiet: boolean;
}) {
  const navigate = useNavigate();
  const { machines, sessions, terminals, loading } = useLiveData();
  const life = useLifecycle();
  const [hovering, setHovering] = useState(false);
  const popup = usePopup(inboxItems(terminals, life), !loading, hovering);
  const current = quiet ? undefined : popup.current;
  const asking = current && current.session.state === "WAITING" && canAnswer(current.session) && offeredChoices(current.session).length === 0 ? current.session : undefined;
  const notice = current && !asking ? current : undefined;
  const machineName = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;
  const latestSessions = useRef(sessions);
  latestSessions.current = sessions;
  const stillLive = (id: string) => {
    const state = latestSessions.current.find((session) => session.id === id)?.state;
    return state !== undefined && !FINISHED.has(state);
  };
  if (!interrupting && !inboxOpen && !current) return null;

  return (
    <div
      className={styles.drop}
      data-inbox={(inboxOpen && !interrupting) || undefined}
      onMouseEnter={() => setHovering(true)}
      onMouseLeave={() => setHovering(false)}
    >
        {interrupting ? (
          <IslandConfirm
            session={interrupting}
            machineName={machineName(interrupting.machine)}
            ending={ending}
            stillLive={() => stillLive(interrupting.id)}
            onClose={() => onCloseInterrupt?.()}
          />
        ) : inboxOpen ? (
          <IslandInbox terminals={terminals} machineName={machineName} onClose={onCloseInbox} />
        ) : notice ? (
          <span className={styles.notice} role="status" aria-label={`New: ${notice.session.name}`} data-popup={notice.id}>
            <span className={styles.dot} data-state={notice.session.state} aria-hidden="true" />
            <button
              type="button"
              className={styles.noticeText}
              onClick={() => {
                lifecycle.markRead([notice.id]);
                navigate(`/app/sessions/${encodeURIComponent(notice.session.id)}`);
              }}
            >
              <span className={styles.noticeName}>
                {notice.session.name} {notice.session.failedCommand ? "failed" : (NOTICE_WORD[notice.session.state] ?? "")}
              </span>
              <span className={styles.noticeMeta}>{machineName(notice.session.machine)}</span>
            </button>
            <button
              type="button"
              className={styles.noticeOpen}
              onClick={() => {
                lifecycle.markRead([notice.id]);
                navigate(`/app/sessions/${encodeURIComponent(notice.session.id)}`);
              }}
            >
              Open →
            </button>
            <button
              type="button"
              className={styles.answerLater}
              onClick={() => popup.dismiss(notice.id)}
              aria-label={`Close, keep ${notice.session.name} in the inbox`}
              title="Close (stays in the inbox)"
            >
              ×
            </button>
          </span>
        ) : asking && current ? (
      <span className={styles.answer} role="group" aria-label={`${asking.name} asks`} data-popup={current.id}>
        <button type="button" className={styles.answerName} onClick={() => navigate(`/app/sessions/${asking.id}`)}>
          {`${asking.name} asks`}
        </button>
        <span className={styles.answerPrompt}>{asking.prompt}</span>
        <button type="button" className={styles.answerYes} onClick={() => void answerPrompt(asking.id, "y")} aria-label={`y, answer ${asking.name}`}>
          y
        </button>
        <button type="button" className={styles.answerNo} onClick={() => void answerPrompt(asking.id, "n")} aria-label={`n, answer ${asking.name}`}>
          n
        </button>
        <button
          type="button"
          className={styles.answerLater}
          onClick={() => popup.dismiss(current.id)}
          aria-label={`Not now, keep ${asking.name} in the list`}
          title="Not now"
        >
          ×
        </button>
      </span>
        ) : null}
    </div>
  );
}

/**
 * Kill… confirmed in place (nothing interrupts on one click). Focus starts on
 * Cancel, the safe choice; Escape cancels.
 */
function IslandConfirm({
  session,
  machineName,
  ending,
  stillLive,
  onClose,
}: {
  session: Session;
  machineName: string;
  ending: boolean;
  stillLive: () => boolean;
  onClose: () => void;
}) {
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    cancel.current?.focus();
  }, [session.id]);
  const target = interruptTarget(session);
  const question = ending ? `End ${session.name}?` : `Send Ctrl-C to ${target}?`;
  return (
    <span
      className={styles.confirm}
      data-ending={ending || undefined}
      role="alertdialog"
      aria-label={question}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.stopPropagation();
          onClose();
        }
      }}
    >
      <span className={styles.confirmQuestion}>{question}</span>
      <span className={styles.confirmDetail}>
        {ending ? `Ctrl-C, then closes the terminal on ${machineName}. Its output is kept.` : target === session.name ? `on ${machineName}` : `in ${session.name}, on ${machineName}`}
      </span>
      <button ref={cancel} type="button" className={styles.confirmCancel} onClick={onClose}>
        {ending ? "Keep running" : "Cancel"}
      </button>
      <button
        type="button"
        className={styles.confirmKill}
        onClick={() => {
          if (ending) void endSession(session.id, stillLive).catch(() => undefined);
          else void dataAdapter.sendSignal(session.id, "SIGINT");
          onClose();
        }}
      >
        {ending ? "End" : "Send Ctrl-C"}
      </button>
    </span>
  );
}
