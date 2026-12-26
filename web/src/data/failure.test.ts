import { describe, expect, it } from "vitest";

import type { CommandFailure } from "../protocol/CommandFailure";
import type { FailureReason } from "../protocol/FailureReason";
import { changedText, exitText, failureTitle, smallerBatch } from "./failure";

const failure = (now: string | null, before: string | null, option = "--batch-size"): CommandFailure => ({
  reason: "OUT_OF_GPU_MEMORY",
  source: "RULE",
  changed: [{ option, now, before }],
});

describe("failure words", () => {
  it("names the reason, and says so when there is none", () => {
    expect(failureTitle(failure("64", "32"))).toBe("Out of GPU memory");
    expect(failureTitle({ reason: "KILLED", source: "RULE", memory_percent: 97 })).toBe("Killed; memory was at 97 %");
    expect(failureTitle({ reason: "UNKNOWN", source: "RULE" }, 4)).toBe("Exit 4. The output does not say why.");
    expect(failureTitle({ reason: "MELTED" as FailureReason, source: "RULE" }, 4)).toBe("Exit 4. The output does not say why.");
    expect(exitText(1, "DISK_FULL")).toBe("exit 1 · the disk is full");
    expect(exitText(1)).toBe("exit 1");
  });

  it("says what changed", () => {
    expect(changedText({ option: "--lr", now: "3", before: "1" })).toBe("--lr 3 (was 1)");
    expect(changedText({ option: "--compile", now: "", before: null })).toBe("--compile (new)");
    expect(changedText({ option: "--lr", now: null, before: "1" })).toBe("--lr (removed)");
  });
});

describe("the smaller batch size", () => {
  it("changes only the value, in the form it was typed", () => {
    expect(smallerBatch("python t.py --batch-size 64 --seed 64", failure("64", "32"))).toEqual({
      label: "Open with --batch-size 32",
      command: "python t.py --batch-size 32 --seed 64",
    });
    expect(smallerBatch("python t.py --batch-size=64", failure("64", "32"))?.command).toBe("python t.py --batch-size=32");
    expect(smallerBatch("python t.py train.batch_size=64", failure("64", "32", "train.batch_size"))).toEqual({
      label: "Open with train.batch_size=32",
      command: "python t.py train.batch_size=32",
    });
  });

  it("offers nothing when it is not certain", () => {
    const command = "python t.py --batch-size 64";
    expect(smallerBatch(command, failure("64", "128"))).toBeUndefined();
    expect(smallerBatch(command, failure("64", null))).toBeUndefined();
    expect(smallerBatch(command, failure("64", "32; rm -rf ~"))).toBeUndefined();
    expect(smallerBatch(command, { ...failure("64", "32"), reason: "KILLED" })).toBeUndefined();
    expect(smallerBatch("python t.py --lr 64", failure("64", "32", "--lr"))).toBeUndefined();
    expect(smallerBatch(`${command} --batch-size 64`, failure("64", "32"))).toBeUndefined();
    expect(smallerBatch(`${command}\nrm x`, failure("64", "32"))).toBeUndefined();
    expect(smallerBatch(`${command} \u0085`, failure("64", "32"))).toBeUndefined();
    expect(smallerBatch("python t.py --batch-size '64'", failure("64", "32"))).toBeUndefined();
  });
});
