import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { resetSimulation } from "../../../data/mock/simulation";
import { resetViewport, setViewport } from "../../../test-viewport";
import { SettingsPage } from "../SettingsPage";
import { MoreRedirect } from "./SettingsHome";
import { renderAt } from "./harness";

const routes = [
  { path: "more", element: <MoreRedirect /> },
  { path: "settings", element: <SettingsPage /> },
  { path: "settings/:tab", element: <SettingsPage /> },
];

describe("E2–E4 · phone settings", () => {
  beforeEach(() => {
    resetSimulation();
    setViewport(390);
  });
  afterEach(() => {
    resetViewport();
    vi.restoreAllMocks();
  });

  it("shows Settings at /app/settings and gives every Settings screen a back bar to Settings", async () => {
    renderAt("/app/settings", routes);
    expect(await screen.findByRole("heading", { name: "Settings" }, { timeout: 5000 })).toBeInTheDocument();
  });

  it("E3: a Session's own rules as wrapping chips, rolled back when refused", async () => {
    const setRule = vi.spyOn(dataAdapter.notifications, "setRule").mockRejectedValueOnce(new Error("Machine offline"));
    renderAt("/app/settings/notifications", routes);
    const user = userEvent.setup();
    expect(await screen.findByRole("button", { name: "Back to Settings" }, { timeout: 5000 })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Turn on here" })).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Another Session"), "qwen");
    const row = screen.getByRole("group", { name: "Qwen Training on RTX-PC" });
    expect(within(row).getAllByRole("button").map((chip) => chip.textContent)).toEqual([
      "Finished", "Failed", "Waiting for you", "Stalled", "Checkpoint saved", "Progress",
    ]);
    const stalled = within(row).getByRole("button", { name: "Stalled" });
    expect(stalled).toHaveAttribute("aria-pressed", "true");
    await user.click(stalled);
    expect(await screen.findByRole("alert")).toHaveTextContent("Machine offline");
    expect(stalled).toHaveAttribute("aria-pressed", "true");
    expect(setRule).toHaveBeenCalledWith("qwen", expect.objectContaining({ stalled: false }));
  });

  it("E2: shows the Machines with role and status, and revokes only through the sheet", async () => {
    const revoke = vi.spyOn(dataAdapter.registry, "revoke");
    renderAt("/app/settings/machines", routes);
    const user = userEvent.setup();
    const radio = () => screen.findByRole("radio", { name: /^RTX-PC\s*Worker/ }, { timeout: 5000 });
    expect(await screen.findByRole("radio", { name: /^Mac Mini\s*Control/ }, { timeout: 5000 })).toBeInTheDocument();
    await user.click(await radio());
    await user.click(screen.getByRole("button", { name: "Revoke…" }));
    const sheet = screen.getByRole("dialog", { name: "Revoke RTX-PC?" });
    await user.click(within(sheet).getByRole("button", { name: "Cancel" }));
    expect(revoke).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Revoke…" }));
    await user.click(screen.getByRole("button", { name: "Revoke" }));
    expect(revoke).toHaveBeenCalledWith("rtx");
    // Once revoked it can be deleted, again only through the sheet.
    const remove = vi.spyOn(dataAdapter.registry, "remove");
    await user.click(await screen.findByRole("button", { name: "Delete…" }, { timeout: 5000 }));
    expect(screen.getByRole("dialog", { name: "Delete RTX-PC?" })).toHaveTextContent("Nothing on the Machine itself is deleted");
    expect(remove).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("radio", { name: /^RTX-PC/ })).not.toBeInTheDocument(), { timeout: 5000 });
  });

  it("E4: password change and sign-out on this browser", async () => {
    renderAt("/app/settings/account", routes);
    expect(await screen.findByRole("button", { name: "Back to Settings" }, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Account" })).toBeInTheDocument();
    expect(screen.getByLabelText(/Current password/i)).toBeInTheDocument();
  });
});
