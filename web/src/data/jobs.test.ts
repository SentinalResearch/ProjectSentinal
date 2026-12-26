import { describe, expect, it } from "vitest";

import { draftOf, EMPTY_DRAFT, limitsText, specOf } from "./jobs";

const draft = { ...EMPTY_DRAFT, cwd: "~/work", command: "python train.py" };

describe("a Job's form", () => {
  it("becomes the Job the owner described", () => {
    expect(specOf({ ...draft, name: " train ", gpu: "20 GB", inputs: "data, config.yaml,", proof: "out.bin", after: [3] })).toEqual({
      spec: {
        name: "train", cwd: "~/work", command: "python train.py", inputs: ["data", "config.yaml"],
        after: [3], gpu_memory_bytes: 20 * 1024 ** 3, proof: "out.bin",
      },
    });
  });

  it("is named after its command when it has no name, and needs no GPU by default", () => {
    expect(specOf(draft)).toMatchObject({ spec: { name: "python train.py", gpu_memory_bytes: null, proof: null } });
  });

  it("says what is missing or wrong", () => {
    expect(specOf({ ...draft, command: " " })).toEqual({ problem: expect.stringContaining("command") });
    expect(specOf({ ...draft, cwd: "work" })).toEqual({ problem: expect.stringContaining("folder") });
    expect(specOf({ ...draft, gpu: "lots" })).toEqual({ problem: expect.stringContaining("GPU") });
    expect(specOf({ ...draft, gpu: "0" })).toEqual({ problem: expect.stringContaining("GPU") });
  });

  it("takes a time with its unit, and leaves both limits out when they are not set", () => {
    const specFor = (retries: string, limit: string) => specOf({ ...draft, retries, limit });
    for (const [limit, minutes] of [["90m", 90], ["12 h", 720], ["2D", 2880]] as const) {
      expect(specFor("2", limit)).toMatchObject({ spec: { retries: 2, time_limit_ms: minutes * 60_000 } });
    }
    for (const unset of [specFor("", ""), specFor("0", " ")]) {
      if (!("spec" in unset)) throw new Error("no spec");
      expect(Object.keys(unset.spec)).not.toEqual(expect.arrayContaining(["retries"]));
      expect(Object.keys(unset.spec)).not.toEqual(expect.arrayContaining(["time_limit_ms"]));
      expect(limitsText(unset.spec)).toBeNull();
    }
    for (const wrong of ["12", "0m", "31d", "1.5h", "soon"]) {
      expect(specFor("", wrong)).toEqual({ problem: expect.stringContaining("time limit") });
    }
    for (const wrong of ["6", "-1", "1.5", "x"]) {
      expect(specFor(wrong, "")).toEqual({ problem: expect.stringContaining("again") });
    }
  });

  it("is filled in again from a Job that ran, without what it waited for", () => {
    const made = specOf({ ...draft, name: "train", gpu: "7.5", inputs: "a, b", retries: "1", limit: "36h", after: [1] });
    if (!("spec" in made)) throw new Error("no spec");
    expect(specOf(draftOf(made.spec))).toEqual({ spec: { ...made.spec, after: [] } });
  });
});
