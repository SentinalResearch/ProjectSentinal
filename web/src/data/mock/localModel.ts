import type { LocalModel } from "../../protocol/LocalModel";
import { CASES, KNOWN_MODELS } from "../../routes/app/model/modelFacts";
import type { DataAdapter } from "../adapter";
import { delay, store } from "./store";

const [FAST, FIRST] = KNOWN_MODELS;
const off = (): LocalModel => ({
  on: false,
  model: null,
  engine: null,
  running: false,
  waiting: 0,
  problem: null,
  models: [FAST, FIRST].map((model) => ({ id: model.id, name: `${model.file}.gguf`, size_bytes: model.bytes })),
  engines: ["SENTINAL", "LLAMA_SERVER"],
  tries: [],
});
const machines = new Map<string, LocalModel>();

export function resetLocalModels(): void {
  machines.clear();
}

/** The demo answers like the real model did: one of the five cases is wrong. */
export const mockLocalModel: DataAdapter["localModel"] = async (machineId, change) => {
  const machine = store.machines.find((entry) => entry.id === machineId);
  if (machine?.status !== "ONLINE") throw new Error("The Machine is not online.");
  const now = machines.get(machineId) ?? off();
  if (change?.type === "SET_LOCAL_MODEL") {
    machines.set(machineId, { ...off(), on: change.choice !== null, model: change.choice?.model ?? null, engine: change.choice?.engine ?? null });
  } else if (change) {
    if (!now.on) throw new Error("Turn the local model on first.");
    const known = CASES.find((entry) => entry.command === change.command);
    const line = known ? (known.command === "bash clean.sh" ? 2 : known.line) : change.lines.length;
    machines.set(machineId, { ...now, running: true, tries: [...now.tries, { id: change.id, state: "ANSWERED", line, took_ms: now.engine === "SENTINAL" ? 100 : 200 }] });
  }
  return delay(machines.get(machineId) ?? now);
};
