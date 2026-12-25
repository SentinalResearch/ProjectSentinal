import { describe, expect, it } from "vitest";

import type { Machine, Session } from "../../../data/types";
import type { RegistryMachine } from "../../../protocol/RegistryMachine";
import { branch, networkNodes, straight, tallLayout, wideLayout, type Point } from "./network";

const machine = (id: string, over: Partial<Machine> = {}) => ({ id, name: id, status: "ONLINE", ...over }) as Machine;
const session = (id: string, on: string, state: Session["state"]) => ({ id, name: id, machine: on, state }) as Session;
const control = (id: string) => [{ machine_id: id, role: "CONTROL" }] as RegistryMachine[];
const apart = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);

describe("the Machines as a network", () => {
  it("puts the control first, then the others by name, and leaves revoked ones out", () => {
    const nodes = networkNodes([machine("pc"), machine("book"), machine("mini"), machine("old", { status: "REVOKED" })], control("mini"), []);
    expect(nodes.map((node) => node.machine.id)).toEqual(["mini", "book", "pc"]);
    expect(nodes.map((node) => node.control)).toEqual([true, false, false]);
  });

  it("treats the first Machine as the one you are connected to when there is no registry", () => {
    expect(networkNodes([machine("only")], [], [])[0].control).toBe(true);
  });

  it("shows a link as down when its Machine does not answer", () => {
    const nodes = networkNodes([machine("mini"), machine("pc", { status: "DISCONNECTED" })], control("mini"), []);
    expect(nodes.map((node) => node.link)).toEqual(["live", "down"]);
  });

  it("counts open Sessions with the ones that need you first, and not the finished ones", () => {
    const sessions = [
      session("shell", "mini", "IDLE"),
      session("train", "mini", "RUNNING"),
      session("ask", "mini", "WAITING"),
      session("done", "mini", "COMPLETED"),
      session("elsewhere", "pc", "RUNNING"),
    ];
    const [mini] = networkNodes([machine("mini"), machine("pc")], control("mini"), sessions);
    expect(mini.sessions).toEqual(["needs", "running", "idle"]);
    expect(mini.needs).toBe(1);
  });
});

describe("the map's layout", () => {
  it.each(Array.from({ length: 12 }, (_, index) => index + 1))("keeps %i Machines apart and inside the drawing", (count) => {
    for (const layout of [wideLayout(count), tallLayout(count)]) {
      expect(layout.nodes).toHaveLength(count);
      layout.nodes.forEach((point, index) => {
        expect(point.x - layout.orbit).toBeGreaterThanOrEqual(0);
        expect(point.x + layout.orbit).toBeLessThanOrEqual(layout.width);
        expect(point.y - layout.orbit).toBeGreaterThanOrEqual(0);
        expect(point.y + layout.orbit).toBeLessThanOrEqual(layout.height);
        for (const other of layout.nodes.slice(index + 1)) expect(apart(point, other)).toBeGreaterThan(2 * layout.orbit);
      });
    }
  });

  it("draws nothing between Machines that touch, and stops clear of both ends otherwise", () => {
    expect(straight({ x: 0, y: 0 }, { x: 10, y: 0 }, 8, 8)).toBe("");
    expect(straight({ x: 0, y: 0 }, { x: 100, y: 0 }, 10, 20)).toBe("M10.0 0.0L80.0 0.0");
    expect(branch({ x: 46, y: 100 }, { x: 118, y: 300 }, 50)).toBe("M46 150V300H68");
  });
});
