import { useState, type FormEvent } from "react";

import { Input } from "../../../components/Input";
import { EMPTY_DRAFT, isWaiting, isActive, specOf, type JobDraft, type JobView } from "../../../data/jobs";
import type { JobSpec } from "../../../protocol/JobSpec";
import { Choices } from "../page/Page";
import page from "../page/Page.module.css";
import styles from "./Jobs.module.css";

export interface JobTarget {
  id: string;
  name: string;
  jobs: JobView[];
  /** It can try a Job again and stop it; an older release would ignore both without a word. */
  limits: boolean;
  /** It can pause a Job and let it go on (J4). */
  pauses: boolean;
  /** It can ask the owner first (J3.3). */
  asks: boolean;
}

/** Describe a Job. Adding it checks it and starts nothing. */
export function JobForm({
  targets,
  machineId,
  draft: given = EMPTY_DRAFT,
  busy,
  onAdd,
  onClose,
}: {
  targets: JobTarget[];
  machineId: string;
  draft?: JobDraft;
  busy: boolean;
  onAdd: (machineId: string, spec: JobSpec) => void;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState(given);
  const [chosen, setChosen] = useState(machineId);
  const [problem, setProblem] = useState<string | null>(null);
  const target = targets.find((entry) => entry.id === chosen) ?? targets[0];
  const before = (target?.jobs ?? []).filter((job) => isWaiting(job) || isActive(job));

  function field(key: Exclude<keyof JobDraft, "after" | "term" | "ask">) {
    return { value: draft[key], onChange: (event: { target: { value: string } }) => setDraft({ ...draft, [key]: event.target.value }) };
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    const made = specOf({
      ...draft,
      ...(target?.limits ? {} : { retries: "", limit: "" }),
      ...(target?.pauses ? {} : { resume: "", checkpoints: "" }),
      ...(target?.asks ? {} : { ask: false }),
    });
    if ("problem" in made) setProblem(made.problem);
    else if (target) {
      setProblem(null);
      onAdd(target.id, made.spec);
    }
  }

  const code = { mono: true, spellCheck: false, autoCapitalize: "off", autoCorrect: "off" };
  return (
    <form className={styles.form} aria-label="Add a job" onSubmit={submit}>
      {targets.length > 1 && (
        <Choices
          label="Machine"
          value={target?.id ?? null}
          options={targets.map((entry) => ({ value: entry.id, label: entry.name }))}
          onChange={(id) => {
            setChosen(id);
            setDraft({ ...draft, after: [] });
          }}
        />
      )}
      <Input label="Command" placeholder="python train.py --config base.yaml" autoFocus {...code} {...field("command")} />
      <Input label="Folder" placeholder="~/work/qwen" {...code} {...field("cwd")} />
      <div className={styles.pair}>
        <Input label="Name" placeholder="qwen-base" {...field("name")} />
        <Input label="GPU memory it needs, in GB" placeholder="none" inputMode="decimal" {...field("gpu")} />
      </div>
      <div className={styles.pair}>
        <Input label="Files it needs first" hint="Separate them with commas." {...code} {...field("inputs")} />
        <Input label="File that proves it worked" hint="If it is missing at the end, the job failed." {...code} {...field("proof")} />
      </div>
      {target?.limits && (
        <div className={styles.pair}>
          <Input label="Tries again if it fails" placeholder="never" inputMode="numeric" hint="Up to 5 times, a minute later." {...field("retries")} />
          <Input label="Stop it after" placeholder="no limit" hint="For example 90m, 12h or 2d." {...code} {...field("limit")} />
        </div>
      )}
      {target?.pauses && (
        <div className={styles.pair}>
          <Input label="Command that goes on from a checkpoint" placeholder="python train.py --resume latest" hint="With it, the job can stop, free the GPU, and go on later." {...code} {...field("resume")} />
          <Input label="Folder it saves checkpoints in" hint="Its own folder when empty." {...code} {...field("checkpoints")} />
        </div>
      )}
      {target?.pauses && draft.resume.trim() && (
        <div className={styles.after}>
          <label>
            <input type="checkbox" checked={draft.term} onChange={() => setDraft({ ...draft, term: !draft.term })} />
            Stop it with TERM, not with Ctrl-C
          </label>
        </div>
      )}
      {target?.asks && (
        <div className={styles.after}>
          <label>
            <input type="checkbox" checked={draft.ask} onChange={() => setDraft({ ...draft, ask: !draft.ask })} />
            Ask me first before it is stopped or paused, and tell me at once how it ended
          </label>
        </div>
      )}
      {before.length > 0 && (
        <fieldset className={styles.after}>
          <legend>Only after</legend>
          {before.map((job) => (
            <label key={job.id}>
              <input
                type="checkbox"
                checked={draft.after.includes(job.id)}
                onChange={() =>
                  setDraft({
                    ...draft,
                    after: draft.after.includes(job.id) ? draft.after.filter((id) => id !== job.id) : [...draft.after, job.id],
                  })
                }
              />
              {job.spec.name}
            </label>
          ))}
        </fieldset>
      )}
      {problem && <p className={styles.problem} role="alert">{problem}</p>}
      <div className={styles.actions}>
        <button type="submit" className={styles.primary} disabled={busy || !target}>
          {busy ? "Checking…" : "Add to the list"}
        </button>
        <button type="button" className={page.action} onClick={onClose}>Close</button>
        <span className={styles.aside}>Checks it now. Starts nothing.</span>
      </div>
    </form>
  );
}
