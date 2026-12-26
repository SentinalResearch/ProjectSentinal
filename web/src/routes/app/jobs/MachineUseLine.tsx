import { useEffect, useState, type FormEvent } from "react";
import { Link } from "react-router-dom";

import { Input } from "../../../components/Input";
import { dataAdapter } from "../../../data";
import { useEffectText, useText } from "../../../data/jobPause";
import type { JobChange, MachineJobs } from "../../../data/jobs";
import type { Recipe } from "../../../data/types";
import type { MachineUseSettings } from "../../../protocol/MachineUseSettings";
import { Choices } from "../page/Page";
import page from "../page/Page.module.css";
import styles from "./Jobs.module.css";
import { Question } from "./PauseControls";

const GIB = 1024 ** 3;
const NONE = "";

/** "I'm using this" and "I'm done" for one Machine, and what they do (J4). */
export function MachineUseLine({ list, machine, busy, onChange }: {
  list: MachineJobs;
  machine: string;
  busy: boolean;
  /** Resolves to true when the Machine did it. */
  onChange: (change: JobChange) => Promise<boolean>;
}) {
  const [recipes, setRecipes] = useState<Recipe[]>([]);
  const [choosing, setChoosing] = useState(false);
  const { machineId, queue } = list;
  const settings = queue?.use_settings ?? null;
  const offered = settings !== null;

  useEffect(() => {
    if (!offered) return;
    let gone = false;
    dataAdapter.getRecipes().then(
      (all) => {
        if (!gone) setRecipes(all.filter((recipe) => (recipe.machineIds ?? [recipe.machine]).includes(machineId)));
      },
      () => {},
    );
    return () => {
      gone = true;
    };
  }, [machineId, offered]);

  // A Machine on an older release cannot do it.
  if (!queue || !settings) return null;
  const use = queue.in_use;
  const question = use?.question;
  const choose = settings.recipe_id ? "Change your model" : "Choose your model";
  if (choosing) {
    return (
      <UseForm
        machine={machine}
        settings={settings}
        recipes={recipes}
        busy={busy}
        onSave={(next) => void onChange({ type: "SET_MACHINE_USE", settings: next }).then((saved) => saved && setChoosing(false))}
        onClose={() => setChoosing(false)}
      />
    );
  }
  return (
    <div className={styles.queue} role="group" aria-label={`Use ${machine}`}>
      <span className={page.where}>{machine}</span>
      {use ? <p className={styles.queueState}>{useText(use)}</p> : <p className={styles.note}>{useEffectText(settings, recipes)}</p>}
      {use?.notes.map((note) => <p key={note} className={styles.note}>{note}</p>)}
      {question && (
        <Question
          question={question}
          about="your model"
          busy={busy}
          onAnswer={(answer) => void onChange({ type: "ANSWER_MACHINE_USE", question_id: question.id, answer })}
        />
      )}
      <div className={styles.actions}>
        {use?.modelSessionId && (
          <Link className={page.action} to={`/app/sessions/${encodeURIComponent(use.modelSessionId)}`}>Open your model</Link>
        )}
        {!use && (
          <button type="button" className={page.action} disabled={busy} aria-label={`I'm using this: ${machine}`} onClick={() => void onChange({ type: "TAKE_MACHINE" })}>
            I'm using this
          </button>
        )}
        {use && use.state !== "GIVING_BACK" && (
          <button type="button" className={page.action} disabled={busy} aria-label={`I'm done: ${machine}`} onClick={() => void onChange({ type: "GIVE_BACK_MACHINE" })}>
            I'm done
          </button>
        )}
        {!use && (
          <button type="button" className={page.action} aria-label={`${choose}: ${machine}`} onClick={() => setChoosing(true)}>
            {choose}
          </button>
        )}
      </div>
    </div>
  );
}

function UseForm({ machine, settings, recipes, busy, onSave, onClose }: {
  machine: string;
  settings: MachineUseSettings;
  recipes: Recipe[];
  busy: boolean;
  onSave: (settings: MachineUseSettings) => void;
  onClose: () => void;
}) {
  const [chosen, setChosen] = useState(settings.recipe_id ?? NONE);
  const [values, setValues] = useState<Record<string, string>>(settings.values);
  const [gpu, setGpu] = useState(settings.gpu_memory_bytes === null ? "" : String(Math.round((settings.gpu_memory_bytes / GIB) * 100) / 100));
  const [all, setAll] = useState(settings.all_jobs);
  const [problem, setProblem] = useState<string | null>(null);
  const idOf = (recipe: Recipe) => recipe.sourceId ?? recipe.id;
  const recipe = recipes.find((entry) => idOf(entry) === chosen);

  function submit(event: FormEvent) {
    event.preventDefault();
    const size = gpu.trim() === "" ? null : Number(gpu.replace(/\s*gb$/i, ""));
    if (size !== null && !(size > 0)) {
      setProblem("Write the GPU memory as a number of GB, or leave it empty.");
      return;
    }
    setProblem(null);
    onSave({
      recipe_id: chosen === NONE ? null : chosen,
      values: Object.fromEntries(Object.entries(recipe?.params ?? {}).map(([key, usual]) => [key, values[key] ?? usual])),
      gpu_memory_bytes: size === null ? null : Math.round(size * GIB),
      all_jobs: all,
    });
  }

  return (
    <form className={styles.form} aria-label={`Your model on ${machine}`} onSubmit={submit}>
      <p className={styles.note}>When you press "I'm using this" on {machine}, Sentinal makes room and starts this Recipe.</p>
      <Choices
        label="Recipe"
        value={chosen}
        options={[{ value: NONE, label: "None, only make room" }, ...recipes.map((entry) => ({ value: idOf(entry), label: entry.name }))]}
        onChange={setChosen}
      />
      {recipe && <p className={styles.command}>{recipe.template}</p>}
      {recipe && Object.keys(recipe.params).length > 0 && (
        <div className={styles.pair}>
          {Object.entries(recipe.params).map(([key, usual]) => (
            <Input key={key} label={key} mono spellCheck={false} value={values[key] ?? usual} onChange={(event) => setValues({ ...values, [key]: event.target.value })} />
          ))}
        </div>
      )}
      <Input
        label="GPU memory it needs, in GB"
        placeholder="not known"
        inputMode="decimal"
        hint="Without it, a job that cannot resume is never frozen to make room."
        value={gpu}
        onChange={(event) => setGpu(event.target.value)}
      />
      <div className={styles.after}>
        <label>
          <input type="checkbox" checked={all} onChange={() => setAll(!all)} />
          Pause jobs that do not use the GPU too
        </label>
      </div>
      {problem && <p className={styles.problem} role="alert">{problem}</p>}
      <div className={styles.actions}>
        <button type="submit" className={styles.primary} disabled={busy}>Save</button>
        <button type="button" className={page.action} onClick={onClose}>Close</button>
      </div>
    </form>
  );
}
