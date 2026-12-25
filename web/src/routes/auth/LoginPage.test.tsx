import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { dataAdapter } from "../../data";
import type { AuthState } from "../../data/types";
import { LoginPage } from "./LoginPage";

function renderLogin() {
  return render(
    <MemoryRouter>
      <ThemeProvider>
        <AuthProvider>
          <LoginPage />
        </AuthProvider>
      </ThemeProvider>
    </MemoryRouter>,
  );
}

const SIGNED_OUT: AuthState = { status: "signedOut", attempts: 0, lockUntil: null };

/** Render signed out, submit a password, and answer it with `reply`. */
async function submitAndGet(reply: AuthState) {
  vi.spyOn(dataAdapter.auth, "getState").mockResolvedValue(SIGNED_OUT);
  const login = vi.spyOn(dataAdapter.auth, "login").mockResolvedValue(reply);
  renderLogin();
  const user = userEvent.setup();
  await user.type(await screen.findByLabelText("Password"), "nope");
  await user.click(screen.getByRole("button", { name: "Sign in" }));
  await waitFor(() => expect(login).toHaveBeenCalledWith("nope"));
  return user;
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("LoginPage", () => {
  beforeAll(async () => {
    // First-run: give the mock store a real password so login() has something to check against.
    await dataAdapter.auth.setup("mock-bootstrap", "a-very-long-admin-password");
    await dataAdapter.auth.logout();
  });

  it("shows the wrong-password error and remaining tries after an incorrect submit", async () => {
    renderLogin();
    const user = userEvent.setup();

    const input = await screen.findByLabelText("Password");
    await user.type(input, "nope");
    await user.click(screen.getByRole("button", { name: /sign in/i }));

    const alert = await screen.findByRole("alert", {}, { timeout: 3000 });
    expect(alert).toHaveTextContent("Wrong password. 4 tries left.");
    // Ready for the next try: empty, still focused, and marked invalid.
    expect(input).toHaveValue("");
    expect(input).toHaveAttribute("aria-invalid", "true");
    await user.type(input, "again");
    expect(input).toHaveValue("again");
  });

  it("warns about the lock on the last try", async () => {
    await submitAndGet({ status: "wrong", attempts: 4, lockUntil: null });
    expect(await screen.findByRole("alert")).toHaveTextContent("Wrong password. 1 try left before a 5-minute lock.");
  });

  it("does not call it a wrong password when the server could not be reached", async () => {
    await submitAndGet({ status: "wrong", attempts: 0, lockUntil: null, message: "Could not reach the daemon." });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Could not reach the daemon.");
    expect(alert).not.toHaveTextContent(/wrong password|tries left/i);
  });

  it("replaces the form with the time left while locked, then lets you try again", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      await submitAndGet({ status: "locked", attempts: 5, lockUntil: Date.now() + 272_000 });
      expect(await screen.findByRole("heading", { name: "Locked for now" })).toBeInTheDocument();
      expect(screen.getByRole("timer")).toHaveTextContent(/^4:3[12]$/);
      expect(screen.queryByLabelText("Password")).not.toBeInTheDocument();
      act(() => void vi.advanceTimersByTime(273_000));
      expect(await screen.findByLabelText("Password")).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows and hides the password", async () => {
    vi.spyOn(dataAdapter.auth, "getState").mockResolvedValue(SIGNED_OUT);
    renderLogin();
    const input = await screen.findByLabelText("Password");
    expect(input).toHaveAttribute("type", "password");
    await userEvent.click(screen.getByRole("button", { name: "Show password" }));
    expect(input).toHaveAttribute("type", "text");
    await userEvent.click(screen.getByRole("button", { name: "Hide password" }));
    expect(input).toHaveAttribute("type", "password");
  });

  it("does not submit an empty password", async () => {
    vi.spyOn(dataAdapter.auth, "getState").mockResolvedValue(SIGNED_OUT);
    const login = vi.spyOn(dataAdapter.auth, "login");
    renderLogin();
    const input = await screen.findByLabelText("Password");
    await userEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(login).not.toHaveBeenCalled();
    expect(input).toHaveFocus();
  });

  it("says so when an earlier sign-in ran out", async () => {
    vi.spyOn(dataAdapter.auth, "getState").mockResolvedValue({ status: "expired", attempts: 0, lockUntil: null });
    renderLogin();
    expect(await screen.findByRole("heading", { name: "Sign in again" })).toBeInTheDocument();
    expect(screen.getByLabelText("Password")).toBeInTheDocument();
  });

  it("shows the no-answer page instead of the form when the server is down", async () => {
    vi.spyOn(dataAdapter.auth, "getState")
      .mockRejectedValueOnce(new TypeError("Failed to fetch"))
      .mockResolvedValue(SIGNED_OUT);
    renderLogin();
    expect(await screen.findByRole("heading", { name: "No answer from the server" })).toBeInTheDocument();
    expect(screen.queryByLabelText("Password")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /try again/i }));
    expect(await screen.findByLabelText("Password")).toBeInTheDocument();
  });
});
