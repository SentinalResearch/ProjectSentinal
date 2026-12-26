import { useEffect, useState, type FormEvent } from "react";
import { Link } from "react-router-dom";

import { Confirm } from "../../components/Confirm";
import { Input } from "../../components/Input";
import { dataAdapter } from "../../data";
import { useLiveData } from "../../data/LiveDataContext";
import type { Machine, MachineInsight, MachineMetricSample } from "../../data/types";
import { FINISHED_STATES } from "../../data/format";
import type { RegistryMachine } from "../../protocol/RegistryMachine";
import { ControlReleaseCard } from "./ControlReleaseCard";
import { DotRow } from "./dashboard/Dots";
import { find, formatValue, pathText } from "./health-view";
import { gigabytes, since } from "./machineText";
import page from "./page/Page.module.css";
import { PageSection } from "./page/Page";
import { Facts } from "./page/Parts";
import parts from "./page/Parts.module.css";
import { WorkerUpdatesCard } from "./WorkerUpdatesCard";

const REFRESH_MS = 5_000;
const ROLE = { CONTROL: "The control", WORKER: "Worker" } as const;

/** What one Machine says about itself, read again while it is on screen. Older answers stay when one fails. */
function useMachineFacts(id: string, online: boolean) {
  const [facts, setFacts] = useState<{ insight?: MachineInsight; load?: MachineMetricSample; roundTrip?: string; relayed?: string; now: number }>({ now: Date.now() });
  useEffect(() => {
    if (!online) return;
    let gone = false;
    const keep = (more: Partial<typeof facts>) => {
      if (!gone) setFacts((before) => ({ ...before, ...more, now: Date.now() }));
    };
    const read = () => {
      dataAdapter.machineInsights.details(id).then((insight) => keep({ insight }), () => {});
      dataAdapter.machineInsights.metrics(id, "HOUR").then((samples) => keep({ load: samples.at(-1) }), () => {});
    };
    read();
    // Measured by the control over the last hour.
    dataAdapter.health.summary("1h").then((summary) => {
      const trip = find(summary.machines.find((entry) => entry.machine_id === id)?.stats ?? [], "LINK_RTT_MS");
      if (trip && trip.stat.count > 0) keep({ roundTrip: formatValue("LINK_RTT_MS", trip.stat.p50) });
    }, () => {});
    dataAdapter.health.incidents("1h").then(({ incidents }) => keep({ relayed: pathText(incidents, id) }), () => {});
    const timer = setInterval(read, REFRESH_MS);
    return () => {
      gone = true;
      clearInterval(timer);
    };
  }, [id, online]);
  return facts;
}

function Meter({ name, value, percent, note }: { name: string; value: string; percent: number; note?: string }) {
  return (
    <div className={parts.meter}>
      <p className={parts.dim}>{name}</p>
      <p className={parts.big}>{value}</p>
      <DotRow percent={percent} label={`${name}: ${Math.round(percent)} % used`} kind="measured" />
      {note && <p className={parts.dim}>{note}</p>}
    </div>
  );
}

function Load({ load, insight }: { load?: MachineMetricSample; insight?: MachineInsight }) {
  return (
    <div className={parts.meters}>
      {load && <Meter name="Processor" value={`${Math.round(load.cpuPct)} %`} percent={load.cpuPct} />}
      {load?.ramPct !== undefined && <Meter name="Memory" value={`${Math.round(load.ramPct)} %`} percent={load.ramPct} />}
      {insight?.gpus.map((gpu) => (
        <Meter
          key={gpu.index}
          name={insight.gpus.length > 1 ? `GPU ${gpu.index} memory` : "GPU memory"}
          value={gigabytes(gpu.usedBytes)}
          percent={(gpu.usedBytes / gpu.totalBytes) * 100}
          note={`of ${gigabytes(gpu.totalBytes)}`}
        />
      ))}
    </div>
  );
}

