import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { dataAdapter } from "../../data";
import { config } from "../../data/config";
import { dotFor } from "./AuthMark";
import { AUTH_COPY, serverHost } from "./copy";
import { StartupPage, startupDestination } from "./StartupPage";

function renderStartup() {
  return render(
    <MemoryRouter initialEntries={["/"]}>
      <ThemeProvider>
        <AuthProvider>
          <Routes>
            <Route path="/" element={<StartupPage />} />
            <Route path="/login" element={<p>login screen</p>} />
            <Route path="/setup" element={<p>setup screen</p>} />
            <Route path="/app/overview" element={<p>overview screen</p>} />
          </Routes>
        </AuthProvider>
      </ThemeProvider>
    </MemoryRouter>,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("StartupPage", () => {
  it("runs the checks, then hands a signed-out browser to sign-in", async () => {
    vi.spyOn(dataAdapter.auth, "getState").mockResolvedValue({ status: "signedOut", attempts: 0, lockUntil: null });
    renderStartup();

    expect(screen.getByRole("list", { name: "Startup checks" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Connecting to Sentinal" })).toBeInTheDocument();
    expect(await screen.findByText("login screen", {}, { timeout: 2000 })).toBeInTheDocument();
  });

  it("shows the unreachable state and checks again on Try again", async () => {
    const getState = vi
      .spyOn(dataAdapter.auth, "getState")
      .mockRejectedValueOnce(new TypeError("Failed to fetch"))
      .mockResolvedValue({ status: "setup", attempts: 0, lockUntil: null });
    renderStartup();

    expect(await screen.findByRole("heading", { name: "No answer from the server" })).toBeInTheDocument();
    expect(screen.getByText("no answer")).toBeInTheDocument();
    expect(screen.getAllByText("not checked")).toHaveLength(2);
    expect(screen.getByText("sentinal status")).toBeInTheDocument();

    await userEvent.setup().click(screen.getByRole("button", { name: /try again/i }));
    expect(getState).toHaveBeenCalledTimes(2);
    expect(await screen.findByText("setup screen", {}, { timeout: 2000 })).toBeInTheDocument();
  });
});

describe("startupDestination", () => {
  it("sends each auth state to its screen", () => {
    expect(startupDestination("signedIn")).toBe("/app/overview");
    expect(startupDestination("setup")).toBe("/setup");
    expect(startupDestination("signedOut")).toBe("/login");
    expect(startupDestination("expired")).toBe("/login");
  });
});

describe("dotFor", () => {
  it("is red for a wrong password and a lock, grey without an answer, blue otherwise", () => {
    expect(dotFor("wrong")).toBe("var(--s-failed)");
    expect(dotFor("locked")).toBe("var(--s-failed)");
    expect(dotFor("unreachable")).toBe("var(--s-disconnected-fg)");
    for (const mode of ["login", "expired", "setup", "startup"] as const) expect(dotFor(mode)).toBe("var(--accent)");
  });
});

describe("serverHost", () => {
  it("uses the daemon host when the daemon lives elsewhere", () => {
    expect(serverHost("https://mini.tail.example:7781/api/v1", "app.local")).toBe("mini.tail.example:7781");
  });

  it("falls back to the page host for a relative daemon URL", () => {
    expect(serverHost("/api/v1", "localhost:5173")).toBe("localhost:5173");
  });
});

describe("sign-in copy", () => {
  it("names the server you are signing in to", () => {
    for (const mode of ["login", "wrong", "unreachable"] as const) {
      expect(AUTH_COPY[mode].body("mini.tail.example:7781")).toContain("mini.tail.example:7781");
    }
  });

  it("states the configured attempt limit", () => {
    expect(AUTH_COPY.locked.body("here")).toContain(`after ${config.loginMaxAttempts} wrong passwords`);
  });
});
