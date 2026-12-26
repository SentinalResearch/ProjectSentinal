import { useState } from "react";

import { dataAdapter } from "../../../data";
import { useLiveData } from "../../../data/LiveDataContext";
import type { Machine } from "../../../data/types";
import type { LocalModel } from "../../../protocol/LocalModel";
import type { ModelTestResult } from "../../../protocol/ModelTestResult";
import { ago } from "../agentLevels";
import { PageSection } from "../page/Page";
import parts from "../page/Parts.module.css";
import { ENGINES, KNOWN_MODELS, mistakes } from "./modelFacts";
import styles from "./model.module.css";

type Tested = ModelTestResult & { machine: string };

const seconds = (ms: number | null) => (ms === null ? "—" : `${(ms / 1000).toFixed(2)} s`);
const memory = (bytes: number | null) => (bytes === null ? "—" : `${(bytes / 1e9).toFixed(1)} GB`);
const subject = ({ machine, model, engine }: Tested) => `${machine}:${model}:${engine}`;

/** Every labelled failure at once: how good, how fast and how big a model is. The Machine keeps the numbers. */
export function FullTest({ machine, model, busy, onTest }: { machine: Machine; model: LocalModel; busy: boolean; onTest: (run: boolean) => void }) {
  const { machines } = useLiveData();
  const [all, setAll] = useState(false);
  const [others, setOthers] = useState<Tested[] | null>(null);
  const [silent, setSilent] = useState<string[]>([]);
  const away = machines.filter(({ id, status }) => id !== machine.id && status === "ONLINE");

  async function compare() {
    setOthers([]);
    const unread: string[] = [];
    await Promise.all(away.map(async ({ id, name }) => {
      try {
        const { results } = await dataAdapter.localModel(id);
        setOthers((known) => [...(known ?? []), ...results.map((result) => ({ ...result, machine: name }))]);
      } catch {
        unread.push(name);
      }
    }));
    setSilent(unread);
  }

  const tested = [...model.results.map((result): Tested => ({ ...result, machine: machine.name })), ...(others ?? [])].sort((a, b) => b.at - a.at);
  const latest = tested.filter((entry, index) => tested.findIndex((other) => subject(other) === subject(entry)) === index);
  const shown = all ? tested : latest;

  return (
    <PageSection name="Full test" note="120 real failures with known answers. Use it to compare models, engines and Machines.">
      <div className={parts.stack}>
        {model.test ? (
          <div className={styles.testing}>
            <progress aria-label="Full test" value={model.test.done} max={model.test.total} />
            <div className={parts.tools}>
              <button type="button" className={parts.pill} disabled={busy} onClick={() => onTest(false)}>Stop</button>
              <span className={parts.dim} role="status">{model.test.done === 0 ? "It loads first, which takes some seconds." : `${model.test.done} of ${model.test.total} answered. Real failures still go first.`}</span>
            </div>
          </div>
        ) : model.on && (
          <div className={parts.tools}>
            <button type="button" className={parts.go} disabled={busy} onClick={() => onTest(true)}>Start full test</button>
            <span className={parts.dim}>It tests the model and engine in use.</span>
          </div>
        )}
        {shown.length === 0 ? <p className={parts.dim}>No results on {machine.name} yet.</p> : <Results shown={shown} withMachine={others !== null} />}
        {silent.length > 0 && <p className={parts.dim}>No results from {silent.join(", ")}: it did not answer, or runs an older Sentinal.</p>}
        {(tested.length > latest.length || (away.length > 0 && others === null)) && (
          <div className={parts.tools}>
            {tested.length > latest.length && (
              <button type="button" className={parts.pill} aria-expanded={all} onClick={() => setAll(!all)}>{all ? "Only the latest" : `Older results (${tested.length - latest.length})`}</button>
            )}
            {away.length > 0 && others === null && <button type="button" className={parts.pill} onClick={() => void compare()}>Compare other Machines</button>}
          </div>
        )}
      </div>
    </PageSection>
  );
}

function Results({ shown, withMachine }: { shown: Tested[]; withMachine: boolean }) {
  return (
    <table className={`${parts.table} ${parts.wide}`} aria-label="Full test results">
      <thead>
        <tr>
          <th scope="col">Tested</th>
          <th scope="col" className={parts.num}>Right</th>
          <th scope="col" className={styles.mistakes}>Mistakes</th>
          <th scope="col" className={parts.num}>Typical answer</th>
          <th scope="col" className={parts.num}>Slowest</th>
          <th scope="col" className={parts.num}>Loading</th>
          <th scope="col" className={parts.num}>Memory</th>
        </tr>
      </thead>
      <tbody>
        {shown.map((entry) => (
          <tr key={`${subject(entry)}:${entry.at}`}>
            <th scope="row">
              {KNOWN_MODELS.find(({ id }) => id === entry.model)?.title ?? `Model ${entry.model.slice(0, 8)}`}, {ENGINES[entry.engine].title}
              <span className={styles.when}>{withMachine && `${entry.machine}, `}{ago(entry.at)}, Sentinal {entry.release}</span>
            </th>
            <td className={parts.num} data-name="Right">{entry.right} of {entry.total}</td>
            <td className={styles.mistakes} data-name="Mistakes">{mistakes(entry)}</td>
            <td className={parts.num} data-name="Typical answer">{seconds(entry.typical_ms)}</td>
            <td className={parts.num} data-name="Slowest">{seconds(entry.slowest_ms)}</td>
            <td className={parts.num} data-name="Loading">{seconds(entry.load_ms)}</td>
            <td className={parts.num} data-name="Memory">{memory(entry.memory_bytes)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
