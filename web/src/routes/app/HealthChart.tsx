import type { HealthMetric } from "../../protocol/HealthMetric";
import type { SeriesPoint } from "../../protocol/SeriesPoint";
import { formatValue } from "./health-view";
import styles from "./HealthChart.module.css";
import page from "./page/Page.module.css";

const WIDTH = 640;
const HEIGHT = 180;
const DAY = 86_400_000;
const MB = 1024 * 1024;

/** The next round number to end the scale at: 1, 2 or 5 times a power of ten. */
export function scaleTop(highest: number, unit = 1): number {
  const value = highest / unit;
  if (!(value > 0)) return unit;
  const power = 10 ** Math.floor(Math.log10(value));
  return unit * power * ([1, 2, 5, 10].find((step) => value <= step * power) ?? 10);
}

function timeText(at: number, span: number): string {
  return span > 2 * DAY
    ? new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "short" })
    : new Date(at).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hour12: false });
}

/** Median and 95th percentile of one health metric over time, scaled to the data. */
export function HealthChart({ title, metric, points }: { title: string; metric: HealthMetric; points: SeriesPoint[] }) {
  if (points.length === 0) return <p className={page.empty}>No samples in this range yet.</p>;
  const first = points[0].at;
  const last = points[points.length - 1].at;
  const span = last - first;
  const peak = points.reduce((most, point) => (point.p95 > most.p95 ? point : most));
  const top = scaleTop(peak.p95, metric === "DAEMON_RSS_BYTES" ? MB : 1);
  const across = (at: number) => (span === 0 ? 0.5 : (at - first) / span);
  const down = (value: number) => 1 - Math.max(0, value) / top;
  // One sample has no time span: draw it as a level line across the plot instead of a single, invisible point.
  const line = (key: "p50" | "p95") =>
    (span === 0 ? [[0, points[0]] as const, [1, points[0]] as const] : points.map((point) => [across(point.at), point] as const))
      .map(([x, point]) => `${(x * WIDTH).toFixed(x === 0 || x === 1 ? 0 : 1)},${(down(point[key]) * HEIGHT).toFixed(1)}`)
      .join(" ");
  const times = span === 0 ? [first] : [0, 0.25, 0.5, 0.75, 1].map((share) => first + share * span);
  const latest = points[points.length - 1];
  const words = `${formatValue(metric, peak.p95)} at ${timeText(peak.at, span)}`;
  return (
    <figure className={styles.chart}>
      <div className={styles.plot}>
        <svg role="img" aria-label={`${title}: highest ${words}`} viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none">
          {[0, 0.5, 1].map((share) => (
            <line key={share} x1="0" x2={WIDTH} y1={share * HEIGHT} y2={share * HEIGHT} className={styles.grid} vectorEffect="non-scaling-stroke" />
          ))}
          <polyline points={line("p95")} fill="none" stroke="var(--text-3)" strokeWidth="1.5" strokeDasharray="5 4" vectorEffect="non-scaling-stroke" />
          <polyline points={line("p50")} fill="none" stroke="var(--accent-fg)" strokeWidth="2.5" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
        </svg>
        {[0, 0.5, 1].map((share) => (
          <span key={share} className={styles.y} aria-hidden="true" style={{ top: `${share * 100}%` }}>{formatValue(metric, top * (1 - share))}</span>
        ))}
        {times.map((at) => (
          <span key={at} className={styles.x} aria-hidden="true" data-edge={at === first && span > 0 ? "first" : at === last && span > 0 ? "last" : undefined} style={{ left: `${across(at) * 100}%` }}>
            {timeText(at, span)}
          </span>
        ))}
        <i className={styles.peakDot} style={{ left: `${across(peak.at) * 100}%`, top: `${down(peak.p95) * 100}%` }} />
        <span className={styles.peak} aria-hidden="true" data-left={across(peak.at) > 0.6 || undefined} style={{ left: `${across(peak.at) * 100}%`, top: `${down(peak.p95) * 100}%` }}>{words}</span>
      </div>
      <figcaption className={styles.legend}>
        <span><i className={styles.swatch} style={{ background: "var(--accent-fg)" }} />Usual, now {formatValue(metric, latest.p50)}</span>
        <span><i className={styles.swatch} style={{ background: "repeating-linear-gradient(90deg, var(--text-3) 0 5px, transparent 5px 9px)" }} />Slowest 5 %, now {formatValue(metric, latest.p95)}</span>
      </figcaption>
    </figure>
  );
}
