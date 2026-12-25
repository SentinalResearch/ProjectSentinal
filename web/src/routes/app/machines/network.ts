import { needsAttention, FINISHED_STATES } from "../../../data/format";
import { isDelayed } from "../../../data/machine-status";
import type { Machine, Session } from "../../../data/types";
import type { RegistryMachine } from "../../../protocol/RegistryMachine";

/** How a Machine reaches the control: updates arriving, arriving late, or nothing. */
export type LinkState = "live" | "late" | "down";

export interface NetworkNode {
  machine: Machine;
  control: boolean;
  link: LinkState;
  /** One entry per open Session, the ones that need you first. */
  sessions: ("needs" | "running" | "idle")[];
  needs: number;
}

/**
 * The Machines as a network: the control first, then the ones linked to it.
 * Without a registry (this daemon is not a control) the first Machine is the
 * one you are connected to.
 */
export function networkNodes(machines: Machine[], registry: RegistryMachine[], sessions: Session[]): NetworkNode[] {
  const known = machines.filter((machine) => machine.status !== "REVOKED");
  const controlId = registry.find((entry) => entry.role === "CONTROL")?.machine_id;
  const control = known.find((machine) => machine.id === controlId) ?? known[0];
  return known
    .map((machine): NetworkNode => {
      const open = sessions.filter((session) => session.machine === machine.id && (needsAttention(session) || !FINISHED_STATES.has(session.state)));
      const kinds = open.map((session) =>
        needsAttention(session) ? "needs" : session.state === "IDLE" || session.state === "CREATED" ? "idle" : "running",
      );
      const order = { needs: 0, running: 1, idle: 2 };
      return {
        machine,
        control: machine === control,
        link: machine.status !== "ONLINE" ? "down" : isDelayed(machine) ? "late" : "live",
        sessions: kinds.sort((left, right) => order[left] - order[right]),
        needs: kinds.filter((kind) => kind === "needs").length,
      };
    })
    .sort((left, right) => Number(right.control) - Number(left.control) || left.machine.name.localeCompare(right.machine.name));
}

export interface Point {
  x: number;
  y: number;
}

export interface NetworkLayout {
  width: number;
  height: number;
  /** This browser. */
  you: Point;
  /** The control, then each linked Machine, in the order of the nodes. */
  nodes: Point[];
  /** Radius of the memory ring, and of the Sessions around it. */
  ring: number;
  orbit: number;
}

/** Desktop: you at the left, the control in the middle, the others fanned out around it. */
export function wideLayout(count: number): NetworkLayout {
  const linked = Math.max(0, count - 1);
  const width = 1200;
  const height = linked <= 1 ? 360 : linked <= 2 ? 480 : linked <= 5 ? 640 : 120 * linked;
  const middle = height / 2 - 24;
  const control = { x: linked === 0 ? 640 : 520, y: middle };
  const reach = middle - 110;
  // Few Machines fan out to the right; more spread above and below as well.
  const span = linked <= 1 ? 0 : Math.min(84, 40 + (linked - 2) * 12);
  const top = Math.sin((span * Math.PI) / 180) || 1;
  const others = Array.from({ length: linked }, (_, index) => {
    const part = linked === 1 ? 0 : (2 * index) / (linked - 1) - 1;
    const angle = (part * span * Math.PI) / 180;
    // Many Machines stand in two columns, by turns, so names never touch.
    if (linked > 5) return { x: control.x + (index % 2 === 0 ? 520 : 330), y: middle + part * reach };
    return { x: control.x + 520 * Math.max(0.35, Math.cos(angle)), y: middle + (Math.sin(angle) / top) * reach };
  });
  return { width, height, you: { x: 90, y: middle }, nodes: count === 0 ? [] : [control, ...others], ring: 42, orbit: 58 };
}

/** Phone: a tree read from the top. */
export function tallLayout(count: number): NetworkLayout {
  const first = 104;
  const step = 116;
  return {
    width: 342,
    height: Math.max(80, first + step * Math.max(0, count - 1) + 72),
    you: { x: 46, y: 12 },
    nodes: Array.from({ length: count }, (_, index) => ({ x: index === 0 ? 46 : 118, y: first + step * index })),
    ring: 30,
    orbit: 43,
  };
}

/** A straight run between two points, starting and stopping clear of what is drawn there. */
export function straight(from: Point, to: Point, fromGap: number, toGap: number): string {
  const length = Math.hypot(to.x - from.x, to.y - from.y);
  if (length <= fromGap + toGap) return "";
  const at = (distance: number) => {
    const part = distance / length;
    return `${(from.x + (to.x - from.x) * part).toFixed(1)} ${(from.y + (to.y - from.y) * part).toFixed(1)}`;
  };
  return `M${at(fromGap)}L${at(length - toGap)}`;
}

/** Down from the control, then across to a linked Machine; `gap` keeps clear of both. */
export function branch(from: Point, to: Point, gap: number): string {
  return `M${from.x} ${from.y + gap}V${to.y}H${to.x - gap}`;
}

/** Dots on a circle, clockwise from the top. */
export function onCircle(centre: Point, radius: number, index: number, total: number): Point {
  const angle = (index / total) * 2 * Math.PI - Math.PI / 2;
  return { x: centre.x + radius * Math.cos(angle), y: centre.y + radius * Math.sin(angle) };
}
