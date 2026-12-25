import { describe, expect, it } from "vitest";

import type { Machine, Session } from "../../../data/types";
import { cells, headline, machineFact, orderNeeds, runningRow, splitSessions } from "./overview";

const NOW = new Date(2026, 0, 1, 11, 0).getTime();

function session(id: string, state: Session["state"], extra: Partial<Session> = {}): Session {
  return { id, machine: "rtx", name: id, state, ...extra };
}

const rtx: Machine = { id: "rtx", name: "RTX-PC", os: "Linux", hardware: "", status: "ONLINE" };

describe("what needs you, in order", () => {
  it("puts a question you can answer here first, then failures, then stalls", () => {
    const order = orderNeeds([
      session("stuck", "STALLED"),
      session("log", "WAITING", { prompt: "Password:" }),
      session("pytest", "FAILED"),
      session("npm", "WAITING", { prompt: "Continue? [y/N]" }),
    ]);
    expect(order.map((entry) => entry.id)).toEqual(["npm", "log", "pytest", "stuck"]);
  });

  it("puts the newest first within a kind", () => {
    const order = orderNeeds([session("old", "FAILED", { updatedAt: 1 }), session("new", "FAILED", { updatedAt: 2 })]);
    expect(order.map((entry) => entry.id)).toEqual(["new", "old"]);
  });
});

describe("the parts of the page", () => {
  it("gives every live Session exactly one place, and leaves finished ones to Done", () => {
    const parts = splitSessions([
      session("npm", "WAITING"),
      session("train", "RUNNING"),
      session("away", "DISCONNECTED"),
      session("zsh", "IDLE"),
      session("new", "CREATED"),
      session("old", "COMPLETED"),
      session("part", "RUNNING", { group: "run/a" }),
    ]);
    expect(parts.needs.map((entry) => entry.id)).toEqual(["npm"]);
    expect(parts.running.map((entry) => entry.id)).toEqual(["train", "away"]);
    expect(parts.idle.map((entry) => entry.id)).toEqual(["zsh", "new"]);
    // The grouped one shows in its run's card, but it is still fine.
    expect(parts.fine).toBe(5);
  });
});

describe("the headline", () => {
  it("counts what needs you and what is fine", () => {
    expect(headline(5, 8)).toEqual(["5 need you", "8 are fine"]);
    expect(headline(1, 1)).toEqual(["1 needs you", "1 is fine"]);
    expect(headline(2, 0)).toEqual(["2 need you", ""]);
  });

  it("is quiet when nothing needs you, and says when there is nothing at all", () => {
    expect(headline(0, 3)).toEqual(["All quiet", "3 are fine"]);
    expect(headline(0, 0)).toEqual(["All quiet", "no sessions"]);
  });
});

describe("a running row", () => {
  it("shows measured progress and the clock time it should end", () => {
    const row = runningRow(
      session("train", "RUNNING", {
        progress: { current: 68, total: 100, unit: "epoch" },
        estimate: { basis: "COUNTS", confidence: "HIGH", left_secs: 45 * 60 } as Session["estimate"],
      }),
      rtx,
      NOW,
    );
    expect(row).toMatchObject({ percent: 68, kind: "measured", end: "ends 11:45", label: "68 % done" });
  });

  it("marks a guess and an agent's own count as what they are", () => {
    const guess = runningRow(session("a", "RUNNING", { progress: { current: 40, total: 100, unit: "%", inferred: true } }), rtx, NOW);
    expect(guess).toMatchObject({ kind: "guess", end: "≈ 40 %", label: "about 40 % done (Sentinal thinks, read off the screen)" });
    const told = runningRow(
      session("b", "RUNNING", {
        codingAgent: { agent: "CLAUDE", working: true, toolUses: 1 },
        agentState: { status: "WORKING", step: 2, steps: 4, reportedAt: 1 },
      }),
      rtx,
      NOW,
    );
    expect(told).toMatchObject({ kind: "reported", percent: 50, end: "claude says 2/4", label: "step 2 of 4 (claude says, not measured)" });
  });

  it("without progress says what it is, and for how long", () => {
    expect(runningRow(session("vllm", "RUNNING", { command: "vllm serve --port 8000", runningFor: "13h52m" }), rtx, NOW)).toMatchObject({
      percent: null,
      words: "Port 8000",
      end: "13h52m",
    });
  });

  it("never shows an unreachable Machine's Session as live", () => {
    const row = runningRow(
      session("away", "DISCONNECTED", { progress: { current: 1, total: 2, unit: "epoch" }, runningFor: "3h" }),
      { ...rtx, status: "DISCONNECTED", lastSeen: "3m" },
      NOW,
    );
    expect(row).toMatchObject({ percent: null, words: "RTX-PC is disconnected", end: "seen 3m ago" });
  });
});

describe("a Machine", () => {
  it("shows the GPU memory in use when it has a GPU, else its memory", () => {
    expect(machineFact(rtx, { at: 1, cpuPct: 41, gpuPct: 96, vramPct: 89 }, NOW)).toEqual({ percent: 89, text: "GPU memory 89 %, GPU 96 %" });
    expect(machineFact(rtx, { at: 1, cpuPct: 12.4, ramPct: 40 }, NOW)).toEqual({ percent: 40, text: "Memory 40 %, CPU 12 %" });
  });

  it("says when it is away, late, or has sent nothing yet, instead of drawing a number", () => {
    const sample = { at: 1, cpuPct: 1, ramPct: 1 };
    expect(machineFact({ ...rtx, status: "OFFLINE", lastSeen: "14m" }, sample, NOW)).toEqual({ percent: null, text: "Offline · last seen 14m ago" });
    expect(machineFact({ ...rtx, freshness: "STALE", syncedAt: NOW - 14_400 }, undefined, NOW)).toEqual({
      percent: null,
      text: "Online · updated 14 s ago",
    });
    expect(machineFact(rtx, undefined, NOW)).toEqual({ percent: null, text: "Online" });
  });
});

describe("dots", () => {
  it("never round a little up from nothing or almost-done up to done", () => {
    expect(cells(0, 27)).toBe(0);
    expect(cells(0.4, 27)).toBe(1);
    expect(cells(50, 27)).toBe(14);
    expect(cells(99.6, 27)).toBe(26);
    expect(cells(100, 27)).toBe(27);
    expect(cells(140, 27)).toBe(27);
  });
});
