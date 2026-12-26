import { useEffect, useMemo, useState } from "react";
import { Link, useNavigate, useSearchParams } from "react-router-dom";

import { AgentBadge } from "../../../components/AgentBadge";
import { AgentStateChip } from "../../../components/AgentStateChip";
import { LearnTip } from "../../../components/LearnTip";
import { RunCards } from "../../../components/RunCards";
import { dataAdapter } from "../../../data";
import { useLiveData } from "../../../data/LiveDataContext";
import type { Machine, MachineMetricSample, Session } from "../../../data/types";
import { clockTime } from "../ConnectionLost";
import { InterruptConfirm } from "../InterruptConfirm";
import { MachinePanel } from "../MachinePanel";
import { PhoneDone } from "../phone/PhoneDone";
import { useShell } from "../shell/ShellContext";
import { DoneSection } from "./DoneSection";
import { DotField, DotRow } from "./Dots";
import { awayFeed } from "./feed";
import { NeedsYou } from "./NeedsYou";
import { headline, machineFact, runningRow, splitSessions, STATUS_WORD } from "./overview";
import { PageHeading, PageSection } from "../page/Page";
import styles from "../page/Page.module.css";

const LOAD_MS = 30_000;

/**
 * The first page, on desktop and phone: how many Sessions need you, the first
 * of them ready to answer, then what runs, the Machines, and what is idle or
 * done. `?machine=` narrows it to one Machine, `?needs=1` to what needs you.
 */
export function SessionsDashboard({ phone = false }: { phone?: boolean }) {
  const navigate = useNavigate();
  const shell = useShell();
  const [params] = useSearchParams();
  const { machines, terminals, hidden, loading, lostSince } = useLiveData();
  const lost = lostSince != null;
  const [interrupting, setInterrupting] = useState<Session | null>(null);
  // 6.1: only Sessions running an AI coding agent. A Session counts as one when
  // its Command started an agent or its screen showed an agent's menu, not by
  // command name alone (P6).
  const [agentsOnly, setAgentsOnly] = useState(false);
  const now = useClock();
  const load = useMachineLoad(machines);

  const scoped = machines.find((machine) => machine.id === params.get("machine"));
  const needsOnly = params.get("needs") === "1";
  const inScope = scoped ? terminals.filter((session) => session.machine === scoped.id) : terminals;
  const shown = agentsOnly ? inScope.filter((session) => session.codingAgent !== undefined || (session.promptOptions?.length ?? 0) > 0) : inScope;
  const parts = splitSessions(shown);
  const machineOf = (id: string) => machines.find((machine) => machine.id === id);
  const machineName = (id: string) => machineOf(id)?.name ?? id;
  const open = (id: string) => navigate(`/app/sessions/${encodeURIComponent(id)}`);
  const feed = useMemo(
    () => awayFeed(inScope, scoped ? [scoped] : machines),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [terminals, machines, scoped?.id],
  );

  if (loading) return <div className={`${styles.page} ${styles.enter}`}><PageHeading heavy="Loading" /></div>;

  const [heavy, light] = headline(parts.needs.length, parts.fine);
  return (
    <div className={`${styles.page} ${styles.enter}`} data-phone={phone || undefined}>
      {lost ? (
        <PageHeading heavy="Connection lost" light={`as of ${clockTime(lostSince)}`} />
      ) : scoped ? (
        <PageHeading heavy={scoped.name} light={scoped.status === "ONLINE" ? heavy.toLowerCase() : STATUS_WORD[scoped.status].toLowerCase()} />
      ) : (
        <PageHeading heavy={heavy} light={light} />
      )}
      {(scoped || needsOnly) && (
        <Link className={styles.all} to="/app/overview">
          {scoped ? "All Machines →" : "Show all →"}
        </Link>
      )}

      {/* Old questions stay readable, but an answer given now would go nowhere. */}
      <div className={styles.kept} data-lost={lost || undefined} inert={lost}>
        {parts.needs.length > 0 && (
          <NeedsYou
            sessions={parts.needs}
            machineName={machineName}
            // Under the desktop shell its card asks; elsewhere the dialog does.
            onInterrupt={(session) => (shell?.requestInterrupt ? shell.requestInterrupt(session) : setInterrupting(session))}
          />
        )}
      </div>
      {needsOnly && parts.needs.length === 0 && <p className={styles.empty}>Nothing needs you right now.</p>}

      {!needsOnly && (
        <div className={styles.kept} data-lost={lost || undefined}>
          <LearnTip phone={phone} onTry={shell ? () => shell.openPrompt() : undefined} />
          <RunCards sessions={inScope} />

          <PageSection
            name="Running"
            tools={
              <>
                <button
                  type="button"
                  className={styles.tool}
                  aria-pressed={agentsOnly}
                  aria-label="AI agents only"
                  title="Show only Sessions running an AI coding agent: the Command started one, or the screen showed its prompt or menu"
                  onClick={() => setAgentsOnly((only) => !only)}
                >
                  AI agents
                </button>
                <Link className={styles.tool} to="/app/split">
                  {phone ? "All terminals" : "Split view"}
                </Link>
              </>
            }
          >
            {parts.running.length === 0 && <p className={styles.empty}>{agentsOnly ? "No AI agents running." : "Nothing is running."}</p>}
            {parts.running.map((session) => (
              <Running key={session.id} session={session} machine={machineOf(session.machine)} showMachine={!scoped && machines.length > 1} now={now} />
            ))}
          </PageSection>

          {scoped ? (
            <MachinePanel machine={scoped} sessions={inScope} />
          ) : (
            <PageSection
              name="Machines"
              tools={
                <Link className={styles.tool} to="/app/machines">
                  Network map
                </Link>
              }
            >
              <div className={styles.machines}>
                {machines.map((machine) => (
                  <MachineTile key={machine.id} machine={machine} load={load[machine.id]} now={now} />
                ))}
              </div>
              {machines.length === 0 && (
                <p className={styles.empty}>
                  No Machines yet. <Link to="/app/machines">Add one</Link>
                </p>
              )}
            </PageSection>
          )}

          {parts.idle.length > 0 && (
            <PageSection name="Idle">
              <div className={styles.idle}>
                {parts.idle.map((session) => (
                  <Link key={session.id} to={`/app/sessions/${encodeURIComponent(session.id)}`} title={`On ${machineName(session.machine)}`}>
                    {session.name}
                  </Link>
                ))}
              </div>
            </PageSection>
          )}

          {phone ? (
            <PhoneDone sessions={inScope} machineName={machineName} now={now} />
          ) : (
            <DoneSection sessions={inScope} machineName={machineName} now={now} onOpen={open} />
          )}

          {!phone && feed.length > 0 && (
            <PageSection name="While you were away">
              <ol className={styles.feed}>
                {feed.map((item) => (
                  <li key={item.id}>
                    <button type="button" className={styles.feedItem} disabled={!item.sessionId} onClick={() => item.sessionId && open(item.sessionId)}>
                      <span className={styles.end}>{item.time.slice(0, 5)}</span>
                      <span className={styles.rowName}>{item.headline}</span>
                      <span className={styles.words}>{item.detail}</span>
                    </button>
                  </li>
                ))}
              </ol>
            </PageSection>
          )}

          {hidden.length > 0 && (
            <Link className={styles.all} to="/app/sessions/hidden">
              Hidden ({hidden.length}) →
            </Link>
          )}
        </div>
      )}

      <InterruptConfirm
        session={interrupting ?? undefined}
        machineName={interrupting ? machineName(interrupting.machine) : ""}
        onClose={() => setInterrupting(null)}
      />
    </div>
  );
}

