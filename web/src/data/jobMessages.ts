import type { JobMessages } from "../protocol/JobMessages";

/** Minutes after midnight as `08:00`, the way a time field holds them. */
export const clockOf = (minutes: number): string =>
  `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;

/** The minutes after midnight in a time field, or null when it holds none. */
export function minutesOf(text: string): number | null {
  const [, hours, minutes] = /^([01]?\d|2[0-3]):([0-5]\d)$/.exec(text.trim()) ?? [];
  return hours === undefined ? null : Number(hours) * 60 + Number(minutes);
}

/** When a Machine writes to the owner, in one sentence. */
export function messagesText({ evening, morning, remind_after: remind }: JobMessages): string {
  const at = [evening, morning].filter((time) => time !== null).map(clockOf).join(" and ");
  const hours = remind === null ? null : `${Math.round((remind / 60) * 100) / 100} h`;
  if (at && hours) return `Writes to you at ${at}, and ${hours} after you forget "I'm done".`;
  if (at) return `Writes to you at ${at}.`;
  return hours ? `Writes to you ${hours} after you forget "I'm done".` : "Writes to you only when a job has a question.";
}
