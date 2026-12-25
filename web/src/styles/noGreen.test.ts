import { describe, expect, it } from "vitest";

/** Files whose styles we own; program colours inside a terminal are not ours and are not in here. */
const sources = {
  ...import.meta.glob<string>("/src/**/*.css", { query: "?raw", import: "default", eager: true }),
  ...import.meta.glob<string>(["/src/**/*.{ts,tsx}", "!/src/**/*.test.*", "!/src/terminal/theme.ts"], { query: "?raw", import: "default", eager: true }),
};

function isGreen(hex: string): boolean {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));
  return g > r + 15 && g > b + 15;
}

describe("colours", () => {
  it("has no green: running is black or white, and blue means it needs you or is selected", () => {
    // The colours themselves were really read, not an empty stub.
    expect(sources["/src/styles/tokens.css"]).toMatch(/--s-running-fg: #F2F2F0/);
    const found = Object.entries(sources).flatMap(([path, text]) =>
      (text.match(/#[0-9a-f]{6}\b/gi) ?? []).filter(isGreen).map((hex) => `${path}: ${hex}`),
    );
    expect(found).toEqual([]);
  });
});
