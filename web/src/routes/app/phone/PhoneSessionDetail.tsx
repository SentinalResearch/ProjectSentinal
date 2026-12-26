import { canAnswer as canAnswerPrompt, endSession } from "../../../data/actions";
import { ConfirmDialog } from "../../../components/ConfirmDialog";
import { StateIcon } from "../../../components/StateIcon";
import { lifecycle } from "../../../data/lifecycle";
import { SummaryLine } from "../SummaryLine";
import { Suggestions } from "../Suggestions";
import { SessionFailure } from "../FailureExplanation";
import { SessionRemoveActions } from "../SessionRemoveActions";
import { DotRow } from "../dashboard/Dots";
import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { AgentBadge } from "../../../components/AgentBadge";
import { CaptureBadge } from "../../../components/CaptureBadge";
import { AgentStateChip, SandboxBadge } from "../../../components/AgentStateChip";
import { dataAdapter } from "../../../data";
import { captureCapabilities, captureExplanation, captureOf, exitUnknown, logHint } from "../../../data/capture";
import { formatSessionDuration, healthColorSlug, lossOf, progressCount } from "../../../data/format";
import { useLiveData } from "../../../data/LiveDataContext";
import { estimateBasisText, estimateText } from "../../../data/estimate";
import type { Machine, Session } from "../../../data/types";
import { TerminalPane } from "../../../terminal/TerminalPane";
import { EventsList } from "../EventsList";
import { ReducedCapturePanel } from "../ReducedCapturePanel";
import { BackBar } from "./BackBar";
import { ConfirmSignalSheet } from "./ConfirmSignalSheet";
import { answer } from "./NeedsYouCard";
import { needsInterruptConfirm } from "./interrupt";
import shell from "./phone.module.css";
import styles from "./phoneSession.module.css";

const INTERRUPTIBLE = new Set(["RUNNING", "WAITING", "STALLED"]);

function ago(timestamp: number | undefined): string {
  if (timestamp === undefined) return "—";
  const seconds = Math.max(0, Math.round((Date.now() - timestamp) / 1000));
  if (seconds < 60) return `${seconds}s ago`;
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? `${minutes}m ago` : `${Math.floor(minutes / 60)}h ago`;
}

/** B3/B4/B5 on phones: the screen follows the Session's state, as a tapped push expects. */
export function PhoneSessionDetail() {
  const { id = "" } = useParams<{ id: string }>();
  const { machines, sessions, loading } = useLiveData();
  const session = sessions.find((candidate) => candidate.id === id);

  if (loading) return <div className={shell.page}>Loading…</div>;
  if (!session) return <MissingSession id={id} machines={machines} />;

  const machine = machines.find((candidate) => candidate.id === session.machine);
  return <SessionScreen session={session} machineName={machine?.name ?? session.machine} />;
}

function MissingSession({ id, machines }: { id: string; machines: Machine[] }) {
  const separator = id.lastIndexOf(":");
  const machineId = separator > 0 ? id.slice(0, separator) : undefined;
  const sessionNumber = separator > 0 ? id.slice(separator + 1) : id;
  const machine = machines.find((candidate) => candidate.id === machineId);
  const status = machine && machine.status !== "ONLINE" ? `Machine ${machine.status.toLowerCase()}` : "Session missing";
  return (
    <>
      <BackBar parentLabel="Sessions" parentPath="/app/overview" />
      <div className={shell.page}>
        <h1 className={styles.detailTitle}>Session {sessionNumber}</h1>
        <p>{machine ? `${machine.name} · ${status}` : `Machine ${machineId ?? "unknown"} is not enrolled or is no longer available.`}</p>
        <p className={styles.muted}>This link points to this exact Machine and never opens a same-numbered Session elsewhere.</p>
      </div>
    </>
  );
}

const ENDED = new Set(["COMPLETED", "FAILED", "INTERRUPTED"]);

const STATE_WORD: Record<string, string> = {
  CREATED: "Starting",
  IDLE: "Idle",
  RUNNING: "Running",
  WAITING: "Waiting for you",
  STALLED: "Stalled",
  COMPLETED: "Finished",
  FAILED: "Failed",
  INTERRUPTED: "Stopped",
};

