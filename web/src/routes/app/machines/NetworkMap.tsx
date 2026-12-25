import { useLayoutEffect, useRef, useState, type CSSProperties } from "react";

import type { MachineMetricSample } from "../../../data/types";
import { cells, machineFact } from "../dashboard/overview";
import { bend, branch, onCircle, stem, straight, tallLayout, trunk, wideLayout, type LinkState, type NetworkNode, type Point } from "./network";
import styles from "./NetworkMap.module.css";

const DOTS = 28;
/** Places for Sessions around a Machine; the words below it always give the full count. */
const PLACES = 22;
const LINK_WORD: Record<LinkState, string> = { live: "linked", late: "linked, updates are late", down: "not reachable" };

function plural(count: number, word: string): string {
  return `${count} ${word}${count === 1 ? "" : "s"}`;
}

/**
 * Your Machines as they are linked. Around each one, a ring of dots shows how
 * full its memory is, and outside it one dot per open Session: blue needs
 * you. Links with moving dots are live. Choosing a Machine opens it below.
 */
export function NetworkMap({
  nodes,
  load,
  now,
  phone,
  selected,
  onSelect,
}: {
  nodes: NetworkNode[];
  load: Record<string, MachineMetricSample | undefined>;
  now: number;
  phone: boolean;
  selected?: string;
  onSelect: (machineId: string) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(1000);
  useLayoutEffect(() => {
    const map = box.current;
    if (!map) return;
    const measure = () => {
      if (map.clientWidth > 0) setWidth(map.clientWidth);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(map);
    return () => observer.disconnect();
  }, []);

  const wide = phone ? null : wideLayout(nodes.length, width);
  const layout = wide ?? tallLayout(nodes.length);
  const place = (point: Point) => ({ left: `${(point.x / layout.width) * 100}%`, top: `${(point.y / layout.height) * 100}%` });
  const control = layout.nodes[0];
  const gap = layout.orbit + 12;
  const shared = wide && nodes.length > 1 ? trunk(control, gap, wide.controlWords / 2 + 4) : null;
  const run = shared?.d ?? (nodes.length > 1 ? stem(control, layout.nodes[nodes.length - 1], gap) : "");
  // The run the links share is as alive as the best of them.
  const best = (["live", "late", "down"] as const).find((link) => nodes.slice(1).some((node) => node.link === link));

  return (
    <>
    <div
      ref={box}
      className={styles.map}
      data-phone={phone || undefined}
      data-narrow={(wide && wide.linkedWords < 230) || undefined}
      style={
        wide
          ? ({ height: wide.height, "--control-words": `${wide.controlWords}px`, "--linked-words": `${wide.linkedWords}px` } as CSSProperties)
          : { aspectRatio: `${layout.width} / ${layout.height}` }
      }
    >
      <svg className={styles.drawing} viewBox={`0 0 ${layout.width} ${layout.height}`} aria-hidden="true">
        {control && (
          // Drawn towards the control, so live dots travel to it.
          <path className={styles.link} data-link="live" d={straight(layout.you, control, 16, gap)} />
        )}
        {nodes.slice(1).map((node, index) => {
          const point = layout.nodes[index + 1];
          const d = shared ? bend(shared.end, point, gap) : branch(control, point, gap);
          return <path key={node.machine.id} className={styles.link} data-link={node.link} data-reverse d={d} />;
        })}
        {run && <path className={styles.link} data-link={best} data-reverse d={run} />}
        <circle className={styles.you} cx={layout.you.x} cy={layout.you.y} r={phone ? 6 : 8} />
        {nodes.map((node, index) => (
          <Glyph key={node.machine.id} node={node} at={layout.nodes[index]} ring={layout.ring} orbit={layout.orbit} percent={machineFact(node.machine, load[node.machine.id], now).percent} selected={node.machine.id === selected} />
        ))}
      </svg>
      <span className={styles.youLabel} style={place(layout.you)}>
        This browser
      </span>
      <ul className={styles.nodes} aria-label="Machines">
        {nodes.map((node, index) => {
          const fact = machineFact(node.machine, load[node.machine.id], now);
          const count = node.sessions.length;
          return (
            <li key={node.machine.id}>
              <button
                type="button"
                className={styles.node}
                style={place(layout.nodes[index])}
                aria-pressed={node.machine.id === selected}
                data-place={index === 0 ? "control" : "linked"}
                data-down={node.link === "down" || undefined}
                onClick={() => onSelect(node.machine.id)}
              >
                <span className={styles.name} title={node.machine.name}>{node.machine.name}</span>{" "}
                <span className={styles.line}>
                  {node.control ? "Control, " : ""}
                  {plural(count, "session")}
                  {node.needs > 0 && <span className={styles.needs}>, {node.needs} need{node.needs === 1 ? "s" : ""} you</span>}
                </span>{" "}
                <span className={styles.fact}>{fact.text}</span>
                {!node.control && <span className={styles.spoken}>, {LINK_WORD[node.link]}</span>}
              </button>
            </li>
          );
        })}
      </ul>
    </div>
    <p className={styles.key}>Ring: memory in use. Outer dots: open sessions, blue ones need you. Moving links are live.</p>
    </>
  );
}

function Glyph({ node, at, ring, orbit, percent, selected }: { node: NetworkNode; at: Point; ring: number; orbit: number; percent: number | null; selected: boolean }) {
  const used = percent === null ? 0 : cells(percent, DOTS);
  const dots = (from: number, to: number) => {
    let d = "";
    for (let index = from; index < to; index += 1) {
      const point = onCircle(at, ring, index, DOTS);
      d += `M${point.x.toFixed(1)} ${point.y.toFixed(1)}h0`;
    }
    return d;
  };
  return (
    <g data-down={node.link === "down" || undefined}>
      <path className={styles.free} d={dots(used, DOTS)} />
      <path className={styles.used} d={dots(0, used)} />
      <circle className={styles.core} data-selected={selected || undefined} cx={at.x} cy={at.y} r={ring * 0.31} />
      {node.sessions.slice(0, PLACES).map((kind, index) => {
        const point = onCircle(at, orbit, index, PLACES);
        return <circle key={index} className={styles.session} data-kind={kind} cx={point.x} cy={point.y} r={kind === "needs" ? 5 : 3.8} />;
      })}
    </g>
  );
}
