import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import type { PauseCheckView } from "../../data/types";
import { GpuUseCard, pauseText } from "./GpuUseCards";

const NOW = 10_000_000;
const check = (fields: Partial<PauseCheckView>): PauseCheckView => ({
  sessionId: "m:1", verdict: "UNKNOWN", startedAt: NOW - 2 * 3_600_000, ...fields,
});

describe("pauseText", () => {
  it("never promises that a checkpoint can be resumed", () => {
    const text = pauseText(check({
      verdict: "CHECKPOINT_SAVED",
      checkpoint: { path: "out/checkpoint-9", savedAt: NOW - 60_000, sizeBytes: 1 },
    }), NOW);
    expect(text.headline).toBe("Probably");
    expect(text.reason).toContain("out/checkpoint-9 was saved 1m ago");
    expect(text.reason).toContain("Sentinal cannot check that");
  });

  it("gives a reason for every other verdict", () => {
    expect(pauseText(check({ verdict: "NO_CHECKPOINT" }), NOW).reason).toContain("lose 2h 0m of work");
    expect(pauseText(check({ verdict: "CHECKPOINT_SAVING" }), NOW).headline).toBe("Not right now");
    expect(pauseText(check({ verdict: "SERVER" }), NOW).headline).toBe("Yes");
    expect(pauseText(check({ unknownReason: "its folder is not known" }), NOW).reason).toContain("its folder is not known");
  });
});

describe("GpuUseCard", () => {
  it("says when the driver does not report memory by process", () => {
    render(<GpuUseCard sessions={[]} gpus={[{ index: 0, usedBytes: 5, totalBytes: 9, holders: [{ pid: 7 }] }]} />);
    expect(screen.getByText("not reported")).toBeInTheDocument();
    expect(screen.getByText("Process details not visible")).toBeInTheDocument();
    expect(screen.getByText(/does not report every process/)).toBeInTheDocument();
  });
});
