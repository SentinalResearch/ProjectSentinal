import type { AgentLevel } from "../../protocol/AgentLevel";

/** Levels 0–2 only: the protocol has no level 3 (decision 1, PLAN_V2_AI.md). */
export const LEVELS: { value: AgentLevel; word: string; may: string }[] = [
  { value: "OBSERVE", word: "Look", may: "It reads what Sentinal knows, and changes nothing." },
  { value: "ANNOTATE", word: "Add notes", may: "It reads, and adds notes that are marked as its own." },
  { value: "SUGGEST", word: "Suggest", may: "It reads, adds notes, and suggests what you then accept or not." },
];

const rank = (level: AgentLevel): number => LEVELS.findIndex((entry) => entry.value === level);
export const levelWord = (level: AgentLevel): string => LEVELS[rank(level)]?.word ?? level;

export interface Can {
  what: string;
  /** The level it takes, or null: no agent may, at any level. */
  level: AgentLevel | null;
}

export const CAN: Can[] = [
  { what: "See Machines, Sessions, Events and numbers", level: "OBSERVE" },
  { what: "Add notes and Events, marked as its own", level: "ANNOTATE" },
  { what: "Suggest a command or an answer that you accept", level: "SUGGEST" },
  { what: "Send you a notification", level: "SUGGEST" },
  { what: "Type into a terminal or run a command", level: null },
  { what: "Read what a terminal shows", level: null },
];

export function mayText({ level }: Can, has: AgentLevel): "Yes" | "No" | "Never" {
  if (level === null) return "Never";
  return rank(level) <= rank(has) ? "Yes" : "No";
}

/** "4 min ago"; a date once it is more than two days old. */
export function ago(at: number): string {
  const minutes = Math.round((Date.now() - at) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  return hours < 48 ? `${hours} h ago` : `on ${new Date(at).toLocaleDateString()}`;
}
