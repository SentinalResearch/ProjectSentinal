import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { HealthChart, scaleTop } from "./HealthChart";

describe("HealthChart", () => {
  it("names the highest point and ends the scale at a round number", () => {
    render(
      <HealthChart
        metric="TYPING_ECHO_MS"
        title="Typing delay on mini"
        points={[
          { at: new Date(2026, 11, 26, 8, 0).getTime(), p50: 8, p95: 12, count: 9 },
          { at: new Date(2026, 11, 26, 9, 0).getTime(), p50: 9, p95: 31, count: 9 },
          { at: new Date(2026, 11, 26, 10, 0).getTime(), p50: 8, p95: 11, count: 9 },
        ]}
      />,
    );
    expect(screen.getByRole("img", { name: "Typing delay on mini: highest 31 ms at 09:00" })).toBeInTheDocument();
    expect(screen.getByText("50 ms")).toBeInTheDocument();
    expect(screen.getByText("Usual, now 8 ms")).toBeInTheDocument();
    expect([scaleTop(31), scaleTop(0.7), scaleTop(1_100), scaleTop(24 * 1024 ** 2, 1024 ** 2)]).toEqual([50, 1, 2_000, 50 * 1024 ** 2]);
  });

  it("draws a single sample as a level line across the plot, not a lone point", () => {
    render(<HealthChart metric="TYPING_ECHO_MS" title="Typing delay" points={[{ at: 1000, p50: 8, p95: 69, count: 1 }]} />);
    const lines = Array.from(screen.getByRole("img", { name: /^Typing delay/ }).querySelectorAll("polyline"));
    for (const line of lines) {
      const coords = line.getAttribute("points")!.split(" ");
      expect(coords).toHaveLength(2);
      expect(coords[0].startsWith("0,")).toBe(true);
      expect(coords[1].startsWith("640,")).toBe(true);
    }
  });

  it("says when there are no samples", () => {
    render(<HealthChart metric="LINK_RTT_MS" title="Link round trip on mini" points={[]} />);
    expect(screen.getByText("No samples in this range yet.")).toBeInTheDocument();
  });
});
