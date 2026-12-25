import { describe, expect, it } from "vitest";

import { terminalColours } from "./theme";

const tokens = import.meta.glob<string>("/src/styles/tokens.css", { query: "?raw", import: "default", eager: true })["/src/styles/tokens.css"];

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const part = parseInt(hex.slice(at, at + 2), 16) / 255;
    return part <= 0.03928 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

describe("terminal colours", () => {
  it.each(["dark", "light"] as const)("uses the page's own terminal surface in %s", (name) => {
    const { theme } = terminalColours(name);
    expect(tokens).toContain(`--term-bg: ${theme.background}; --term-fg: ${theme.foreground};`);
  });

  it("keeps every program colour readable on paper", () => {
    const { theme, minimumContrastRatio } = terminalColours("light");
    expect(minimumContrastRatio).toBe(4.5);
    for (const [name, colour] of Object.entries(theme)) {
      if (name === "background" || name === "cursorAccent" || name === "selectionBackground") continue;
      expect(contrast(String(colour), theme.background!), name).toBeGreaterThanOrEqual(4.5);
    }
  });
});
