import { render, screen } from "@testing-library/react";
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
