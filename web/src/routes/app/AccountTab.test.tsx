import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { dataAdapter } from "../../data";
import { AccountTab } from "./AccountTab";

function renderAccount() {
  return render(
    <MemoryRouter>
      <AuthProvider>
        <AccountTab />
      </AuthProvider>
    </MemoryRouter>,
  );
}

describe("Account: sign out everywhere (X22)", () => {
  afterEach(() => vi.restoreAllMocks());

  it("asks first, starts on Cancel, and cancelling signs nobody out", async () => {
    const everywhere = vi.spyOn(dataAdapter.auth, "logoutEverywhere");
    renderAccount();
    await userEvent.click(screen.getByRole("button", { name: "Sign out everywhere" }));

    expect(screen.getByText("Sign out every browser and terminal?")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByText("Sign out every browser and terminal?")).not.toBeInTheDocument();
    expect(everywhere).not.toHaveBeenCalled();
  });

  it("signs out everywhere once confirmed", async () => {
    const everywhere = vi.spyOn(dataAdapter.auth, "logoutEverywhere").mockResolvedValue();
    renderAccount();
    await userEvent.click(screen.getByRole("button", { name: "Sign out everywhere" }));
    const buttons = screen.getAllByRole("button", { name: "Sign out everywhere" });
    await userEvent.click(buttons[buttons.length - 1]);
    expect(everywhere).toHaveBeenCalledTimes(1);
  });

  it("says so when the control could not sign everyone out", async () => {
    vi.spyOn(dataAdapter.auth, "logoutEverywhere").mockRejectedValue(new Error("authentication could not be completed"));
    renderAccount();
    await userEvent.click(screen.getByRole("button", { name: "Sign out everywhere" }));
    const buttons = screen.getAllByRole("button", { name: "Sign out everywhere" });
    await userEvent.click(buttons[buttons.length - 1]);
    expect(await screen.findByRole("alert")).toHaveTextContent("authentication could not be completed");
  });
});

describe("Account: signed-in apps", () => {
  afterEach(() => vi.restoreAllMocks());

  const iphone = {
    id: "3f9a1c2b7d4e5f60",
    name: "Sohith's iPhone",
    created_at: Date.parse("2026-11-01T10:00:00Z"),
    last_active_at: Date.parse("2026-12-10T10:00:00Z"),
    expires_at: Date.parse("2027-01-09T10:00:00Z"),
  };

  it("lists each app by name and signs one out", async () => {
    vi.spyOn(dataAdapter.auth, "devices").mockResolvedValueOnce([iphone]).mockResolvedValueOnce([]);
    const revoke = vi.spyOn(dataAdapter.auth, "revokeDevice").mockResolvedValue();
    renderAccount();

    const apps = await screen.findByRole("region", { name: "Signed-in apps" });
    expect(await within(apps).findByText("Sohith's iPhone")).toBeInTheDocument();
    expect(within(apps).getByText(/Signed in 1 Nov 2026/)).toBeInTheDocument();

    await userEvent.click(within(apps).getByRole("button", { name: "Sign out Sohith's iPhone" }));
    expect(revoke).toHaveBeenCalledWith("3f9a1c2b7d4e5f60");
    expect(await within(apps).findByText(/No apps are signed in/)).toBeInTheDocument();
  });

  it("says so when the list cannot be loaded", async () => {
    vi.spyOn(dataAdapter.auth, "devices").mockRejectedValue(new Error("the control is not answering"));
    renderAccount();
    const apps = await screen.findByRole("region", { name: "Signed-in apps" });
    expect(await within(apps).findByRole("alert")).toHaveTextContent("the control is not answering");
  });
});
