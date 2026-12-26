import { useEffect, useState, type FormEvent } from "react";
import { Link } from "react-router-dom";

import { Input } from "../../../components/Input";
import { dataAdapter } from "../../../data";
import { listSentence } from "../../../data/jobQueue";
import { useEffectText, useText } from "../../../data/jobPause";
import type { JobChange, MachineJobs } from "../../../data/jobs";
import type { Recipe } from "../../../data/types";
import type { MachineUseSettings } from "../../../protocol/MachineUseSettings";
import { Choices } from "../page/Page";
import page from "../page/Page.module.css";
import parts from "../page/Parts.module.css";
import styles from "./Jobs.module.css";
import { dayClock } from "./jobText";

const lower = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);
const GIB = 1024 ** 3;
const NONE = "";

/** What one Machine does by itself with its Jobs, and taking it for yourself (J3, J4). */
export function MachineLine({ list, machine, now, busy, onChange }: {
  list: MachineJobs;
  machine: string;
  now: number;
  busy: boolean;
  /** Resolves to true when the Machine did it. */
  onChange: (change: JobChange) => Promise<boolean>;
}) {
  const [recipes, setRecipes] = useState<Recipe[]>([]);
  const [choosing, setChoosing] = useState(false);
  const { machineId, queue, jobs } = list;
  const settings = queue?.use_settings ?? null;
  // A Machine on an older release cannot be taken.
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

  if (choosing && settings) {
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

  const use = queue?.in_use;
  const runs = queue?.list?.ended === null;
  const choose = settings?.recipe_id ? "Change your model" : "Choose your model";
  const sentence = queue && listSentence(queue, jobs, now, dayClock);
  return (
    <div className={styles.machine} role="group" aria-label={`Jobs on ${machine}`}>
      <div className={styles.machineText}>
        <h3 className={styles.machineName}>{machine}</h3>
        {use && <p className={styles.queueState}>{useText(use)}</p>}
        {use?.notes.map((note) => <p key={note} className={styles.note}>{note}</p>)}
        {queue?.hands_off && <p className={styles.queueState}>Hands off. Nothing starts by itself.</p>}
        {sentence && <p>{sentence}</p>}
        {queue?.notes.map((note) => <p key={note} className={styles.note}>{note}</p>)}
        {!use && settings && <p className={styles.note}>"I'm using this" {lower(useEffectText(settings, recipes))}</p>}
        {!use && !sentence && !settings && !queue?.hands_off && <p className={styles.note}>A job starts here when you press Start.</p>}
      </div>
      <div className={parts.tools}>
        {use?.modelSessionId && (
          <Link className={parts.link} to={`/app/sessions/${encodeURIComponent(use.modelSessionId)}`}>Open your model</Link>
        )}
        {!use && settings && (
          <button type="button" className={parts.link} aria-label={`${choose}: ${machine}`} onClick={() => setChoosing(true)}>{choose}</button>
        )}
        {runs && (
          <button type="button" className={parts.link} disabled={busy} aria-label={`End the list: ${machine}`} onClick={() => void onChange({ type: "END_JOB_LIST" })}>
            End the list
          </button>
        )}
        {queue && (runs || queue.hands_off) && (
          <button
            type="button"
            className={parts.pill}
            disabled={busy}
            aria-label={`${queue.hands_off ? "Let the queue go on" : "Hands off"}: ${machine}`}
            onClick={() => void onChange({ type: "SET_HANDS_OFF", on: !queue.hands_off })}
          >
            {queue.hands_off ? "Let the queue go on" : "Hands off"}
          </button>
        )}
        {!use && settings && (
          <button type="button" className={parts.pill} disabled={busy} aria-label={`I'm using this: ${machine}`} onClick={() => void onChange({ type: "TAKE_MACHINE" })}>
            I'm using this
          </button>
        )}
        {use && use.state !== "GIVING_BACK" && (
          <button type="button" className={parts.go} disabled={busy} aria-label={`I'm done: ${machine}`} onClick={() => void onChange({ type: "GIVE_BACK_MACHINE" })}>
            I'm done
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