function SessionScreen({ session, machineName }: { session: Session; machineName: string }) {
  const [sheetOpen, setSheetOpen] = useState(false);
  const [endOpen, setEndOpen] = useState(false);
  const { sessions } = useLiveData();
  const canEnd = captureCapabilities(captureOf(session)).canSendInput && !ENDED.has(session.state);

  // Opening a terminal marks it seen and reads its notifications.
  useEffect(() => {
    lifecycle.markSeen(session);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session.id, session.state, session.updatedAt]);
  const capture = captureOf(session);
  const capabilities = captureCapabilities(capture);
  const canInterrupt = capabilities.canSendInput && INTERRUPTIBLE.has(session.state);
  const waiting = session.state === "WAITING" && Boolean(session.prompt);
  const failed = session.state === "FAILED";

  // Reduced-capture Sessions never attach, so they otherwise never get a
  // fresh authoritative fetch from their owning worker — fields the control
  // projection omits (e.g. cwd) would never arrive without this.
  useEffect(() => {
    if (capture === "FULL") return;
    void dataAdapter.refreshSessionDetail(session.id);
  }, [session.id, capture]);

  function stop() {
    if (needsInterruptConfirm(session)) setSheetOpen(true);
    else void dataAdapter.sendSignal(session.id, "SIGINT");
  }

  return (
    <div className={styles.detail}>
      <BackBar parentLabel="Sessions" parentPath="/app/overview" />
      {failed && <FailureBand session={session} machineName={machineName} />}
      <div className={shell.page}>
        <header className={styles.detailHeader}>
          <span className={styles.overline}>
            {machineName}
            {session.project ? ` / ${session.project}` : ""}
          </span>
          <h1 className={styles.detailTitle}>{session.name}</h1>
          <div className={styles.badges}>
            <span className={styles.stateLine} data-state={session.state}>
              <StateIcon state={session.state} size={16} />
              {STATE_WORD[session.state] ?? session.state}
              {exitUnknown(session) ? " · exit code unknown" : ""}
            </span>
            <CaptureBadge capture={capture} origin={session.origin} />
            <SandboxBadge session={session} />
            {session.codingAgent && <AgentBadge agent={session.codingAgent} usage />}
            {session.health && (
              <span className={styles.healthBadge} style={{ color: `var(--s-${healthColorSlug(session.health.overall)}-fg)` }}>
                {session.health.overall}
              </span>
            )}
            <span className="mono">{formatSessionDuration(session)}</span>
          </div>
          {session.agentState && <AgentStateChip session={session} />}
          {session.command && <code className={`${styles.command} mono`}>{session.command}</code>}
          {capture !== "FULL" && (
            <p className={styles.muted} role="note">
              {captureExplanation(capture)}
            </p>
          )}
          {logHint(session) && <p className={styles.muted}>{logHint(session)}</p>}
        </header>

        {/* In the page, not stuck over it: it scrolls away with the header. */}
        <div className={styles.actions}>
          {capabilities.canAttach ? (
            <Link className={styles.primaryButton} to={`/app/sessions/${session.id}/terminal`}>
              Open terminal
            </Link>
          ) : (
            <span className={styles.muted}>No terminal for this capture</span>
          )}
          {canInterrupt && (
            <button type="button" className={styles.stopButton} onClick={stop}>
              Stop
            </button>
          )}
          {canEnd && (
            <button type="button" className={styles.endButton} onClick={() => setEndOpen(true)}>
              End terminal…
            </button>
          )}
          <SessionRemoveActions session={session} />
        </div>

        {session.summary && <SummaryLine summary={session.summary} />}
        <SessionFailure session={session} />
        <Suggestions session={session} />

        {waiting ? (
          <WaitingPanel session={session} canAnswer={canAnswerPrompt(session)} />
        ) : failed ? (
          <FailureDetail session={session} />
        ) : (
          <ProgressAndMetrics session={session} />
        )}

        {capture !== "FULL" && <ReducedCapturePanel session={session} showSummary={false} />}

        {session.health?.evidence && session.health.evidence.length > 0 && (
          <section aria-label="Health evidence" className={styles.evidence}>
            <span className={styles.overline}>Health evidence</span>
            <p>{session.health.evidence.slice(-4).join(" · ")}</p>
          </section>
        )}
        <EventsList events={session.events ?? []} />
      </div>

      <ConfirmDialog
        open={endOpen}
        overline={`End · ${machineName}`}
        question={`End ${session.name}?`}
        consequence="Sends Ctrl-C, then closes the terminal if it is still open. Its output is kept and it moves to Done."
        confirmLabel="End"
        onConfirm={() => {
          setEndOpen(false);
          const id = session.id;
          const live = () => {
            const state = sessions.find((entry) => entry.id === id)?.state;
            return state !== undefined && !ENDED.has(state);
          };
          void endSession(id, live).catch(() => undefined);
        }}
        onCancel={() => setEndOpen(false)}
      />
      <ConfirmSignalSheet
        open={sheetOpen}
        session={session}
        machineName={machineName}
        onClose={() => setSheetOpen(false)}
        onConfirm={() => {
          setSheetOpen(false);
          void dataAdapter.sendSignal(session.id, "SIGINT");
        }}
      />
    </div>
  );
}

