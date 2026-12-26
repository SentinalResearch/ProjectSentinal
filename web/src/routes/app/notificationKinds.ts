import type { NotificationRuleSet, NotificationRules } from "../../data/types";

export type Kind = keyof NotificationRuleSet;

export const KINDS: { key: Kind; label: string; means: string }[] = [
  { key: "finished", label: "Finished", means: "A long command ended well." },
  { key: "error", label: "Failed", means: "A long command failed, with the reason when it is known." },
  { key: "waiting", label: "Waiting for you", means: "Something asks a question." },
  { key: "stalled", label: "Stalled", means: "No output and no work for a while." },
  { key: "checkpoint", label: "Checkpoint saved", means: "Often many in one training run." },
  { key: "progress", label: "Progress", means: "Every step forward. Very many." },
];

/** Mirrors `NotificationRuleSet::default()`, used until a Machine reports its own default. */
export const BASE_DEFAULT: NotificationRuleSet = { finished: true, error: true, stalled: true, waiting: true, checkpoint: false, progress: false };

export const usualOf = (rules: NotificationRules, machineId: string): NotificationRuleSet => rules[`${machineId}:default`] ?? BASE_DEFAULT;

/** How a Session's own rules differ from its Machine's, in words; null when they do not. */
export function differenceText(own: NotificationRuleSet | undefined, usual: NotificationRuleSet): string | null {
  if (!own) return null;
  const words = (on: boolean) => KINDS.filter(({ key }) => own[key] !== usual[key] && own[key] === on).map(({ label }) => label.toLowerCase());
  const [more, less] = [words(true), words(false)];
  return [more.length > 0 && `Also: ${more.join(", ")}`, less.length > 0 && `Not: ${less.join(", ")}`].filter(Boolean).join(". ") || null;
}
