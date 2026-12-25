import { describe, expect, it } from "vitest";

const styles = import.meta.glob<string>("/src/**/*.css", { query: "?raw", import: "default", eager: true });
const code = import.meta.glob<string>(["/src/**/*.{ts,tsx}", "!/src/**/*.test.*", "!/src/terminal/theme.ts"], { query: "?raw", import: "default", eager: true });
const TOKENS = "/src/styles/tokens.css";

const plain = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, "");
const sheets = Object.entries(styles).map(([file, css]) => [file, plain(css)] as const);
const outsideTokens = sheets.filter(([file]) => file !== TOKENS);

/** Every match of `pattern` outside the tokens, as "file: text". */
function found(pattern: RegExp, allowed: (value: string) => boolean = () => false): string[] {
  return outsideTokens.flatMap(([file, css]) =>
    [...css.matchAll(pattern)].map((match) => match[1].trim()).filter((value) => !allowed(value)).map((value) => `${file}: ${value}`),
  );
}

describe("everything is drawn from the theme", () => {
  it("really reads the stylesheets", () => {
    expect(sheets.length).toBeGreaterThan(40);
    expect(styles[TOKENS]).toContain("--accent:");
  });

  it("also themes what the browser draws: checkboxes and scrollbars", () => {
    expect([...styles[TOKENS].matchAll(/color-scheme: (\w+)/g)].map((match) => match[1])).toEqual(["dark", "light"]);
    expect(styles["/src/styles/global.css"]).toContain("accent-color: var(--accent)");
  });

  it("takes every colour from a token", () => {
    expect(found(/(#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch)\([^)]*\)|%23[0-9a-f]{6}|(?:color|background): *(?:white|black)\b)/gi)).toEqual([]);
  });

  it("has three shapes: square boxes, pill buttons and fields, round dots", () => {
    const shapes = new Set(["var(--radius)", "var(--radius-pill)", "50%"]);
    expect(found(/border-radius:([^;}]+)/g, (value) => shapes.has(value))).toEqual([]);
  });

  it("has no blur and no soft shadow: a pop-up is paper with an edge", () => {
    expect(found(/(backdrop-filter:[^;}]+)/g)).toEqual([]);
    // Any shadow must be a hard line or ring: its third length, the blur, is 0.
    const lengths = (layer: string) => layer.replace("inset", "").trim().split(/\s+/).filter((part) => /^-?[\d.]+(px)?$/.test(part)).map(parseFloat);
    const soft = (value: string) => value.replace(/\([^()]*\)/g, "").split(",").some((layer) => (lengths(layer)[2] ?? 0) !== 0);
    expect(soft("inset 0 0 0 2px var(--accent)")).toBe(false);
    expect(soft("0 8px 24px -4px var(--ink)")).toBe(true);
    expect(found(/box-shadow:([^;}]+)/g, (value) => !soft(value))).toEqual([]);
  });

  it("uses the theme's typefaces and curves", () => {
    expect(found(/font-family:([^;}]+)/g, (value) => /^(var\(--font-(ui|mono)\)|inherit)$/.test(value))).toEqual([]);
    expect(found(/(cubic-bezier\([^)]*\))/g)).toEqual([]);
    expect(found(/transition:([^;}]+)/g, (value) => value === "none" || !/\d+m?s\b/.test(value))).toEqual([]);
  });

  it("never asks for a token that does not exist", () => {
    // Defined in a stylesheet, or handed over by a component as "--name".
    const defined = new Set([
      ...sheets.flatMap(([, css]) => [...css.matchAll(/(--[\w-]+)\s*:/g)].map((match) => match[1])),
      ...Object.values(code).flatMap((text) => [...text.matchAll(/["'`](--[\w-]+)["'`]/g)].map((match) => match[1])),
    ]);
    expect(found(/var\((--[\w-]+)/g, (name) => defined.has(name))).toEqual([]);
  });
});
