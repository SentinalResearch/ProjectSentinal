import { useEffect, useId, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";

import { PromptChoices } from "../../components/PromptChoices";
import { answerPrompt, canAnswer, offeredChoices } from "../../data/actions";
import { AGENT_STATUS_WORD, agentPercent, agentProgressParts, reporterName } from "../../data/agentState";
import { needsAttention } from "../../data/format";
import { useLiveData } from "../../data/LiveDataContext";
import type { Machine, Session } from "../../data/types";
import { DotRow } from "./dashboard/Dots";
import { Choices, Page, PageHeading } from "./page/Page";
import page from "./page/Page.module.css";
import styles from "./AgentsPage.module.css";

/** The four filters of the Agents view (6.5). */
export type AgentFilter = "all" | "needs" | "working" | "done";

const FILTERS: { key: AgentFilter; label: string }[] = [
  { key: "all", label: "All" },
  { key: "needs", label: "Needs you" },
  { key: "working", label: "Working" },
  { key: "done", label: "Done" },
];

type Bucket = Exclude<AgentFilter, "all"> | "idle";

/** Where an agent belongs: a question or a blocked report needs you. */
function bucket(session: Session): Bucket {
  if (needsAttention(session) || session.agentState?.status === "BLOCKED") return "needs";
  if (session.agentState?.status === "DONE" || session.state === "COMPLETED") return "done";
  if (session.state === "RUNNING") return "working";
  return "idle";
}

const RANK: Record<Bucket, number> = { needs: 0, working: 1, done: 2, idle: 3 };

/** A Session counts as an agent when Sentinal detected one or it reported itself. */
function isAgent(session: Session): boolean {
  return !session.dismissed && Boolean(session.codingAgent || session.agentState);
}

export interface AgentGroup {
  label: string;
  sessions: Session[];
}

/** Agents grouped by Project, then by folder; groups and rows that need you first. */
export function agentGroups(sessions: Session[], filter: AgentFilter): AgentGroup[] {
  const groups = new Map<string, Session[]>();
  for (const session of sessions.filter(isAgent)) {
    if (filter !== "all" && bucket(session) !== filter) continue;
    const label = session.project ?? session.cwd ?? "Other";
    groups.set(label, [...(groups.get(label) ?? []), session]);
  }
  const best = (list: Session[]) => Math.min(...list.map((s) => RANK[bucket(s)]));
  return [...groups.entries()]
    .map(([label, list]) => ({ label, sessions: [...list].sort((l, r) => RANK[bucket(l)] - RANK[bucket(r)]) }))
    .sort((left, right) => best(left.sessions) - best(right.sessions) || left.label.localeCompare(right.label));
}

function useNow(everyMs = 30_000): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), everyMs);
    return () => window.clearInterval(timer);
  }, [everyMs]);
  return now;
}

/** /app/agents: every agent on every Machine (6.5). */
export function AgentsPage() {
  const { terminals, machines } = useLiveData();
  const [params, setParams] = useSearchParams();
  const now = useNow();
  const shown = params.get("show");
  const filter: AgentFilter = FILTERS.some((f) => f.key === shown) ? (shown as AgentFilter) : "all";
  return (
    <AgentsView
      sessions={terminals}
      machines={machines}
      now={now}
      filter={filter}
      onFilter={(next) => setParams(next === "all" ? {} : { show: next }, { replace: true })}
    />
  );
}

export function AgentsView({
  sessions,
  machines,
  now,
  filter,
  onFilter,
}: {
  sessions: Session[];
  machines: Machine[];
  now: number;
  filter: AgentFilter;
  onFilter: (filter: AgentFilter) => void;
}) {
  const all = sessions.filter(isAgent);
  const groups = agentGroups(sessions, filter);
  const count = (key: AgentFilter) => (key === "all" ? all.length : all.filter((s) => bucket(s) === key).length);
  const needs = count("needs");
  const machineName = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;

  return (
    <Page>
      <PageHeading
        heavy={all.length === 0 ? "No agents" : `${all.length} agent${all.length === 1 ? "" : "s"}`}
        light={needs > 0 ? `${needs} need${needs === 1 ? "s" : ""} you` : undefined}
      />
      <Choices label="Show" value={filter} options={FILTERS.map(({ key, label }) => ({ value: key, label, count: count(key) }))} onChange={onFilter} />

      {groups.length === 0 ? (
        <div className={styles.empty}>
          <p>{all.length === 0 ? "No agents here yet." : "No agents here right now."}</p>
          {all.length === 0 && (
            <p className={styles.muted}>
              Run Claude Code, Codex or any agent in a Sentinal terminal. It can report its task with{" "}
              <code>sentinal agent-state</code>, and a script can print <code>::sentinal task</code> lines.
            </p>
          )}
        </div>
      ) : (
        groups.map((group) => (
          <section key={group.label} aria-label={group.label}>
            {group.sessions.map((session) => (
              <AgentRow key={session.id} session={session} group={group.label} machineName={machineName(session.machine)} now={now} />
            ))}
          </section>
        ))
      )}
    </Page>
  );
}

function AgentRow({ session, group, machineName, now }: { session: Session; group: string; machineName: string; now: number }) {
  const navigate = useNavigate();
  const titleId = `agent-${useId()}`;
  const state = session.agentState;
  const who = reporterName(session.codingAgent);
  const parts = state ? agentProgressParts(state, who, now) : {};
  const percent = agentPercent(state);
  const answerable = canAnswer(session);
  const choices = answerable && offeredChoices(session).length > 0;
  const open = () => navigate(`/app/sessions/${encodeURIComponent(session.id)}`);
  const statusWord = state ? AGENT_STATUS_WORD[state.status] : session.state === "WAITING" ? "waiting" : session.state.toLowerCase();
  const said = session.state === "WAITING" && session.prompt ? session.prompt : state?.detail;

  return (
    <article className={styles.agent} aria-labelledby={titleId} data-bucket={bucket(session)}>
      <div className={styles.body}>
        <p className={styles.meta}>
          <span className={styles.status}>{statusWord}</span> {who} on {machineName}, {group}
        </p>
        <h2 className={styles.task} id={titleId}>
          <button type="button" onClick={open}>
            {parts.task ?? session.name}
          </button>
        </h2>
        {said && <p className={styles.said}>{said}</p>}
        {choices && (
          <div className={styles.choices}>
            <PromptChoices session={session} />
          </div>
        )}
      </div>
      <div className={styles.progress}>
        {percent !== undefined && <DotRow percent={percent} kind="reported" label={`${who} says ${percent} % done`} />}
        {(percent !== undefined || parts.steps) && (
          <p title={`Reported by ${who}, not measured by Sentinal`}>
            {[percent !== undefined && `${percent} %`, parts.steps].filter(Boolean).join(", ")}, says {who}
          </p>
        )}
        {parts.said && <p>{parts.said}</p>}
        {/* Sentinal's own numbers: its pace, and the time on this task. */}
        {parts.pace && <p>{parts.pace}</p>}
        {parts.onTask && <p>{parts.onTask}</p>}
      </div>
      <div className={styles.actions}>
        {answerable && !choices && (
          <>
            <button type="button" className={styles.yes} onClick={() => void answerPrompt(session.id, "y")} aria-label={`Answer y to ${session.name}`}>
              y
            </button>
            <button type="button" className={styles.no} onClick={() => void answerPrompt(session.id, "n")} aria-label={`Answer n to ${session.name}`}>
              n
            </button>
          </>
        )}
        <button type="button" className={page.action} onClick={open} aria-label={`Open ${session.name}`}>
          Open →
        </button>
      </div>
    </article>
  );
}