function ProgressAndMetrics({ session }: { session: Session }) {
  const progress = session.progress;
  const percent = progress && progress.total > 0 ? Math.round((progress.current / progress.total) * 100) : undefined;
  const loss = lossOf(session);
  const metrics = session.metrics;
  // A cell with nothing to show is left out, as on desktop: an agent or a
  // web server has no loss and no GPU (Q13).
  const cells = [
    loss && { label: "Loss", value: String(loss.to), foot: loss.from !== undefined ? `from ${loss.from}` : "" },
    metrics?.gpuPct !== undefined && { label: "GPU", value: `${metrics.gpuPct} %`, foot: "" },
    metrics?.vramGB !== undefined && {
      label: "VRAM",
      value: `${metrics.vramGB}${metrics.vramTotalGB ? ` / ${metrics.vramTotalGB}` : ""} GB`,
      foot: "",
    },
    { label: "Last activity", value: ago(session.updatedAt), foot: "" },
  ].filter((cell) => !!cell);
  return (
    <>
      {percent !== undefined && progress && (
        <section aria-label="Progress" className={styles.progress}>
          <span className={styles.bigNumber}>
            {progress.inferred ? "≈ " : ""}
            {percent} %
          </span>
          {progressCount(progress) && <span className="mono">{progressCount(progress)}</span>}
          {estimateText(session.estimate) && (
            <span className={styles.muted} title={estimateBasisText(session.estimate)}>
              {estimateText(session.estimate)}
            </span>
          )}
          {progress.inferred && <span className={styles.guessNote}>Sentinal thinks · read off the screen</span>}
          <DotRow percent={percent} label={`${percent} percent done`} kind={progress.inferred ? "guess" : "measured"} />
        </section>
      )}
      <ul className={styles.metricGrid} aria-label="Metrics">
        {cells.map((cell) => (
          <li key={cell.label} className={styles.metricCell}>
            <span className={styles.overline}>{cell.label}</span>
            <span className={styles.metricValue}>{cell.value}</span>
            {cell.foot && <span className={styles.muted}>{cell.foot}</span>}
          </li>
        ))}
      </ul>
    </>
  );
}

function WaitingPanel({ session, canAnswer }: { session: Session; canAnswer: boolean }) {
  return (
    <section aria-label="Waiting for input" className={styles.waiting}>
      <span className={styles.waitingOverline}>Waiting for input</span>
      <div className={styles.promptBlock}>
        <span className={styles.overline}>Prompt</span>
        <span className={`${styles.bigPrompt} mono`}>{session.prompt}</span>
      </div>
      {canAnswer ? (
        <>
          <div className={styles.bigAnswers}>
            <button type="button" className={styles.bigAnswer} onClick={() => answer(session.id, "y")}>y</button>
            <button type="button" className={styles.bigAnswer} onClick={() => answer(session.id, "n")}>n</button>
          </div>
          <p className={styles.muted}>Sends the key and Enter to the session. Anything else needs the terminal.</p>
        </>
      ) : (
        <p className={styles.muted}>This capture is read-only; answer it where the program runs.</p>
      )}
    </section>
  );
}

function FailureBand({ session, machineName }: { session: Session; machineName: string }) {
  return (
    <div className={styles.failureBand} role="status">
      <strong>✕ FAILED · {machineName.toUpperCase()}</strong>
      <span>{session.result?.summary ?? (session.exitCode != null ? `Exited with code ${session.exitCode}` : "The run failed.")}</span>
    </div>
  );
}

function FailureDetail({ session }: { session: Session }) {
  const navigate = useNavigate();
  const [previous, setPrevious] = useState<string | null>(null);
  const result = session.result;
  const capture = captureOf(session);

  useEffect(() => {
    if (!session.command) return;
    let cancelled = false;
    dataAdapter
      .getHistory({ machine: session.machine, query: session.command, result: "ok" })
      .then((history) => {
        const match = history.find(
          (entry) => entry.ok === true && entry.command === session.command && entry.sessionId && entry.sessionId !== session.id,
        );
        if (!cancelled) setPrevious(match?.sessionId ?? null);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [session.command, session.id, session.machine]);

  return (
    <>
      {result && (
        <ul className={styles.statGrid} aria-label="Result">
          <li className={styles.metricCell}>
            <span className={styles.overline}>Failed</span>
            <span className={styles.metricValue}>{result.failed}</span>
          </li>
          <li className={styles.metricCell}>
            <span className={styles.overline}>Passed</span>
            <span className={styles.metricValue}>{result.passed}</span>
          </li>
          <li className={styles.metricCell}>
            <span className={styles.overline}>Time</span>
            <span className={styles.metricValue}>{result.duration}</span>
          </li>
        </ul>
      )}
      {capture === "FULL" && (
        <section aria-label="Last output" className={styles.lastOutput}>
          <span className={styles.overline}>Last output</span>
          <TerminalPane sessionId={session.id} session={session} height={180} showKeyBar={false} forceReadOnly />
        </section>
      )}
      {previous && (
        <button type="button" className={styles.outlineButton} onClick={() => navigate(`/app/sessions/${previous}`)}>
          See how it passed last time
        </button>
      )}
    </>
  );
}
