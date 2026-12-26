import { useState } from "react";

import { useLiveData } from "../../../data/LiveDataContext";
import type { Machine } from "../../../data/types";
import type { LocalModel } from "../../../protocol/LocalModel";
import type { ModelChoice } from "../../../protocol/ModelChoice";
import { Choices, PageSection } from "../page/Page";
import page from "../page/Page.module.css";
import { PickList, Switch, type PickOption } from "../page/Parts";
import parts from "../page/Parts.module.css";
import { ENGINES, KNOWN_MODELS, QUESTIONS } from "./modelFacts";
import { FullTest } from "./FullTest";
import { TryModel } from "./TryModel";
import { useLocalModel } from "./useLocalModel";

/** The file `sentinal think on` fetches (packaging/model/SHA256SUMS). */
const DOWNLOADED = KNOWN_MODELS[0].id;
const sizeText = (bytes: number) => `${(bytes / 1e9).toFixed(1)} GB`;

/** Settings → Local model: whether a Machine explains failures itself, with what, and how well. */
export function ModelTab() {
  const { machines } = useLiveData();
  const [chosen, setChosen] = useState<string | null>(null);
  const machine = machines.find(({ id }) => id === chosen) ?? machines.find(({ status }) => status === "ONLINE") ?? machines[0];
  if (!machine) return <PageSection name="Local model"><p className={page.empty}>No Machines yet.</p></PageSection>;
  const choice = machines.length > 1 && (
    <Choices label="Machine" value={machine.id} options={machines.map(({ id, name }) => ({ value: id, label: name }))} onChange={setChosen} />
  );
  if (machine.status !== "ONLINE") {
    return (
      <PageSection name="Local model">
        {choice}
        <p className={page.empty}>{machine.name} is not online.</p>
      </PageSection>
    );
  }
  return <OnMachine key={machine.id} machine={machine} choice={choice} />;
}

function OnMachine({ machine, choice }: { machine: Machine; choice: React.ReactNode }) {
  const { model, problem, busy, change } = useLocalModel(machine.id);
  const set = (next: ModelChoice | null) => void change({ type: "SET_LOCAL_MODEL", choice: next });
  // The file with the most right answers, and Sentinal's own engine, come first.
  const best = KNOWN_MODELS.find(({ id }) => model?.models.some((file) => file.id === id))?.id ?? model?.models[0]?.id;
  const engine = model?.engines[0];
  const ready = best !== undefined && engine !== undefined;
  return (
    <>
      <PageSection name="Local model" note="Finds the line that shows why a command failed, when no fixed rule knows. Output never leaves the Machine.">
        <div className={parts.stack}>
          {choice}
          {problem && <p className={parts.problem} role="alert">{problem}</p>}
          {!model && !problem && <p className={page.empty}>Loading…</p>}
          {model && (
            <div className={parts.row}>
              <div className={parts.rowText}>
                <span className={parts.big}>{model.on ? "On" : "Off"} for {machine.name}</span>
                <span className={parts.dim} role="status">{busy ? "One moment. It reads the whole model file…" : stateText(model)}</span>
              </div>
              <div className={parts.rowTools}>
                <Switch label="Local model" on={model.on} disabled={busy || (!model.on && !ready)} onChange={(on) => set(on && ready ? { model: best, engine } : null)} />
              </div>
            </div>
          )}
          {model?.problem && <p className={parts.problem}>It stopped: {model.problem}</p>}
          {model && model.models.length === 0 && (
            <p>No model file is on {machine.name}. This command there downloads it, 1.2 GB, after asking you: <code className={parts.command}>sentinal think on</code></p>
          )}
          {model && model.engines.length === 0 && <p>Nothing on {machine.name} can run a model. Install llama.cpp there, or a release of Sentinal with its own engine.</p>}
        </div>
      </PageSection>
      {model?.on && (
        <>
          <PageSection name="Model" note="Scored on the same questions. A new file is added on the Machine itself, never from the browser.">
            <PickList label="Model" value={model.model} disabled={busy} options={modelOptions(model)} onChange={(id) => model.engine && set({ model: id, engine: model.engine })} />
          </PageSection>
          <PageSection name="Engine" note="The program that runs the model.">
            <PickList label="Engine" value={model.engine} disabled={busy} options={engineOptions(model)} onChange={(next) => model.model && set({ model: model.model, engine: next })} />
            <p className={parts.dim}>Measured on a Mac M4 with 51 real failures. On a processor with AVX-512 the Sentinal engine takes 0.14 s.</p>
          </PageSection>
        </>
      )}
      {model && (model.on || model.results.length > 0) && (
        <FullTest machine={machine} model={model} busy={busy} onTest={(run) => void change({ type: "TEST_LOCAL_MODEL", run })} />
      )}
      {model?.on && <TryModel model={model} busy={busy} onAsk={(question) => change({ type: "TRY_LOCAL_MODEL", ...question })} />}
    </>
  );
}

function stateText(model: LocalModel): string {
  if (!model.on) return "Fixed rules still explain the failures they know.";
  return model.running
    ? "Loaded now. It leaves memory after 5 quiet minutes."
    : "Not loaded now. It loads for a failure, and leaves memory after 5 quiet minutes.";
}

function modelOptions(model: LocalModel): PickOption<string>[] {
  return [
    ...KNOWN_MODELS.map((known): PickOption<string> => {
      const file = model.models.find(({ id }) => id === known.id);
      return {
        value: known.id,
        title: known.title,
        detail: file ? `${file.name}, ${sizeText(file.size_bytes)}` : `${known.file}. Not on this Machine.${known.id === DOWNLOADED ? " There, sentinal think on downloads it." : ""}`,
        side: <><strong>{known.right} of {QUESTIONS}</strong><span className={parts.dim}>failures right</span></>,
        disabled: !file,
      };
    }),
    // Known to a newer release of Sentinal on that Machine.
    ...model.models.filter(({ id }) => !KNOWN_MODELS.some((known) => known.id === id)).map((file): PickOption<string> => ({
      value: file.id, title: file.name, detail: sizeText(file.size_bytes),
    })),
    { value: "functiongemma", title: "FunctionGemma 270M", detail: "Reads screens only. It cannot explain failures.", side: <strong>Not for this</strong>, disabled: true },
  ];
}

function engineOptions(model: LocalModel): PickOption<"SENTINAL" | "LLAMA_SERVER">[] {
  return (["SENTINAL", "LLAMA_SERVER"] as const).map((value) => {
    const { title, detail, typical } = ENGINES[value];
    const here = model.engines.includes(value);
    return {
      value,
      title,
      detail: here ? detail : `${detail} Not on this Machine.`,
      side: <><strong>{typical}</strong><span className={parts.dim}>typical answer</span></>,
      disabled: !here,
    };
  });
}
