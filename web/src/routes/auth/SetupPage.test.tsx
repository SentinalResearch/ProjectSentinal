import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { dataAdapter } from "../../data";
import { SetupPage } from "./SetupPage";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("SetupPage", () => {
  it("asks for the token and one password twice, and shows a refusal from the server", async () => {
    vi.spyOn(dataAdapter.auth, "getState").mockResolvedValue({ status: "setup", attempts: 0, lockUntil: null });
    const setup = vi
      .spyOn(dataAdapter.auth, "setup")
      .mockResolvedValue({ status: "setup", attempts: 0, lockUntil: null, message: "That token is not right." });
    render(
      <MemoryRouter>
        <ThemeProvider>
          <AuthProvider>
            <SetupPage />
          </AuthProvider>
        </ThemeProvider>
      </MemoryRouter>,
    );
    const user = userEvent.setup();
    const create = screen.getByRole("button", { name: /create password/i });
    expect(screen.getByRole("heading", { name: "First run set a password" })).toBeInTheDocument();
    expect(create).toBeDisabled();

    await user.type(screen.getByLabelText("Machine token"), "token");
    await user.type(screen.getByLabelText("New password"), "long-enough-password");
    await user.type(screen.getByLabelText("The same password again"), "long-enough-passwore");
    // The rules say in words, not only by colour, which one is met.
    expect(screen.getByText(/at least 12 characters/i).closest("li")).toHaveTextContent("done");
    expect(screen.getByText(/both the same/i).closest("li")).toHaveTextContent("not yet");
    expect(create).toBeDisabled();

    await user.type(screen.getByLabelText("The same password again"), "{Backspace}d");
    expect(create).toBeEnabled();
    await user.click(create);
    expect(setup).toHaveBeenCalledWith("token", "long-enough-password");
    expect(await screen.findByRole("alert")).toHaveTextContent("That token is not right.");
  });
});
