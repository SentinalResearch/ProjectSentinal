import { describe, expect, it } from "vitest";

import type { MetricStat } from "../../protocol/MetricStat";
import { emptyText, formatValue, goodText, incidentText, lastedText, pathText, reading, verdict } from "./health-view";

const stat = (metric: MetricStat["metric"], p50: number): MetricStat => ({
  metric,
  stat: { count: 10, sum: p50 * 10, min: p50, p50, p95: p50, max: p50 },
  dropped: 0,
});

describe("health page words", () => {
  it("formats durations, sizes, and counts", () => {
    expect(formatValue("TYPING_ECHO_MS", 12.4)).toBe("12 ms");
    expect(formatValue("TERMINAL_OPEN_MS", 1_480)).toBe("1.5 s");
    expect(formatValue("DAEMON_RSS_BYTES", 19_922_944)).toBe("19 MB");
    expect(formatValue("LIVE_SESSIONS", 3)).toBe("3");
  });

  it("highlights a value past its threshold with the reason", () => {
    expect(reading([stat("TYPING_ECHO_MS", 13)], "TYPING_ECHO_MS")).toEqual({ value: "13 ms", level: "ok" });
    expect(reading([stat("TYPING_ECHO_MS", 140)], "TYPING_ECHO_MS")).toEqual({
      value: "140 ms",
      level: "bad",
      reason: "Typing feels late: 140 ms per key. Usually distance or a relayed Tailscale path.",
    });
    expect(reading([stat("LINK_RTT_MS", 80)], "LINK_RTT_MS")?.level).toBe("warn");
    expect(reading([], "LINK_RTT_MS")).toBeUndefined();
  });

  it("describes incidents and the current relay", () => {
    const at = new Date(2026, 9, 24, 9, 14).getTime();
    const offline = { machine_id: "rtx", kind: "OFFLINE" as const, started_at: at, ended_at: at + 120_000 };
    expect([incidentText(offline, "RTX-PC"), lastedText(offline, at)]).toEqual(["RTX-PC was not online.", "2 min"]);
    const relay = { machine_id: "rtx", kind: "RELAYED" as const, started_at: at, ended_at: null, detail: "fra" };
    expect(incidentText(relay, "RTX-PC")).toContain("through the relay fra");
    expect(lastedText(relay, at + 180_000)).toBe("3 min, still going on");
    expect(lastedText({ ...offline, kind: "RESTARTED" }, at)).toBe("—");
    expect(pathText([relay], "rtx")).toBe("Relayed · fra");
    expect(pathText([{ ...relay, ended_at: at + 1 }], "rtx")).toBeUndefined();
  });

  it("sums everything up in one sentence", () => {
    const machine = (stats: MetricStat[]) => ({ machine_id: "w", display_name: "RTX-PC", role: "WORKER" as const, daemon_version: null, reports_health: true, latest: [], stats, series: [] });
    const metrics: MetricStat["metric"][] = ["TYPING_ECHO_MS", "LINK_RTT_MS"];
    const good = machine([stat("TYPING_ECHO_MS", 13)]);
    expect(verdict([good], metrics, [])).toEqual({ headline: "Everything works.", reasons: [] });
    expect(verdict([machine([])], metrics, []).headline).toBe("Nothing measured yet.");
    expect(verdict([good], metrics, ["Mac"])).toEqual({ headline: "One Machine is not online.", reasons: ["Not online: Mac."] });
    const slow = verdict([machine([stat("TYPING_ECHO_MS", 126), stat("LINK_RTT_MS", 80)])], metrics, []);
    expect(slow.headline).toBe("2 things are slower than they should be.");
    expect(slow.reasons[0]).toMatch(/^RTX-PC: Typing feels late: 126 ms/);
    expect(goodText("TYPING_ECHO_MS")).toBe("under 50 ms");
  });

  it("explains an empty card", () => {
    const base = { machine_id: "w", display_name: "W", daemon_version: null, latest: [], stats: [], series: [] };
    expect(emptyText({ ...base, role: "WORKER", reports_health: false })).toMatch(/older Sentinal/);
    expect(emptyText({ ...base, role: "CONTROL", reports_health: false })).toMatch(/^No data yet/);
  });
});
