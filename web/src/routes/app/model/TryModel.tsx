import { useEffect, useState } from "react";

import type { LocalModel } from "../../../protocol/LocalModel";
import type { ModelTry } from "../../../protocol/ModelTry";
import { Choices, PageSection } from "../page/Page";
import parts from "../page/Parts.module.css";
import { CASES, ENGINES, KNOWN_MODELS, SCREENS, type Case, type Verdict } from "./modelFacts";
import styles from "./model.module.css";

interface Question {
  id: number;
  command: string;
  exit_code: number;
  lines: string[];
}
type Ask = (question: Question) => Promise<boolean>;

const seconds = (ms: number) => `${(ms / 1000).toFixed(2)} s`;
const isRight = (entry: Case, answer: ModelTry) => answer.state === "ANSWERED" && answer.line === entry.line;

/** A number no other page picks: the time, and a little chance. */
const newId = () => Date.now() * 1000 + Math.floor(Math.random() * 1000);

/** Ask the chosen model real cases with known answers, or one of your own. */
export function TryModel({ model, busy, onAsk }: { model: LocalModel; busy: boolean; onAsk: Ask }) {
  const [kind, setKind] = useState<"why" | "screen">("why");
  return (
    <PageSection name="Try it" note="Real cases whose right answers are known. They run on this Machine.">
      <div className={parts.stack}>
        <Choices label="Cases" value={kind} options={[{ value: "why", label: "Why it failed" }, { value: "screen", label: "Reading a screen" }]} onChange={setKind} />
        {/* Kept while the other is shown, so its answers are not lost. */}
        <div hidden={kind !== "why"}><Why model={model} busy={busy} onAsk={onAsk} /></div>
        {kind === "screen" && <Screens />}
      </div>
    </PageSection>
  );
}

interface Run {
  key: string;
  name: string;
  /** The question's number, by command. */
  ids: Record<string, number>;
  answers: Record<number, ModelTry>;
}

