import { Fragment, useEffect, useMemo, useState, type FormEvent } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router-dom";

import { Input } from "../../components/Input";
import { MockBadge } from "../../components/MockBadge";
import { dataAdapter } from "../../data";
import { useLiveData } from "../../data/LiveDataContext";
import { escapeTemplateLiteral, previewTemplate, templateParts } from "../../data/recipeTemplate";
import type { Recipe } from "../../data/types";
import { useIsPhone } from "../../hooks/useViewport";
import { PhoneRecipes, PhoneRunRecipe } from "./phone/PhoneRecipes";
import { portWarnings, validateParam } from "./recipeRules";
import { Page, PageHeading } from "./page/Page";
import page from "./page/Page.module.css";
import styles from "./RecipesPage.module.css";

/** design_handoff_sentinal/design/SentinalRecipes.dc.html */
export function RecipesPage() {
  return <RecipeCatalog />;
}

function RecipeCatalog() {
  const { id } = useParams<{ id?: string }>();
  const isPhone = useIsPhone();
  if (id === "new") return <SaveRecipeForm />;
  if (isPhone) return id ? <PhoneRunRecipe id={id} /> : <PhoneRecipes />;
  return <RecipeCatalogView id={id} />;
}

function RecipeCatalogView({ id }: { id?: string }) {
  const navigate = useNavigate();
  // `run "<recipe>" on <machine>` from the prompt preselects the Machine.
  const [search] = useSearchParams();
  const requestedMachine = search.get("machine");
  const { machines, sessions } = useLiveData();
  const [recipes, setRecipes] = useState<Recipe[] | null>(null);
  const [values, setValues] = useState<Record<string, string>>({});
  const [machineId, setMachineId] = useState("");
  const [running, setRunning] = useState(false);
  const [loadedRecipeId, setLoadedRecipeId] = useState<string | undefined>();

  useEffect(() => {
    dataAdapter.getRecipes().then(setRecipes);
  }, []);

  const recipe = recipes?.find((r) => r.id === id) ?? recipes?.[0];

  // Reset the form's values during render (not in an effect) when the selected recipe
  // changes, so the very first render that shows this recipe already has its defaults
  // filled in — an effect would commit one extra paint with empty inputs first.
  if (recipe && recipe.id !== loadedRecipeId) {
    setLoadedRecipeId(recipe.id);
    setValues(recipe.params);
    const allowed = recipe.machineIds?.length ? recipe.machineIds : [recipe.machine];
    setMachineId(requestedMachine && allowed.includes(requestedMachine) ? requestedMachine : allowed[0]);
    setRunning(false);
  }

  const paramKeys = recipe ? Object.keys(recipe.params) : [];
  const errors: Record<string, string | undefined> = {};
  for (const k of paramKeys) errors[k] = validateParam(k, values[k] ?? "");
  const hasErrors = Object.values(errors).some(Boolean);

  const targetMachine = machines.find((m) => m.id === machineId);

  const warnings = portWarnings(paramKeys, values, errors, sessions, machineId, targetMachine?.name ?? machineId);

  const preview = recipe ? previewTemplate(recipe.template, values) : "";
  const blocked = !recipe || hasErrors || running || !machineId || targetMachine?.status !== "ONLINE";

  async function handleRun(e: FormEvent) {
    e.preventDefault();
    if (!recipe || blocked) return;
    setRunning(true);
    try {
      const { sessionId } = await dataAdapter.runRecipe(recipe.id, values, machineId);
      navigate(`/app/sessions/${sessionId}`);
    } catch {
      setRunning(false);
    }
  }

  if (!recipes) return <Page><PageHeading heavy="Recipes" /></Page>;

  const parts = recipe ? templateParts(recipe.template) : [];
  const placed = new Set(parts.map((part) => part.key));
  const field = (key: string) => (
    <input
      value={values[key] ?? ""}
      onChange={(e) => setValues((v) => ({ ...v, [key]: e.target.value }))}
      aria-label={key}
      aria-invalid={errors[key] ? true : undefined}
      aria-describedby={errors[key] || warnings[key] ? `recipe-note-${key}` : undefined}
      inputMode={/port|context|len/i.test(key) ? "numeric" : "text"}
      spellCheck={false}
      autoCapitalize="off"
      className={`${styles.value} mono`}
      style={{ width: `${Math.max(4, (values[key] ?? "").length + 1)}ch` }}
    />
  );
  const changed = paramKeys.some((key) => values[key] !== recipe?.params[key]);
  const allowed = machines.filter((m) => recipe && (recipe.machineIds ?? [recipe.machine]).includes(m.id));

  return (
    <Page>
      <PageHeading heavy="Recipes" light={`${recipes.length} saved`} />
      <div className={styles.columns}>
        <div className={styles.list} role="group" aria-label="Saved recipes">
          {recipes.map((r) => (
            <button
              key={r.id}
              type="button"
              className={styles.recipe}
              aria-pressed={recipe?.id === r.id}
              // API ids are `<machine>/<recipe>`; keep them one path segment.
              onClick={() => navigate(`/app/recipes/${encodeURIComponent(r.id)}`)}
            >
              <span className={styles.recipeName}>{r.name}</span>{" "}
              <span className={styles.recipeMeta}>
                {machines.find((m) => m.id === r.machine)?.name ?? r.machine}, {r.category.toLowerCase()}
              </span>
            </button>
          ))}
          <p className={styles.hint}>To add one, open History and save a command that worked.</p>
        </div>

        {recipe ? (
          <form onSubmit={handleRun} className={styles.run}>
            <h2 className={styles.recipeTitle}>{recipe.name}</h2>
            <div className={`${styles.command} mono`} role="group" aria-label="Command">
              {parts.map((part, index) =>
                // The first place a parameter appears edits it; later ones follow.
                part.key && parts.findIndex((other) => other.key === part.key) === index ? (
                  <Fragment key={index}>{field(part.key)}</Fragment>
                ) : (
                  <span key={index}>{part.key ? values[part.key] : part.text}</span>
                ),
              )}
            </div>
            {paramKeys.filter((key) => !placed.has(key)).map((key) => (
              <label key={key} className={styles.extra}>
                <span className="mono">{key}</span>
                {field(key)}
              </label>
            ))}
            {paramKeys.length > 0 && <p className={styles.hint}>Change the blue parts.</p>}
            {paramKeys.map((key) =>
              errors[key] || warnings[key] ? (
                <p key={key} id={`recipe-note-${key}`} className={errors[key] ? styles.paramError : styles.paramWarning}>
                  {errors[key] ?? warnings[key]}
                </p>
              ) : null,
            )}

            <div className={styles.targets} role="group" aria-label="Run on">
              {allowed.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  className={page.tool}
                  aria-pressed={machineId === m.id}
                  disabled={m.status !== "ONLINE"}
                  onClick={() => setMachineId(m.id)}
                >
                  {m.name}
                  {m.status !== "ONLINE" && <span className={page.count}>offline</span>}
                </button>
              ))}
            </div>

            <p className={`${styles.preview} mono`}>
              {targetMachine?.name ?? machineId} $ {preview}
            </p>

            <div className={styles.runRow}>
              <button type="submit" className={styles.primary} disabled={blocked}>
                {running ? "Starting…" : `Run on ${targetMachine?.name ?? "machine"}`}
              </button>
              {changed && (
                <button type="button" className={page.action} onClick={() => setValues(recipe.params)}>
                  Reset values
                </button>
              )}
              <span className={styles.runHint}>Starts a new session and opens it.</span>
              <MockBadge />
            </div>
          </form>
        ) : (
          <p className={page.empty}>No recipes yet.</p>
        )}
      </div>
    </Page>
  );
}

