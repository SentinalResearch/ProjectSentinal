import { useCallback, useEffect, useState } from "react";

import { Confirm } from "../../components/Confirm";
import { dataAdapter } from "../../data";
import type { AgentActivity } from "../../protocol/AgentActivity";
import type { AgentInfo } from "../../protocol/AgentInfo";
import type { CreatedAgent } from "../../protocol/CreatedAgent";
import { AgentForm, AgentKey } from "./AgentForm";
import { ago, CAN, LEVELS, levelWord, mayText } from "./agentLevels";
import page from "./page/Page.module.css";
import { PageSection } from "./page/Page";
import { PickList } from "./page/Parts";
import parts from "./page/Parts.module.css";

type Load =
  | { kind: "loading" }
  | { kind: "ready"; agents: AgentInfo[] }
  | { kind: "notControl" }
  | { kind: "error"; message: string };

const message = (error: unknown, fallback: string) => (error instanceof Error ? error.message : fallback);

/**
 * Settings → Agent access (Milestone 6.0): keys for AI agents such as Claude
 * Code. The control enforces each agent's level; no level can type into a
 * terminal, run a command, or read terminal output.
 */
export function AgentsTab() {
  const [load, setLoad] = useState<Load>({ kind: "loading" });
  const [chosen, setChosen] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [created, setCreated] = useState<CreatedAgent | null>(null);

  const reload = useCallback(async () => {
    try {
      setLoad({ kind: "ready", agents: await dataAdapter.agents.list() });
    } catch (error) {
      if ((error as { code?: string } | null)?.code === "NOT_CONTROL") setLoad({ kind: "notControl" });
      else setLoad({ kind: "error", message: message(error, "Could not load agents.") });
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  if (load.kind === "loading") return <PageSection name="Agent access"><p className={page.empty}>Loading…</p></PageSection>;
  if (load.kind === "notControl") {
    return (
      <PageSection name="Agent access">
        <p className={page.empty}>Agents are managed only on the control Machine. Open Settings there.</p>
      </PageSection>
    );
  }
  const agents = load.kind === "ready" ? load.agents : [];
  const agent = agents.find((entry) => entry.id === chosen) ?? agents[0];
  return (
    <>
      <PageSection
        name="Agent access"
        note="Each agent gets its own key, and you can take it away. No agent can type into a terminal, run commands, or read terminal output."
        tools={!adding && !created && <button type="button" className={parts.go} onClick={() => setAdding(true)}>Add an agent</button>}
      >
        <div className={parts.stack}>
          {created ? (
            <AgentKey
              created={created}
              onDone={() => {
                setChosen(created.agent.id);
                setCreated(null);
                void reload();
              }}
            />
          ) : adding && (
            <AgentForm
              onCreated={(made) => {
                setCreated(made);
                setAdding(false);
              }}
              onClose={() => setAdding(false)}
            />
          )}
          {load.kind === "error" && <p className={parts.problem} role="alert">{load.message}</p>}
          {load.kind === "ready" && agents.length === 0 && !adding && !created && <p className={page.empty}>No agents yet.</p>}
          {agent && (
            <PickList
              label="Agent"
              value={agent.id}
              options={agents.map((entry) => ({
                value: entry.id,
                title: entry.name,
                detail: `Added ${ago(entry.created_at)}`,
                side: (
                  <>
                    <span>{levelWord(entry.level)}</span>
                    <span className={parts.dim}>{entry.last_used_at ? `used ${ago(entry.last_used_at)}` : "never used"}</span>
                  </>
                ),
              }))}
              onChange={setChosen}
            />
          )}
        </div>
      </PageSection>
      {agent && <AgentAbout key={agent.id} agent={agent} onRevoked={() => void reload()} />}
    </>
  );
}

/** What one agent may do, what it did, and taking its key away. */
function AgentAbout({ agent, onRevoked }: { agent: AgentInfo; onRevoked: () => void }) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  async function revoke() {
    setAsking(false);
    setBusy(true);
    try {
      await dataAdapter.agents.revoke(agent.id);
      onRevoked();
    } catch (failure) {
      setProblem(message(failure, "Could not take its key away."));
      setBusy(false);
    }
  }
  return (
    <>
      <PageSection
        name={agent.name}
        note={LEVELS.find((entry) => entry.value === agent.level)?.may}
        tools={<button type="button" className={parts.linkStop} disabled={busy} onClick={() => setAsking(true)}>Take its key away…</button>}
      >
        {problem && <p className={parts.problem} role="alert">{problem}</p>}
        <table className={parts.table}>
          <thead>
            <tr>
              <th scope="col">What it can do</th>
              <th scope="col" className={parts.num}>Allowed</th>
            </tr>
          </thead>
          <tbody>
            {CAN.map((can) => {
              const may = mayText(can, agent.level);
              return (
                <tr key={can.what}>
                  <td>{can.what}</td>
                  <td className={`${parts.num} ${may === "Yes" ? "" : parts.soft}`}>{may}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </PageSection>
      <Activity agent={agent} />
      <Confirm
        open={asking}
        overline="Take a key away"
        question={`Take the key of ${agent.name} away?`}
        consequence="It stops working at once. What the agent wrote stays. To let it in again, add it again: it gets a new key."
        confirmLabel="Take it away"
        onConfirm={() => void revoke()}
        onCancel={() => setAsking(false)}
      />
    </>
  );
}

const FIRST = 20;

/** An agent's latest calls, kept by the control while it runs (6.0). */
function Activity({ agent }: { agent: AgentInfo }) {
  const [activity, setActivity] = useState<AgentActivity | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  useEffect(() => {
    let gone = false;
    dataAdapter.agents.activity(agent.id).then(
      (value) => !gone && setActivity(value),
      (failure: unknown) => !gone && setProblem(message(failure, "Could not load what it did.")),
    );
    return () => {
      gone = true;
    };
  }, [agent.id]);
  const total = Number(activity?.total_calls ?? 0);
  return (
    <PageSection name="What it did" note={activity && total > 0 ? `${total} ${total === 1 ? "call" : "calls"} since the control started.` : undefined}>
      {problem && <p className={parts.problem} role="alert">{problem}</p>}
      {activity?.calls.length === 0 && <p className={page.empty}>Nothing since the control started.</p>}
      {activity && activity.calls.length > 0 && (
        <>
          <table className={`${parts.table} ${parts.wide}`}>
            <thead>
              <tr>
                <th scope="col">When</th>
                <th scope="col">What it asked for</th>
                <th scope="col">Answer</th>
              </tr>
            </thead>
            <tbody>
              {activity.calls.slice(0, all ? undefined : FIRST).map((call, index) => (
                <tr key={`${call.at}-${index}`}>
                  <td className={parts.soft}>{ago(call.at)}</td>
                  <td className={parts.command}>{call.tool}</td>
                  <td className={call.outcome === "ALLOWED" ? undefined : parts.bad}>
                    {call.outcome === "ALLOWED" ? "Allowed" : `Refused: its level is ${levelWord(agent.level)}`}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {activity.calls.length > FIRST && (
            <button type="button" className={parts.link} onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${activity.calls.length}`}</button>
          )}
        </>
      )}
    </PageSection>
  );
}
