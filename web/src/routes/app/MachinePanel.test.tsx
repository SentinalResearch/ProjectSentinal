import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { dataAdapter } from "../../data";
import { resetSimulation } from "../../data/mock/simulation";
import { PageShell } from "../../test-shell";
import { OverviewPage } from "./OverviewPage";

function renderMachine(id: string) {
  return render(
    <MemoryRouter initialEntries={[`/app/overview?machine=${id}`]}>
      <ThemeProvider>
        <AuthProvider>
          <Routes>
            <Route path="/app" element={<PageShell />}>
              <Route path="overview" element={<OverviewPage />} />
            </Route>
          </Routes>
        </AuthProvider>
      </ThemeProvider>
    </MemoryRouter>,
  );
}

describe("Machine view", () => {
  beforeAll(() => {
    Object.defineProperty(window, "innerWidth", { writable: true, configurable: true, value: 1440 });
  });
  beforeEach(() => resetSimulation());
  afterEach(() => vi.restoreAllMocks());

  it("starts a bare terminal on this Machine", async () => {
    const create = vi.spyOn(dataAdapter, "createSession");
    renderMachine("rtx");
    const button = await screen.findByRole("button", { name: /New terminal on/ }, { timeout: 5000 });
    await userEvent.click(button);
    await waitFor(() => expect(create).toHaveBeenCalledWith({ machineId: "rtx" }));
  });

  it("shows system info, daemon status, and the link", async () => {
    renderMachine("rtx");
    const system = await screen.findByRole("region", { name: "System" }, { timeout: 5000 });
    expect(await within(system).findByText("Ubuntu 24.04 LTS", {}, { timeout: 5000 })).toBeInTheDocument();
    expect(within(system).getByText("6.8.0-45-generic")).toBeInTheDocument();
    const daemon = screen.getByRole("region", { name: "Sentinal daemon" });
    expect(within(daemon).getByText("0.1.9")).toBeInTheDocument();
    expect(within(daemon).getByText("100.64.0.10:7420")).toBeInTheDocument();
    expect(within(daemon).getByText(/ACTIVE/)).toBeInTheDocument();
  });

  it("lists each capture source on this Machine only, with its capture level", async () => {
    renderMachine("rtx");
    const sources = await screen.findByRole("region", { name: "Capture sources" }, { timeout: 5000 });
    expect(within(sources).getByText("Existing training run")).toBeInTheDocument();
    expect(within(sources).getAllByText("Adopted process").length).toBeGreaterThan(0);
    expect(within(sources).getByText("PROCESS_LOG")).toBeInTheDocument();
    // zsh (hooked) belongs to the Mac Mini, not RTX-PC.
    expect(within(sources).queryByText("zsh (hooked)")).not.toBeInTheDocument();
  });

  it("shows the busiest processes of each running Session", async () => {
    renderMachine("rtx");
    const processes = await screen.findByRole("region", { name: "Processes" }, { timeout: 5000 });
    expect(await within(processes).findByText("Qwen Training", {}, { timeout: 5000 })).toBeInTheDocument();
    expect(within(processes).getAllByText("worker").length).toBeGreaterThan(0);
  });

  it("shows who holds the GPU memory, and what it cannot explain", async () => {
    renderMachine("rtx");
    const gpu = await screen.findByRole("region", { name: "GPU memory" }, { timeout: 5000 });
    expect(within(gpu).getByText(/14\.5 GB of 16\.0 GB in use/)).toBeInTheDocument();
    expect(within(gpu).getByText(/Qwen Training/)).toBeInTheDocument();
    expect(within(gpu).getByText(/Not in a Sentinal Session/)).toBeInTheDocument();
    expect(within(gpu).getByText(/something Sentinal cannot see/)).toBeInTheDocument();
  });

  it("says whether each GPU Command can be paused, and offers no control", async () => {
    renderMachine("rtx");
    const pause = await screen.findByRole("region", { name: "Can it be paused safely?" }, { timeout: 5000 });
    expect(within(pause).getByText(/runs\/checkpoint-500 was saved 12m ago/)).toBeInTheDocument();
    expect(within(pause).queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows neither GPU card on a Machine without a GPU", async () => {
    renderMachine("mini");
    await screen.findByRole("region", { name: "Processes" }, { timeout: 5000 });
    await waitFor(() => expect(screen.getAllByText("macOS 26.6.2").length).toBeGreaterThan(0), { timeout: 5000 });
    expect(screen.queryByRole("region", { name: "GPU memory" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Can it be paused safely?" })).not.toBeInTheDocument();
  });

  it("charts Machine history and switches range on request", async () => {
    const metrics = vi.spyOn(dataAdapter.machineInsights, "metrics");
    renderMachine("rtx");
    const user = userEvent.setup();

    expect(await screen.findByRole("img", { name: /CPU, RAM, GPU, VRAM over the last hour/ }, { timeout: 5000 })).toBeInTheDocument();
    expect(metrics).toHaveBeenLastCalledWith("rtx", "HOUR");

    await user.click(screen.getByRole("button", { name: "24h" }));
    await waitFor(() => expect(metrics).toHaveBeenLastCalledWith("rtx", "DAY"));
    expect(await screen.findByRole("img", { name: /over the last 24 hours/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "24h" })).toHaveAttribute("aria-pressed", "true");
  });

  it("is not shown on the all-Machines Overview", async () => {
    render(
      <MemoryRouter initialEntries={["/app/overview"]}>
        <ThemeProvider>
          <AuthProvider>
            <Routes>
              <Route path="/app" element={<PageShell />}>
                <Route path="overview" element={<OverviewPage />} />
              </Route>
            </Routes>
          </AuthProvider>
        </ThemeProvider>
      </MemoryRouter>,
    );
    expect(await screen.findByRole("heading", { name: "Overview" }, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "System" })).not.toBeInTheDocument();
  });
});
