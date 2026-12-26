import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { dataAdapter } from "../../data";
import { resetSimulation } from "../../data/mock/simulation";
import { AppShell } from "./AppShell";
import { browserName } from "./NotificationDevices";
import { SettingsPage } from "./SettingsPage";

function renderNotifications() {
  return render(
    <MemoryRouter initialEntries={["/app/settings/notifications"]}>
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

const kind = (name: string) => screen.findByRole("switch", { name }, { timeout: 5000 });

describe("NotificationsTab", () => {
  beforeAll(() => {
    Object.defineProperty(window, "innerWidth", { writable: true, configurable: true, value: 1440 });
  });
  beforeEach(() => resetSimulation());
  afterEach(() => vi.restoreAllMocks());

  it("shows the daemon defaults: checkpoint and progress off", async () => {
    renderNotifications();
    expect(await kind("Finished")).toBeChecked();
    expect(await kind("Checkpoint saved")).not.toBeChecked();
    expect(await kind("Progress")).not.toBeChecked();
  });

  it("offers to turn this device on", async () => {
    renderNotifications();
    expect(await screen.findByRole("button", { name: "Turn on here" })).toBeEnabled();
  });

  it("changes every Machine at once, or one of them", async () => {
    renderNotifications();
    const user = userEvent.setup();
    const setRule = vi.spyOn(dataAdapter.notifications, "setRule");
    await user.click(await kind("Progress"));
    expect(new Set(setRule.mock.calls.map(([id]) => id))).toEqual(new Set(["rtx:default", "mini:default", "mbp:default"]));
    setRule.mockClear();

    await user.click(within(screen.getByRole("group", { name: "Machine" })).getByRole("button", { name: "RTX-PC" }));
    await user.click(await kind("Finished"));
    expect(setRule.mock.calls).toEqual([["rtx:default", expect.objectContaining({ finished: false, progress: true })]]);
    await user.click(screen.getByRole("button", { name: "All Machines" }));
    expect(await kind("Finished")).not.toBeChecked();
    expect(screen.getByText(/On for some Machines only/)).toBeInTheDocument();
  });

  it("lists only Sessions that differ, and lets one be like the rest again", async () => {
    renderNotifications();
    const user = userEvent.setup();
    const own = within(await screen.findByRole("region", { name: "Own choices" }, { timeout: 5000 }));
    expect(own.queryByRole("group")).not.toBeInTheDocument();
    await user.selectOptions(own.getByLabelText("Another Session"), "qwen");
    const qwen = within(own.getByRole("group", { name: "Qwen Training on RTX-PC" }));
    await user.click(qwen.getByRole("button", { name: "Checkpoint saved" }));
    await user.click(qwen.getByRole("button", { name: "Stalled" }));
    expect(qwen.getByText("RTX-PC. Also: checkpoint saved. Not: stalled")).toBeInTheDocument();
    await user.click(qwen.getByRole("button", { name: "Same as the rest" }));
    expect(qwen.getByText("RTX-PC. The same as the rest.")).toBeInTheDocument();
  });

  it("rolls a switch back and says so when the Machine refuses the rule", async () => {
    renderNotifications();
    const user = userEvent.setup();
    vi.spyOn(dataAdapter.notifications, "setRule").mockRejectedValue(new Error("Machine offline"));
    const stalled = await kind("Stalled");
    await user.click(stalled);
    expect(await screen.findByRole("alert")).toHaveTextContent("Machine offline");
    await waitFor(() => expect(stalled).toBeChecked());
  });
});

it("names a browser the way its owner does", () => {
  expect(browserName("Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 Version/19.0 Mobile Safari/604.1")).toBe("Safari on iPhone");
  expect(browserName("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/140.0 Safari/537.36")).toBe("Chrome on Mac");
});
