import { describe, expect, it } from "vitest";

import { countdownDots, formatClock } from "./countdown";

const count = (path: string) => (path.match(/M/g) ?? []).length;

describe("formatClock", () => {
  it("writes minutes and seconds, rounding up and never below zero", () => {
    expect(formatClock(272_000)).toBe("4:32");
    expect(formatClock(59_001)).toBe("1:00");
    expect(formatClock(5_000)).toBe("0:05");
    expect(formatClock(-1)).toBe("0:00");
  });
});

describe("countdownDots", () => {
  it("draws a dot for every second: left, passing now, gone", () => {
    const dots = countdownDots(272_000, 300_000);
    expect([count(dots.left), count(dots.now), count(dots.gone)]).toEqual([271, 1, 28]);
    expect(dots.rows).toBe(5);
  });

  it("makes room when the server locks for longer than usual", () => {
    const dots = countdownDots(400_000, 300_000);
    expect(count(dots.left) + count(dots.now) + count(dots.gone)).toBe(420);
    expect(dots.rows).toBe(7);
  });

  it("stays bounded for a very long lock", () => {
    expect(countdownDots(86_400_000, 300_000).rows).toBe(15);
  });
});