function OnTheGpu({ insight }: { insight: MachineInsight }) {
  const { terminals } = useLiveData();
  const holders = insight.gpus.flatMap((gpu) => gpu.holders.map((holder) => ({ ...holder, gpu: gpu.index })));
  if (holders.length === 0) return null;
  const several = insight.gpus.length > 1;
  return (
    <PageSection name="On the GPU">
      <table className={`${parts.table} ${parts.wide}`}>
        <thead>
          <tr>
            <th scope="col">Who</th>
            <th scope="col">What</th>
            {several && <th scope="col">GPU</th>}
            <th scope="col" className={parts.num}>Memory</th>
          </tr>
        </thead>
        <tbody>
          {holders.map((holder) => {
            const session = terminals.find((entry) => entry.id === holder.sessionId);
            return (
              <tr key={`${holder.gpu}-${holder.pid}`}>
                <th scope="row">
                  {session ? <Link className={parts.plain} to={`/app/sessions/${encodeURIComponent(session.id)}`}>{session.name}</Link> : "Not a Sentinal Session"}
                </th>
                <td className={`${parts.soft} ${parts.command}`}>{holder.command ?? holder.name ?? "Details not visible"}</td>
                {several && <td data-name="GPU">{holder.gpu}</td>}
                <td className={parts.num}>{holder.memBytes === undefined ? "not reported" : gigabytes(holder.memBytes)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </PageSection>
  );
}

function Rename({ machine, onDone }: { machine: RegistryMachine; onDone: (changed: boolean) => void }) {
  const [name, setName] = useState(machine.display_name);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    try {
      await dataAdapter.registry.rename(machine.machine_id, name);
      onDone(true);
    } catch (failure) {
      setProblem(failure instanceof Error ? failure.message : "The control refused the change.");
      setBusy(false);
    }
  }
  return (
    <form className={parts.box} aria-label={`Rename ${machine.display_name}`} onSubmit={(event) => void save(event)}>
      <Input label="Display name" value={name} maxLength={64} onChange={(event) => setName(event.target.value)} />
      {problem && <p className={parts.problem} role="alert">{problem}</p>}
      <div className={parts.tools}>
        <button type="submit" className={parts.go} disabled={busy}>Save</button>
        <button type="button" className={parts.link} onClick={() => onDone(false)}>Cancel</button>
      </div>
    </form>
  );
}

/** Take a Machine's key away; once that is done, take it off the list. */
function Remove({ machine, onChanged }: { machine: RegistryMachine; onChanged: () => Promise<void> }) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const revoked = machine.status === "REVOKED";
  const ending = revoked ? "Delete" : "Revoke";
  const consequence = revoked
    ? "It leaves this list with its health history here. Nothing on the Machine itself is deleted. To use it again, pair it with a new code."
    : "Its key stops working at once. Its terminals keep running there, but you no longer see them here. Other Machines are not affected. To use it again, pair it with a new code.";
  async function end() {
    setAsking(false);
    setBusy(true);
    setProblem(undefined);
    try {
      await dataAdapter.registry[revoked ? "remove" : "revoke"](machine.machine_id);
      await onChanged();
    } catch (failure) {
      setProblem(failure instanceof Error ? failure.message : "The control refused the change.");
    } finally {
      setBusy(false);
    }
  }
  return (
    <PageSection name="Remove">
      <div className={parts.stack}>
        <p>{consequence}</p>
        {problem && <p className={parts.problem} role="alert">{problem}</p>}
        <div>
          <button type="button" className={parts.stop} disabled={busy} onClick={() => setAsking(true)}>{ending}…</button>
        </div>
      </div>
      <Confirm
        open={asking}
        overline={`${ending} a Machine`}
        question={`${ending} ${machine.display_name}?`}
        consequence={consequence}
        confirmLabel={ending}
        onConfirm={() => void end()}
        onCancel={() => setAsking(false)}
      />
    </PageSection>
  );
}

/** Everything about the chosen Machine: how busy it is, its release, how it is reached, and how to let it go. */
export function MachineAbout({ machine, live, onChanged }: { machine: RegistryMachine; live?: Machine; onChanged: () => Promise<void> }) {
  const [renaming, setRenaming] = useState(false);
  const { terminals } = useLiveData();
  const online = machine.status === "ONLINE";
  const { insight, load, roundTrip, relayed, now } = useMachineFacts(machine.machine_id, online);
  const revoked = machine.status === "REVOKED";
  const open = terminals.filter((session) => session.machine === machine.machine_id && !FINISHED_STATES.has(session.state));
  const credential = machine.credential;
  return (
    <>
      <PageSection
        name={machine.display_name}
        note={`${ROLE[machine.role]}.${insight ? ` Up ${since(insight.startedAt, now)}.` : ""}`}
        tools={!renaming && !revoked && <button type="button" className={page.tool} onClick={() => setRenaming(true)}>Rename</button>}
      >
        <div className={parts.stack}>
          {renaming && (
            <Rename
              machine={machine}
              onDone={(changed) => {
                setRenaming(false);
                if (changed) void onChanged();
              }}
            />
          )}
          {online ? <Load load={load} insight={insight} /> : <p className={page.empty}>{revoked ? "Its key was taken away. It cannot connect." : "Not online now."}</p>}
          <Facts
            facts={[
              ["System", insight?.osVersion ?? live?.os ?? "not known"],
              live?.hardware ? ["Hardware", live.hardware] : null,
              ["Sessions open", String(open.length)],
            ]}
          />
          <Link className={parts.link} to={`/app/machines?machine=${encodeURIComponent(machine.machine_id)}`}>Its Sessions, load over time and processes →</Link>
        </div>
      </PageSection>
      {online && insight && <OnTheGpu insight={insight} />}
      {!revoked && (
        <PageSection name="Updates" note={machine.role === "WORKER" ? "It gets its release from the control. Update the control first." : undefined}>
          {machine.role === "CONTROL" ? <ControlReleaseCard /> : <WorkerUpdatesCard machineId={machine.machine_id} />}
        </PageSection>
      )}
      <PageSection name="Connection">
        <Facts
          facts={[
            ["Address", <span key="address" className={parts.command}>{machine.endpoint ? `${machine.endpoint.address}:${machine.endpoint.port}` : (insight?.bind ?? "not known")}</span>],
            ["Round trip to the control", machine.role === "CONTROL" ? "This is the control" : (roundTrip ?? "not measured yet")],
            relayed ? ["Path", relayed] : null,
            credential && ["Its key", credential.expires_at <= now ? "expired" : "works"],
            ["ID", <span key="id" className={parts.command}>{machine.machine_id}</span>],
          ]}
        />
      </PageSection>
      {machine.role === "WORKER" && <Remove machine={machine} onChanged={onChanged} />}
    </>
  );
}
