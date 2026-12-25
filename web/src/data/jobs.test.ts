import { describe, expect, it } from "vitest";

import { draftOf, EMPTY_DRAFT, specOf } from "./jobs";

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

  it("is filled in again from a Job that ran, without what it waited for", () => {
    const made = specOf({ ...draft, name: "train", gpu: "7.5", inputs: "a, b", after: [1] });
    if (!("spec" in made)) throw new Error("no spec");
    expect(specOf(draftOf(made.spec))).toEqual({ spec: { ...made.spec, after: [] } });
  });
});
