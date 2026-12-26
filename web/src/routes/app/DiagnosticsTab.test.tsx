import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { dataAdapter } from "../../data";
import { RegistryError } from "../../data/adapter";
import { markLoad, resetLoadTiming } from "../../data/load-timing";
import { resetSimulation } from "../../data/mock/simulation";
import { store } from "../../data/mock/store";
import { AppShell } from "./AppShell";
import { SettingsPage } from "./SettingsPage";
import { settingsTabs } from "./settings-tabs";

function renderDiagnostics() {
  return render(
    <MemoryRouter initialEntries={["/app/settings/diagnostics"]}>
      <ThemeProvider>
        <AuthProvider>
          <Routes>
            <Route path="/app" element={<AppShell />}>
              <Route path="settings/:tab" element={<SettingsPage />} />
            </Route>
          </Routes>
        </AuthProvider>
      </ThemeProvider>
    </MemoryRouter>,
  );
}

describe("Diagnostics", () => {
  beforeAll(() => {
    Object.defineProperty(window, "innerWidth", { writable: true, configurable: true, value: 1440 });
  });
  beforeEach(() => resetSimulation());

  it("is a Settings tab in both data modes", () => {
    expect(settingsTabs(false).map((tab) => tab.key)).toContain("diagnostics");
    expect(settingsTabs(true).map((tab) => tab.key)).toContain("diagnostics");
  });

  it("says first how it is, then every check beside what is good", async () => {
    renderDiagnostics();
    expect(await screen.findByText("2 things are slower than they should be.", {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getByText(/^RTX-PC: Typing feels late: 126 ms per key/)).toBeInTheDocument();
    expect(screen.getByText("Not online: MacBook.")).toBeInTheDocument();

    const health = within(screen.getByRole("table", { name: "Health" }));
    expect(health.getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual(["Check", "Mac Mini", "RTX-PC", "MacBook", "Good is"]);
    const typing = within(health.getByRole("row", { name: /^Typing delay/ }));
    expect(typing.getAllByRole("cell").map((cell) => cell.textContent)).toEqual(["13 ms", "126 ms", "—", "under 50 ms"]);
    expect(screen.getByText(/^MacBook: No data yet/)).toBeInTheDocument();

    const incidents = within(screen.getByRole("table", { name: "Incidents" }));
    expect(incidents.getByRole("row", { name: /MacBook was not online\. 14 min, still going on/ })).toBeInTheDocument();
    expect(incidents.getByRole("row", { name: /RTX-PC was reached through the relay fra/ })).toBeInTheDocument();
    expect(screen.getByRole("img", { name: /^Typing delay on Mac Mini: highest/ })).toBeInTheDocument();

    const user = userEvent.setup();
    await user.click(within(screen.getByRole("region", { name: "Over time" })).getByRole("button", { name: "RTX-PC" }));
    expect(screen.getByRole("img", { name: /^Typing delay on RTX-PC/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "7 d" }));
    expect(screen.getByRole("button", { name: "7 d" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText(/Reports download from a real control/)).toBeInTheDocument();
  });

  it("says where to look on a Machine that is not the control", async () => {
    const failure = "this daemon is not a control Machine";
    const list = vi.spyOn(dataAdapter.registry, "list").mockRejectedValue(new RegistryError("NOT_CONTROL", failure));
    const summary = vi.spyOn(dataAdapter.health, "summary").mockRejectedValue(new Error(`daemon request failed: ${failure}`));
    renderDiagnostics();
    expect(await screen.findByText(/^The control measures every Machine/, {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Range" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Reports download/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Run network test" })).toBeEnabled();
    list.mockRestore();
    summary.mockRestore();
  });

  it("shows when each step of the last page load happened", async () => {
    resetLoadTiming();
    const now = vi.spyOn(performance, "now");
    now.mockReturnValue(120);
    markLoad("snapshot");
    now.mockReturnValue(340);
    markLoad("live");
    now.mockRestore();
    renderDiagnostics();
    expect(await screen.findByText(/^Last page load:/, {}, { timeout: 5000 })).toHaveTextContent(
      /snapshot 120 ms · live updates 340 ms/,
    );
  });

  it("shows a delayed Machine as online with its last update", async () => {
    Object.assign(store.machines.find((machine) => machine.id === "mini")!, {
      freshness: "STALE",
      syncedAt: Date.now() - 14_400,
    });
    renderDiagnostics();
    const row = await screen.findByRole("row", { name: /^Connection/ }, { timeout: 5000 });
    expect(within(row).getByText("Online · updated 14 s ago")).toBeInTheDocument();
  });

  it("measures each Machine from this browser and from the control, with the Tailscale path", async () => {
    renderDiagnostics();
    expect(await screen.findByRole("heading", { name: "Diagnostics" }, { timeout: 5000 })).toBeInTheDocument();

    await userEvent.setup().click(screen.getByRole("button", { name: "Run network test" }));

    const test = within(await screen.findByRole("table", { name: "Network test" }));
    await screen.findByText(/^Measured /, {}, { timeout: 5000 });
    const relayed = test.getByRole("row", { name: /^RTX-PC/ });
    expect(within(relayed).getByText("Relayed · fra")).toBeInTheDocument();
    expect(within(relayed).getByText("30.1 ms")).toBeInTheDocument();
    expect(within(relayed).getByText(/relay adds delay/i)).toBeInTheDocument();

    const control = test.getByRole("row", { name: /^Mac Mini/ });
    expect(within(control).getByText("It is the control")).toBeInTheDocument();
    expect(within(control).getByText("12.0 ms")).toBeInTheDocument();

    const offline = test.getByRole("row", { name: /^MacBook/ });
    expect(within(offline).getAllByText("Unreachable").length).toBeGreaterThan(0);
  });
});
