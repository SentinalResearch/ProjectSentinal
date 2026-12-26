import { useState, type FormEvent } from "react";

import { CopyButton } from "../../components/CopyButton";
import { Input } from "../../components/Input";
import { dataAdapter } from "../../data";
import type { AgentLevel } from "../../protocol/AgentLevel";
import type { CreatedAgent } from "../../protocol/CreatedAgent";
import { CAN, LEVELS, levelWord, mayText } from "./agentLevels";
import { PickList } from "./page/Parts";
import parts from "./page/Parts.module.css";

const NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$/;

/** A name and a level: all an agent needs to get its key. */
export function AgentForm({ onCreated, onClose }: { onCreated: (created: CreatedAgent) => void; onClose: () => void }) {
  const [name, setName] = useState("");
  const [level, setLevel] = useState<AgentLevel>("OBSERVE");
  const [problem, setProblem] = useState<string>();
  const [busy, setBusy] = useState(false);

  async function create(event: FormEvent) {
    event.preventDefault();
    const trimmed = name.trim();
    if (!NAME.test(trimmed)) {
      setProblem("Use 1–32 letters, digits, '.', '_' or '-', starting with a letter or digit.");
      return;
    }
    setBusy(true);
    setProblem(undefined);
    try {
      onCreated(await dataAdapter.agents.create(trimmed, level));
    } catch (error) {
      setProblem(error instanceof Error ? error.message : "Could not add the agent.");
      setBusy(false);
    }
  }
  return (
    <form className={parts.box} aria-label="Add an agent" noValidate onSubmit={(event) => void create(event)}>
      <Input label="Name" placeholder="claude" value={name} maxLength={32} autoComplete="off" spellCheck={false} onChange={(event) => setName(event.target.value)} />
      <PickList
        label="Level"
        value={level}
        options={LEVELS.map((entry) => ({ value: entry.value, title: entry.word, detail: entry.may }))}
        onChange={setLevel}
      />
      <p className={parts.dim}>
        It may: {CAN.filter((can) => mayText(can, level) === "Yes").map(({ what }) => what.charAt(0).toLowerCase() + what.slice(1)).join("; ")}.
      </p>
      {problem && <p className={parts.problem} role="alert">{problem}</p>}
      <div className={parts.tools}>
        <button type="submit" className={parts.go} disabled={busy}>Create key</button>
        <button type="button" className={parts.link} onClick={onClose}>Cancel</button>
        <span className={parts.dim}>The key is shown once.</span>
      </div>
    </form>
  );
}

/** The key, this once, and how to give it to Claude Code. */
export function AgentKey({ created, onDone }: { created: CreatedAgent; onDone: () => void }) {
  const command = `claude mcp add sentinal --env SENTINAL_AGENT_TOKEN=<token> -- sentinal mcp --control ${window.location.origin}`;
  return (
    <section className={parts.box} data-ask aria-label="New agent key">
      <p><strong>The key of {created.agent.name}</strong>, level {levelWord(created.agent.level)}</p>
      <code className={parts.code}>{created.token}</code>
      <p>It is shown only now. Sentinal keeps just a fingerprint. Store it in the agent's settings.</p>
      <p className={parts.dim}>Add it to Claude Code:</p>
      <code className={parts.code}>{command}</code>
      <div className={parts.tools}>
        <button type="button" className={parts.go} onClick={onDone}>I've saved it</button>
        <CopyButton text={created.token} label="Copy key" />
      </div>
    </section>
  );
}
