import type { JobAnswer } from "../protocol/JobAnswer";
import type { JobQuestionKind } from "../protocol/JobQuestionKind";
import type { MachineUse } from "../protocol/MachineUse";
import type { MachineUseSettings } from "../protocol/MachineUseSettings";
import type { PauseHow } from "../protocol/PauseHow";
import type { PauseOption } from "../protocol/PauseOption";
import type { JobView } from "./jobs";
import type { Recipe } from "./types";

const GIB = 1024 ** 3;

/** `20 GB`, `1.5 GB`. */
export const gib = (bytes: number): string => `${Math.round((bytes / GIB) * 10) / 10} GB`;

/** `25 min`, `2 h 5 min`: a cost, not a clock. */
export function about(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  if (minutes < 1) return "less than a minute";
  return minutes < 120 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

export const PAUSE_WORD: Record<PauseHow, string> = {
  AFTER_CHECKPOINT: "After its next checkpoint",
  NOW: "Stop it now",
  FREEZE: "Freeze it",
};

/** What a way to pause costs, in one or two sentences. */
export function pauseCost({ how, loses_ms: loses, ready_in_ms: ready, keeps_bytes: keeps }: PauseOption): string {
  if (how === "FREEZE") return `Stops at once and loses nothing. It keeps ${keeps === null ? "its memory" : `${gib(keeps)} of GPU memory`}, so nothing else starts.`;
  if (how === "NOW") {
    return loses === null ? "Frees the GPU. How much work is lost is not known." : `Frees the GPU. Loses ${about(loses)} of work.`;
  }
  return `Frees the GPU. ${ready === null ? "When the next checkpoint comes is not known." : `Ready in ${ready < 30_000 ? "" : "about "}${about(ready)}.`}`;
}

/** What a paused Job goes on from, or null while it is not paused. */
export function pausedText({ state, pause }: JobView): string | null {
  if (state !== "PAUSED" || !pause) return null;
  if (pause.how === "FREEZE") return `Frozen. It keeps ${pause.holds_bytes === null ? "its memory" : `${gib(pause.holds_bytes)} of GPU memory`}.`;
  return pause.checkpoint ? `Goes on from ${pause.checkpoint.path}.` : "No checkpoint was found.";
}

/** The answer as a button. */
export function answerWord(answer: JobAnswer, kind: JobQuestionKind): string {
  if (kind === "TIME_LIMIT" && answer === "KEEP_RUNNING") return "Let it run on";
  switch (answer) {
    case "WAIT": return kind === "MAKE_ROOM" ? "Wait for its checkpoint" : "Wait";
    case "STOP_NOW": return "Stop it now";
    case "FREEZE": return "Freeze it";
    case "END": return kind === "MAKE_ROOM" ? "End the job" : "End it with force";
    case "KEEP_RUNNING": return "Keep it running";
  }
}

const USE_WORD: Record<MachineUse["state"], string> = {
  CLEARING: "Making room for you.",
  YOURS: "Yours. The queue starts nothing.",
  GIVING_BACK: "Giving it back to the queue.",
};
export const useText = (use: Pick<MachineUse, "state">): string => USE_WORD[use.state];

/** What "I'm using this" will do. */
export function useEffectText({ recipe_id: id, all_jobs: all }: MachineUseSettings, recipes: Recipe[]): string {
  const name = recipes.find((recipe) => (recipe.sourceId ?? recipe.id) === id)?.name ?? id;
  return `Pauses ${all ? "any job that runs" : "the job on the GPU"}${name ? `, then starts ${name}` : ""}. The queue waits until you are done.`;
}