function Why({ model, busy, onAsk }: { model: LocalModel; busy: boolean; onAsk: Ask }) {
  const [runs, setRuns] = useState<Run[]>([]);
  const [asking, setAsking] = useState(false);
  const key = `${model.model}:${model.engine}`;

  // The Machine forgets its answers when the model changes; the page keeps them to compare.
  useEffect(() => {
    if (model.tries.length === 0) return;
    const got = Object.fromEntries(model.tries.map((answer) => [answer.id, answer]));
    setRuns((all) => all.map((run) => (run.key === key ? { ...run, answers: { ...run.answers, ...got } } : run)));
  }, [key, model.tries]);
  const now = runs.find((run) => run.key === key);
  const answerTo = (entry: Case, run = now) => (run ? run.answers[run.ids[entry.command]] : undefined);
  const waits = asking || CASES.some((entry) => answerTo(entry)?.state === "WAITING");
  const done = runs.filter((run) => CASES.every((entry) => (answerTo(entry, run)?.state ?? "WAITING") !== "WAITING"));

  async function runAll() {
    setAsking(true);
    const file = KNOWN_MODELS.find(({ id }) => id === model.model)?.title ?? model.models.find(({ id }) => id === model.model)?.name ?? "This model";
    const first = newId();
    const ids = Object.fromEntries(CASES.map((entry, index) => [entry.command, first + index]));
    setRuns((all) => [...all.filter((run) => run.key !== key), { key, name: `${file}, ${model.engine ? ENGINES[model.engine].title : ""}`, ids, answers: {} }]);
    for (const entry of CASES) {
      if (!(await onAsk({ id: ids[entry.command], command: entry.command, exit_code: entry.exitCode, lines: entry.lines }))) break;
    }
    setAsking(false);
  }

  return (
    <div className={parts.stack}>
      <div className={parts.tools}>
        <button type="button" className={parts.go} disabled={waits || (busy && !asking)} onClick={() => void runAll()}>{waits ? "Asking the model…" : "Run all"}</button>
        {waits && !model.running && <span className={parts.dim}>It loads first, which takes some seconds.</span>}
      </div>
      {done.length > 0 && (
        <table className={parts.table} aria-label="Results">
          <thead>
            <tr>
              <th scope="col">Asked just now</th>
              <th scope="col" className={parts.num}>Right</th>
              <th scope="col" className={parts.num}>Slowest answer</th>
            </tr>
          </thead>
          <tbody>
            {done.map((run) => (
              <tr key={run.key}>
                <th scope="row">{run.name}</th>
                <td className={parts.num}>{CASES.filter((entry) => isRight(entry, run.answers[run.ids[entry.command]])).length} of {CASES.length}</td>
                <td className={parts.num}>{slowest(CASES.map((entry) => run.answers[run.ids[entry.command]]))}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <ul className={parts.rows}>
        {CASES.map((entry) => {
          const answer = answerTo(entry);
          return (
            <li key={entry.command} className={styles.case} aria-label={entry.command}>
              <p className={styles.head}><code>{entry.command}</code><span className={parts.dim}>exit {entry.exitCode}</span></p>
              <Output lines={entry.lines} marked={answer?.line ?? null} />
              <CaseResult entry={entry} answer={answer} />
            </li>
          );
        })}
      </ul>
      <Own model={model} busy={busy || waits} onAsk={onAsk} />
    </div>
  );
}

function slowest(answers: ModelTry[]): string {
  const times = answers.flatMap(({ took_ms: ms }) => (ms === null ? [] : [ms]));
  return times.length > 0 ? seconds(Math.max(...times)) : "—";
}

function Output({ lines, marked }: { lines: string[]; marked: number | null }) {
  return (
    <pre className={parts.code}>
      {lines.map((line, index) => <span key={index} className={styles.line}>{index + 1 === marked ? <mark>{line}</mark> : line}{"\n"}</span>)}
    </pre>
  );
}

function CaseResult({ entry, answer }: { entry: Case; answer?: ModelTry }) {
  const expected = entry.line === null ? "Right answer: the output does not say why." : `Right answer: line ${entry.line}.`;
  if (!answer) return <p className={parts.dim}>{expected}</p>;
  if (answer.state === "WAITING") return <p className={parts.dim}>Waiting for its answer…</p>;
  if (answer.state === "FAILED") return <p className={parts.bad}>It gave no answer.</p>;
  if (isRight(entry, answer)) {
    return <Judged verdict="right">{entry.line === null ? "Right: the output does not say why" : "Right line"}{answer.took_ms !== null && `, ${seconds(answer.took_ms)}`}</Judged>;
  }
  return <Judged verdict="wrong">{answer.line === null ? "Wrong: it found no reason" : `Wrong: it pointed at line ${answer.line}`}. {expected}</Judged>;
}

function Judged({ verdict, children }: { verdict: Verdict; children: React.ReactNode }) {
  return <p className={styles.verdict} data-verdict={verdict}>{children}</p>;
}

function Own({ model, busy, onAsk }: { model: LocalModel; busy: boolean; onAsk: Ask }) {
  const [text, setText] = useState("");
  const [asked, setAsked] = useState<{ id: number; lines: string[] } | null>(null);
  const answer = asked && model.tries.find(({ id }) => id === asked.id);

  async function ask() {
    const question = { id: newId(), command: "command", exit_code: 1, lines: text.replace(/\s+$/, "").split(/\r?\n/) };
    if (await onAsk(question)) setAsked(question);
  }
  return (
    <form className={parts.stack} aria-label="Your own" onSubmit={(event) => { event.preventDefault(); void ask(); }}>
      <h3 className={parts.rowTitle}>Your own</h3>
      <label className={styles.own}>
        <span className={parts.dim}>Output of a failed command. It is not saved.</span>
        <textarea rows={4} value={text} spellCheck={false} onChange={(event) => setText(event.target.value)} />
      </label>
      <div className={parts.tools}>
        <button type="submit" className={parts.pill} disabled={busy || text.trim() === ""}>Ask the model</button>
      </div>
      {asked && answer && (
        <div role="status">
          {answer.state === "WAITING" && <p className={parts.dim}>Waiting for its answer…</p>}
          {answer.state === "FAILED" && <p className={parts.bad}>It gave no answer.</p>}
          {answer.state === "ANSWERED" && (
            <>
              <p>{answer.line === null ? "It says the output gives no reason." : `It points at line ${answer.line}.`}</p>
              <Output lines={asked.lines} marked={answer.line} />
            </>
          )}
        </div>
      )}
    </form>
  );
}

function Screens() {
  return (
    <div className={parts.stack}>
      <p className={parts.dim}>Measured earlier, not run here: Sentinal does not read screens with a model yet. Both answers include the fixed rules.</p>
      <ul className={parts.rows}>
        {SCREENS.map((screen) => (
          <li key={screen.name} className={styles.case}>
            <p className={styles.head}><strong>{screen.name}</strong></p>
            <pre className={parts.code}>{screen.text}</pre>
            <div className={styles.answers}>
              {screen.answers.map(([text, verdict], index) => (
                <div key={index}>
                  <span className={parts.dim}>{["Qwen3.5 2B", "FunctionGemma 270M"][index]}</span>
                  <Judged verdict={verdict}>{text}</Judged>
                </div>
              ))}
            </div>
          </li>
        ))}
      </ul>
      <p className={parts.dim}>On 195 screens, mostly in formats neither had seen: Qwen3.5 2B 0.957, FunctionGemma 0.818. 1 is perfect.</p>
    </div>
  );
}
