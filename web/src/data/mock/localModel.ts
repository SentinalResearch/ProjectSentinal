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
  test: null,
  results: [],
});
const machines = new Map<string, LocalModel>();

export function resetLocalModels(): void {
  machines.clear();
}

/** Each time the page looks, the demo's full test is 40 questions further. */
function goneOn(now: LocalModel): LocalModel {
  if (!now.test || !now.model || !now.engine) return now;
  const done = now.test.done + 40;
  if (done < now.test.total) return { ...now, test: { ...now.test, done } };
  const own = now.engine === "SENTINAL";
  const result = {
    at: Date.now(), model: now.model, engine: now.engine, release: "2.16.0", total: 120, right: own ? 114 : 113, wrong_line: 3,
    made_up: own ? 3 : 4, missed: 0, failed: 0, typical_ms: own ? 98 : 190, slowest_ms: own ? 1_598 : 2_100, load_ms: 640, memory_bytes: 1_480_000_000,
  };
  return { ...now, test: null, results: [...now.results, result] };
}

/** The demo answers like the real model did: one of the five cases is wrong. */
export const mockLocalModel: DataAdapter["localModel"] = async (machineId, change) => {
  const machine = store.machines.find((entry) => entry.id === machineId);
  if (machine?.status !== "ONLINE") throw new Error("The Machine is not online.");
  const now = goneOn(machines.get(machineId) ?? off());
  machines.set(machineId, now);
  if (change?.type === "SET_LOCAL_MODEL") {
    machines.set(machineId, { ...off(), results: now.results, on: change.choice !== null, model: change.choice?.model ?? null, engine: change.choice?.engine ?? null });
  } else if (change?.type === "TEST_LOCAL_MODEL") {
    if (!now.on) throw new Error("Turn the local model on first.");
    machines.set(machineId, { ...now, running: true, test: change.run ? { done: 0, total: 120 } : null });
  } else if (change) {
    if (!now.on) throw new Error("Turn the local model on first.");
    const known = CASES.find((entry) => entry.command === change.command);
    const line = known ? (known.command === "bash clean.sh" ? 2 : known.line) : change.lines.length;
    machines.set(machineId, { ...now, running: true, tries: [...now.tries, { id: change.id, state: "ANSWERED", line, took_ms: now.engine === "SENTINAL" ? 100 : 200 }] });
  }
  return delay(machines.get(machineId) ?? now);
};
