import { describe, expect, it } from "vitest";

import { escapeTemplateLiteral, previewTemplate, templateParts } from "./recipeTemplate";

describe("recipe templates", () => {
  it("escapes literal braces the way the daemon's Recipe grammar expects", () => {
    expect(escapeTemplateLiteral("'{print $1}'")).toBe("'{{print $1}}'");
  });

  it("previews values and collapses escaped braces back to literals", () => {
    expect(previewTemplate("awk '{{print $1}}' {file}", { file: "data.csv" })).toBe("awk '{print $1}' data.csv");
    expect(previewTemplate("echo {missing}", {})).toBe("echo {missing}");
  });

  it("cuts a template into text and parameters, with escaped braces as text", () => {
    expect(templateParts("serve {model} --port {port}")).toEqual([
      { text: "serve " },
      { text: "{model}", key: "model" },
      { text: " --port " },
      { text: "{port}", key: "port" },
    ]);
    expect(templateParts("awk '{{print}}' {file}")).toEqual([{ text: "awk '{print}' " }, { text: "{file}", key: "file" }]);
    expect(templateParts("cargo test")).toEqual([{ text: "cargo test" }]);
  });
});
