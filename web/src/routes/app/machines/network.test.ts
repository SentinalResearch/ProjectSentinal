import { describe, expect, it } from "vitest";

import type { Machine, Session } from "../../../data/types";
import type { RegistryMachine } from "../../../protocol/RegistryMachine";
import { bend, branch, networkNodes, stem, straight, tallLayout, trunk, wideLayout, WORDS_BELOW, type Point } from "./network";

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
    for (const layout of [wideLayout(count, 690), wideLayout(count, 1400), tallLayout(count)]) {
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

  interface Box { left: number; right: number; top: number; bottom: number }
  const touch = (a: Box, b: Box) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
  const around = (point: Point, radius: number): Box => ({ left: point.x - radius, right: point.x + radius, top: point.y - radius, bottom: point.y + radius });
  /** Points along the curve `bend` draws. */
  const along = (d: string): Point[] => {
    const [turn, y0, half, , , y1, end] = d.match(/-?[\d.]+/g)!.map(Number);
    return Array.from({ length: 41 }, (_, step) => {
      const t = step / 40;
      const [a, b, c, e] = [(1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3];
      return { x: a * turn + (b + c) * half + e * end, y: (a + b) * y0 + (c + e) * y1 };
    });
  };

  it.each([690, 760, 1000, 1200, 1700])("keeps the words of up to 12 Machines clear of every ring, link and other words at %i px", (width) => {
    for (let count = 1; count <= 12; count += 1) {
      const map = wideLayout(count, width);
      const [control, ...linked] = map.nodes;
      const words: Box[] = [
        // Two lines of a name, the Sessions, the load.
        { left: control.x - map.controlWords / 2, right: control.x + map.controlWords / 2, top: control.y + WORDS_BELOW, bottom: control.y + WORDS_BELOW + 110 },
        ...linked.map((point) => ({ left: point.x + 72, right: point.x + 72 + map.linkedWords, top: point.y - 55, bottom: point.y + 55 })),
        // "This browser".
        { left: map.you.x - 45, right: map.you.x + 45, top: map.you.y + 18, bottom: map.you.y + 35 },
      ];
      const rings = map.nodes.map((point) => around(point, map.orbit + 5));
      const gap = map.orbit + 12;
      const run = trunk(control, gap, map.controlWords / 2 + 4);
      const links = linked.flatMap((point) => along(bend(run.end, point, gap)));
      // The shared run is level with the rings, ends past the words, and leaves room to bend.
      expect(run.end.x).toBeGreaterThan(control.x + map.controlWords / 2);
      for (const point of linked) expect(point.x - gap - run.end.x).toBeGreaterThan(20);
      words.forEach((box, index) => {
        expect(box.left).toBeGreaterThanOrEqual(0);
        expect(box.right).toBeLessThanOrEqual(width);
        expect(box.bottom).toBeLessThanOrEqual(map.height);
        for (const other of words.slice(index + 1)) expect(touch(box, other)).toBe(false);
        for (const ring of rings) expect(touch(box, ring)).toBe(false);
        for (const point of links) expect(touch(box, around(point, 3))).toBe(false);
      });
      // A link passes no other Machine's ring either.
      for (const point of links) for (const ring of rings) expect(touch(ring, around(point, 2.5))).toBe(false);
    }
  });

  it("draws nothing between Machines that touch, and stops clear of both ends otherwise", () => {
    expect(straight({ x: 0, y: 0 }, { x: 10, y: 0 }, 8, 8)).toBe("");
    expect(straight({ x: 0, y: 0 }, { x: 100, y: 0 }, 10, 20)).toBe("M10.0 0.0L80.0 0.0");
    expect(stem({ x: 46, y: 100 }, { x: 118, y: 300 }, 50)).toBe("M46 150V300");
    expect(branch({ x: 46, y: 100 }, { x: 118, y: 300 }, 42)).toBe("M46 300H76");
  });
});
