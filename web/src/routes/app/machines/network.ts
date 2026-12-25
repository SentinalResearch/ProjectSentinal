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

/** Room for two lines of a name, the Sessions and the load, when one of those wraps too. */
const WORDS_HEIGHT = 112;
/** From the middle of the control down to the words below it. */
export const WORDS_BELOW = 78;

const between = (low: number, value: number, high: number) => Math.min(high, Math.max(low, value));

/**
 * Desktop, in real pixels for a map this wide: you at the left, then the
 * control with its words below, then one row for each linked Machine with its
 * words beside it. The words do not shrink with the map, so each has its room.
 */
export function wideLayout(count: number, width: number): NetworkLayout & { controlWords: number; linkedWords: number } {
  const linked = Math.max(0, count - 1);
  const ring = 42;
  const orbit = 58;
  const row = 2 * orbit + 24;
  const linkedWords = between(170, width * 0.25, 320);
  const column = width - linkedWords - orbit - 14;
  const you = between(52, width * 0.08, 90);
  const control = linked === 0 ? width / 2 : you + (column - you) * 0.44;
  const middle = Math.max(orbit + 14, (row * linked) / 2);
  const height = Math.max(row * linked, middle + WORDS_BELOW + WORDS_HEIGHT);
  const others = Array.from({ length: linked }, (_, index) => ({ x: column, y: middle + row * (index - (linked - 1) / 2) }));
  return {
    width,
    height,
    you: { x: you, y: middle },
    nodes: count === 0 ? [] : [{ x: control, y: middle }, ...others],
    ring,
    orbit,
    controlWords: 2 * between(92, (column - you) * 0.2, 125),
    linkedWords,
  };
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

/** Space between two dots of a link (`stroke-dasharray` in NetworkMap.module.css). */
const DOT_STEP = 14;

/**
 * The level run all links share, from the control until past its words, which
 * end `words` from its middle. A whole number of dots, so each link carries on
 * from it in step.
 */
export function trunk(from: Point, gap: number, words: number): { d: string; end: Point } {
  const end = { x: from.x + gap + DOT_STEP * Math.max(0, Math.ceil((words - gap) / DOT_STEP)), y: from.y };
  return { d: end.x > from.x + gap ? `M${(from.x + gap).toFixed(1)} ${from.y}H${end.x.toFixed(1)}` : "", end };
}

/** From the end of that run to a linked Machine. Past the control's words, so it never runs through any. */
export function bend(from: Point, to: Point, gap: number): string {
  const end = to.x - gap;
  const half = ((from.x + end) / 2).toFixed(1);
  return `M${from.x.toFixed(1)} ${from.y}C${half} ${from.y} ${half} ${to.y} ${end.toFixed(1)} ${to.y}`;
}

/** Phone: the run all links share, down from the control to the last linked Machine. */
export function stem(from: Point, last: Point, gap: number): string {
  return `M${from.x} ${from.y + gap}V${last.y}`;
}

/** Phone: across from that run to one linked Machine. */
export function branch(from: Point, to: Point, gap: number): string {
  return `M${from.x} ${to.y}H${to.x - gap}`;
}

/** Dots on a circle, clockwise from the top. */
export function onCircle(centre: Point, radius: number, index: number, total: number): Point {
  const angle = (index / total) * 2 * Math.PI - Math.PI / 2;
  return { x: centre.x + radius * Math.cos(angle), y: centre.y + radius * Math.sin(angle) };
}
