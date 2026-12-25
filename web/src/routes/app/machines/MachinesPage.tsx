import { useCallback, useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { MockBadge } from "../../../components/MockBadge";
import { dataAdapter } from "../../../data";
import { formatSessionFact, needsAttention, FINISHED_STATES } from "../../../data/format";
import { useLiveData } from "../../../data/LiveDataContext";
import type { Machine, Session } from "../../../data/types";
import { useIsPhone } from "../../../hooks/useViewport";
import type { RegistryMachine } from "../../../protocol/RegistryMachine";
import { AddMachineDialog } from "../AddMachineDialog";
import { Running, useClock, useMachineLoad } from "../dashboard/SessionsDashboard";
import { MachinePanel } from "../MachinePanel";
import { Page, PageHeading, PageSection } from "../page/Page";
import page from "../page/Page.module.css";
import { PairingRequestsCard } from "../PairingRequestsCard";
import { networkNodes, type NetworkNode } from "./network";
import { NetworkMap } from "./NetworkMap";
import styles from "./MachinesPage.module.css";

/** "3 Machines" and, lightly, how many of them answer. */
function headline(nodes: NetworkNode[]): [string, string] {
  const online = nodes.filter((node) => node.link !== "down").length;
  const heavy = `${nodes.length} Machine${nodes.length === 1 ? "" : "s"}`;
  return [heavy, online === nodes.length ? "all online" : `${online} online`];
}

/** /app/machines: every Machine on a map of how they are linked, and the chosen one in full below it. */
export function MachinesPage() {
  const phone = useIsPhone();
  const [params, setParams] = useSearchParams();
  const { machines, terminals, loading } = useLiveData();
  // Null when this daemon is not a control: there is nothing to add Machines to.
  const [registry, setRegistry] = useState<RegistryMachine[] | null>(null);
  const [adding, setAdding] = useState(false);
  const load = useMachineLoad(machines);
  const now = useClock();

  const reload = useCallback(async () => {
    try {
      setRegistry(await dataAdapter.registry.list());
    } catch {
      setRegistry(null);
    }
  }, []);
  useEffect(() => {
    void reload();
  }, [reload, machines.length]);

  if (loading) return <Page><PageHeading heavy="Machines" /></Page>;

  const nodes = networkNodes(machines, registry ?? [], terminals);
  const chosen =
    nodes.find((node) => node.machine.id === params.get("machine")) ?? nodes.find((node) => node.needs > 0) ?? nodes[0];
  const [heavy, light] = headline(nodes);

  return (
    <Page>
      <PageHeading heavy={nodes.length === 0 ? "No Machines" : heavy} light={nodes.length === 0 ? "yet" : light} compact />
      <div className={styles.tools}>
        {registry !== null && (
          <button type="button" className={page.action} onClick={() => setAdding(true)}>
            Add a Machine →
          </button>
        )}
        <Link className={page.action} to="/app/settings/machines">
          Rename or revoke →
        </Link>
        <MockBadge />
      </div>
      <PairingRequestsCard />

      {nodes.length > 0 && (
        <NetworkMap
          nodes={nodes}
          load={load}
          now={now}
          phone={phone}
          selected={chosen?.machine.id}
          onSelect={(id) => setParams({ machine: id }, { replace: true })}
        />
      )}
      {chosen && (
        <PageSection name={chosen.machine.name}>
          <MachineSessions machine={chosen.machine} sessions={terminals} now={now} />
          <MachinePanel key={chosen.machine.id} machine={chosen.machine} sessions={terminals.filter((session) => session.machine === chosen.machine.id)} />
        </PageSection>
      )}
      {adding && <AddMachineDialog onClose={() => setAdding(false)} onConnected={() => void reload()} />}
    </Page>
  );
}

/** What is open on one Machine, the ones that need you first. */
function MachineSessions({ machine, sessions, now }: { machine: Machine; sessions: Session[]; now: number }) {
  const open = sessions.filter((session) => session.machine === machine.id && (needsAttention(session) || !FINISHED_STATES.has(session.state)));
  if (open.length === 0) return <p className={page.empty}>Nothing is open here.</p>;
  return (
    <div className={styles.sessions} role="group" aria-label={`Sessions on ${machine.name}`}>
      {open.filter(needsAttention).map((session) => (
        <Link key={session.id} className={page.running} to={`/app/sessions/${encodeURIComponent(session.id)}`}>
          <span className={page.runningName}>
            <span className={page.rowName}>{session.name}</span>
          </span>
          <span className={`${page.how} ${page.words} ${styles.need}`}>{session.prompt ?? formatSessionFact(session)}</span>
          <span className={`${page.end} ${styles.need}`}>{session.state.toLowerCase()}</span>
        </Link>
      ))}
      {open.filter((session) => !needsAttention(session)).map((session) => (
        <Running key={session.id} session={session} machine={machine} showMachine={false} now={now} />
      ))}
    </div>
  );
}