function SaveRecipeForm() {
  const navigate = useNavigate();
  const [search] = useSearchParams();
  const { machines } = useLiveData();
  const machineId = search.get("machine") ?? "";
  const command = search.get("command") ?? "";
  const cwd = search.get("cwd") ?? undefined;
  const parts = useMemo(() => command.split(/(\s+)/), [command]);
  const selectable = parts.map((part, index) => ({ part, index })).filter(({ part }) => part.trim());
  const [name, setName] = useState("Saved command");
  const [id, setId] = useState("saved-command");
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const target = machines.find((machine) => machine.id === machineId);

  const params: Record<string, string> = {};
  let ordinal = 1;
  const template = parts.map((part, index) => {
    if (!selected.has(index)) return escapeTemplateLiteral(part);
    const key = `value${ordinal}`;
    ordinal += 1;
    params[key] = part;
    return `{${key}}`;
  }).join("");
  const idValid = /^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(id);
  const valid = idValid && name.trim() !== "" && command.trim() !== "" && target?.status === "ONLINE";

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!valid) return;
    setSaving(true);
    setError(null);
    try {
      await dataAdapter.saveRecipe(machineId, {
        id,
        sourceId: id,
        name: name.trim(),
        category: "SAVED",
        project: cwd,
        machine: machineId,
        machineIds: [machineId],
        template,
        params,
      });
      navigate("/app/recipes");
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : "The Machine refused the Recipe.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <Page>
      <PageHeading heavy="Save a recipe" light={`on ${target?.name ?? machineId}`} compact />
      <form onSubmit={save} className={styles.saveForm}>
        <div className={styles.saveFields}>
          <Input label="Name" value={name} onChange={(event) => setName(event.target.value)} />
          <Input
            label="ID"
            mono
            value={id}
            onChange={(event) => setId(event.target.value.toLowerCase())}
            error={idValid ? undefined : "Use lowercase letters, digits and single hyphens, e.g. train-base."}
          />
        </div>
        <fieldset className={styles.parts}>
          <legend>Which parts should you be able to change?</legend>
          {selectable.map(({ part, index }) => (
            <label key={index} className={styles.part}>
              <input
                type="checkbox"
                checked={selected.has(index)}
                onChange={() => setSelected((current) => {
                  const next = new Set(current);
                  if (next.has(index)) next.delete(index); else next.add(index);
                  return next;
                })}
              />
              <code>{part}</code>
            </label>
          ))}
        </fieldset>
        <div className={`${styles.preview} mono`} data-testid="save-recipe-template">{template}</div>
        {error && <p className={styles.paramError} role="alert">{error}</p>}
        {target?.status !== "ONLINE" && (
          <p className={styles.runHint} role="status">
            {target ? `${target.name} is offline. Recipes are saved on the Machine, so reconnect it first.` : "This Machine is no longer registered, so the Recipe cannot be saved."}
          </p>
        )}
        <div className={styles.runRow}>
          <button type="submit" className={styles.primary} disabled={!valid || saving}>
            {saving ? "Saving…" : "Save recipe"}
          </button>
        </div>
      </form>
    </Page>
  );
}
