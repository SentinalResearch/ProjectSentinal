import { describe, expect, it } from "vitest";

import type { Machine, Session } from "../../../data/types";
import { islandLocation } from "./location";

function session(id: string, state: Session["state"], extra: Partial<Session> = {}): Session {
  return { id, machine: "rtx", name: id, state, ...extra };
}

const machines: Machine[] = [{ id: "rtx", name: "RTX-PC", os: "Linux", hardware: "", status: "ONLINE" }];

describe("island location", () => {
  const sessions = [session("rtx:7", "RUNNING", { name: "Qwen Training", project: "TIM" })];

  it("names pages", () => {
    expect(islandLocation("/app/overview", "", machines, sessions)).toEqual({ kind: "page", name: "Sessions" });
    expect(islandLocation("/app/settings/machines", "", machines, sessions)).toEqual({ kind: "page", name: "Settings" });
    expect(islandLocation("/app/overview", "?machine=rtx", machines, sessions)).toEqual({ kind: "page", name: "RTX-PC" });
    expect(islandLocation("/app/projects/tim", "", machines, sessions)).toEqual({ kind: "page", name: "#TIM" });
  });

  it("names a Session as machine › title", () => {
    expect(islandLocation("/app/sessions/rtx%3A7/terminal", "", machines, sessions)).toEqual({
      kind: "session",
      sessionId: "rtx:7",
      machine: "RTX-PC",
      title: "Qwen Training",
    });
  });
});
