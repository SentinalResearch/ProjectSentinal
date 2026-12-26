import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { LiveDataProvider } from "../../../data/LiveDataContext";
import { resetLocalModels } from "../../../data/mock/localModel";
import { resetSimulation } from "../../../data/mock/simulation";
import { ModelTab } from "./ModelTab";
import { KNOWN_MODELS, mistakes } from "./modelFacts";

const real = dataAdapter.localModel;
const choice = { model: KNOWN_MODELS[0].id, engine: "SENTINAL" } as const;
const result = {
  at: 1_795_131_000_000, ...choice, release: "2.16.0", total: 120, right: 110, wrong_line: 3, made_up: 1, missed: 4, failed: 2,
  typical_ms: 100, slowest_ms: 1_600, load_ms: 640, memory_bytes: 1_480_000_000,
};
function show() {
  render(<MemoryRouter><LiveDataProvider><ModelTab /></LiveDataProvider></MemoryRouter>);
}
const rows = () => within(screen.getByRole("table", { name: "Full test results" })).getAllByRole("row").slice(1);

describe("FullTest", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetSimulation();
    resetLocalModels();
  });

  it("names every kind of mistake", () => {
    expect(mistakes(result)).toBe("3 wrong lines, 1 invented reason, 4 missed reasons, 2 without an answer");
    expect(mistakes({ ...result, wrong_line: 0, made_up: 0, missed: 0, failed: 0 })).toBe("None");
  });

  it("shows how far it is and then the numbers, which stay when the model is off", async () => {
    await real("rtx", { type: "SET_LOCAL_MODEL", choice });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Start full test" }, { timeout: 5000 }));
    expect(await screen.findByRole("progressbar", { name: "Full test" })).toBeInTheDocument();
    const row = await screen.findByRole("row", { name: /fast file, Sentinal engine/ }, { timeout: 5000 });
    expect(row).toHaveTextContent(/just now.*114 of 120.*3 wrong lines, 3 invented reasons.*0\.10 s.*1\.60 s.*0\.64 s.*1\.5 GB/);

    await user.click(screen.getByRole("switch", { name: "Local model" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Start full test" })).not.toBeInTheDocument());
    expect(rows()).toHaveLength(1);
  });

  it("stops when asked", async () => {
    await real("rtx", { type: "SET_LOCAL_MODEL", choice });
    const ask = vi.spyOn(dataAdapter, "localModel");
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Start full test" }, { timeout: 5000 }));
    await user.click(await screen.findByRole("button", { name: "Stop" }));
    expect(ask).toHaveBeenCalledWith("rtx", { type: "TEST_LOCAL_MODEL", run: false });
    expect(await screen.findByRole("button", { name: "Start full test" })).toBeInTheDocument();
    expect(screen.getByText(/No results on RTX-PC yet/)).toBeInTheDocument();
  });

  it("shows the latest of each, older ones on demand, and other Machines", async () => {
    const now = await real("rtx");
    const older = { ...result, at: result.at - 86_400_000, right: 100 };
    vi.spyOn(dataAdapter, "localModel").mockImplementation(async (id) => {
      if (id === "rtx") return { ...now, on: true, ...choice, results: [older, { ...result, engine: "LLAMA_SERVER" }, result] };
      if (id === "mini") return { ...now, results: [{ ...result, right: 90 }] };
      throw new Error("older");
    });
    const user = userEvent.setup();
    show();
    await screen.findByRole("table", { name: "Full test results" }, { timeout: 5000 });
    expect(rows()).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: "Older results (1)" }));
    expect(rows()).toHaveLength(3);
    expect(rows()[2]).toHaveTextContent("100 of 120");
    await user.click(screen.getByRole("button", { name: "Compare other Machines" }));
    await waitFor(() => expect(rows().length).toBeGreaterThan(3));
    expect(screen.queryByRole("button", { name: "Compare other Machines" })).not.toBeInTheDocument();
    expect(rows().some((row) => /90 of 120/.test(row.textContent ?? ""))).toBe(true);
  });
});
