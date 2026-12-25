import { describe, expect, it } from "vitest";

const modules = import.meta.glob<string>("../**/*.module.css", { query: "?raw", import: "default", eager: true });

/** The animation names a stylesheet plays, without `none`. */
function played(css: string): string[] {
  return [...css.matchAll(/animation(?:-name)?:\s*([\w-]+)/g)].map((match) => match[1]).filter((name) => name !== "none");
}

describe("animations in CSS modules", () => {
  it("are defined in the file that plays them: a module renames its animations, so it cannot see any others", () => {
    const missing = Object.entries(modules).flatMap(([file, css]) => {
      const defined = new Set([...css.matchAll(/@keyframes\s+([\w-]+)/g)].map((match) => match[1]));
      return played(css).filter((name) => !defined.has(name)).map((name) => `${file}: ${name}`);
    });
    expect(Object.values(modules).flatMap(played).length).toBeGreaterThan(10);
    expect(missing).toEqual([]);
  });
});
