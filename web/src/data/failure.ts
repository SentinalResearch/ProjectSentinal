import type { ChangedOption } from "../protocol/ChangedOption";
import type { CommandFailure } from "../protocol/CommandFailure";
import type { FailureReason } from "../protocol/FailureReason";

/** The reasons in fixed words, the same ones the notifications use. */
const REASONS: Record<Exclude<FailureReason, "UNKNOWN">, string> = {
  OUT_OF_GPU_MEMORY: "out of GPU memory",
  KILLED: "killed",
  MISSING_MODULE: "a module is missing",
  MISSING_FILE: "a file is missing",
  COMMAND_NOT_FOUND: "command not found",
  PERMISSION_DENIED: "permission denied",
  PORT_IN_USE: "the port is in use",
  DISK_FULL: "the disk is full",
  TEST_FAILED: "a test failed",
  BUILD_FAILED: "the build failed",
  PROGRAM_ERROR: "the program reported an error",
};

/** The reason in words; undefined for none, UNKNOWN, or one from a newer Machine. */
export function reasonWords(reason: FailureReason | null | undefined): string | undefined {
  return reason && Object.hasOwn(REASONS, reason) ? REASONS[reason as keyof typeof REASONS] : undefined;
}

/** `exit 1 · out of GPU memory`: an Event's line, with nothing from the output. */
export function exitText(exitCode: number, reason?: FailureReason | null): string {
  const words = reasonWords(reason);
  return words ? `exit ${exitCode} · ${words}` : `exit ${exitCode}`;
}

/** The headline of an explanation: "Out of GPU memory", "Killed; memory was at 97 %". */
export function failureTitle(failure: CommandFailure, exitCode?: number): string {
  const words = reasonWords(failure.reason);
  // A guess about one line is not a reason: the headline claims nothing.
  if (!words && failure.source === "MODEL" && failure.proof) return exitCode === undefined ? "It failed" : `Exit ${exitCode}`;
  if (!words) return `${exitCode === undefined ? "It failed" : `Exit ${exitCode}`}. The output does not say why.`;
  const title = words[0].toUpperCase() + words.slice(1);
  return failure.memory_percent === undefined ? title : `${title}; memory was at ${failure.memory_percent} %`;
}

/** `--batch-size 64 (was 32)`, `--compile (new)`, `--locked (removed)`. */
export function changedText({ option, now, before }: ChangedOption): string {
  const value = (text: string) => text || "without a value";
  if (now === null) return `${option} (removed)`;
  if (before === null) return `${`${option} ${now}`.trimEnd()} (new)`;
  return `${option} ${value(now)} (was ${value(before)})`;
}

const BATCH_SIZE = /^(--?)?(\w+[._-])*(batch[_-]?size|bs)$/i;
const COUNT = /^[1-9]\d{0,8}$/;

/**
 * The one suggestion (6.6): out of GPU memory after the batch size went up
 * offers the same Command with the size that worked. Built from the owner's own
 * Command, never from output. Undefined whenever it is not certain.
 */
export function smallerBatch(command: string, failure: CommandFailure): { label: string; command: string } | undefined {
  if (failure.reason !== "OUT_OF_GPU_MEMORY") return undefined;
  const sizes = (failure.changed ?? []).filter(({ option }) => BATCH_SIZE.test(option));
  if (sizes.length !== 1) return undefined;
  const [{ option, now, before }] = sizes;
  if (now === null || before === null || !COUNT.test(now) || !COUNT.test(before) || Number(before) >= Number(now)) return undefined;
  // It is typed into a shell: a line break would start it, and a Tab completes.
  if (/\p{Cc}/u.test(command)) return undefined;
  const typed = new RegExp(`(^|\\s)(${option.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?:=|\\s+))${now}(?=\\s|$)`, "g");
  if ([...command.matchAll(typed)].length !== 1) return undefined;
  return {
    label: `Open with ${option}${option.startsWith("-") ? " " : "="}${before}`,
    command: command.replace(typed, (_match, space: string, name: string) => `${space}${name}${before}`),
  };
}