export function Running({ session, machine, showMachine, now }: { session: Session; machine?: Machine; showMachine: boolean; now: number }) {
  const row = runningRow(session, machine, now);
  return (
    <Link className={styles.running} to={`/app/sessions/${encodeURIComponent(session.id)}`} data-away={(machine && machine.status !== "ONLINE") || undefined}>
      <span className={styles.runningName}>
        <span className={styles.rowName}>{session.name}</span>
        {session.codingAgent && <AgentBadge agent={session.codingAgent} />}
        {showMachine && machine && <span className={styles.where}>{machine.name}</span>}
      </span>
      <span className={styles.how}>
        {row.percent !== null ? (
          <DotRow percent={row.percent} label={row.label} kind={row.kind} />
        ) : session.agentState && session.state === "RUNNING" ? (
          <AgentStateChip session={session} compact />
        ) : (
          <span className={styles.words}>{row.words}</span>
        )}
      </span>
      <span className={styles.end}>{row.end}</span>
    </Link>
  );
}

function MachineTile({ machine, load, now }: { machine: Machine; load?: MachineMetricSample; now: number }) {
  const fact = machineFact(machine, load, now);
  return (
    <Link className={styles.machine} to={`/app/overview?machine=${encodeURIComponent(machine.id)}`} data-offline={machine.status !== "ONLINE" || undefined}>
      <span className={styles.machineName}>{machine.name}</span>
      <span className={styles.fact}>{fact.text}</span>
      <DotField percent={fact.percent} label={fact.percent === null ? "No current reading" : `${Math.round(fact.percent)} % of memory in use`} />
    </Link>
  );
}

/** Wall clock for the header, every 30 s. */
export function useClock(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

/** Each online Machine's most recent load sample, refreshed every 30 s. */
export function useMachineLoad(machines: Machine[]): Record<string, MachineMetricSample | undefined> {
  const [load, setLoad] = useState<Record<string, MachineMetricSample | undefined>>({});
  const ids = machines
    .filter((machine) => machine.status === "ONLINE")
    .map((machine) => machine.id)
    .join(",");
  useEffect(() => {
    let live = true;
    const fetchAll = () => {
      for (const id of ids.split(",").filter(Boolean)) {
        dataAdapter.machineInsights
          .metrics(id, "HOUR")
          .then((samples) => live && setLoad((previous) => ({ ...previous, [id]: samples.at(-1) })))
          .catch(() => undefined);
      }
    };
    fetchAll();
    const timer = setInterval(fetchAll, LOAD_MS);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [ids]);
  return load;
}
