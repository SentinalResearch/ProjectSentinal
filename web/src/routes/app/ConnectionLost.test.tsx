import { act, render, screen } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { dataAdapter } from "../../data";
import type { LiveEvent } from "../../data/adapter";
import { CONNECTION_GRACE_MS } from "../../data/LiveDataContext";
import { resetViewport, setViewport } from "../../test-viewport";
import { AppShell } from "./AppShell";
import { SessionsDashboard } from "./dashboard/SessionsDashboard";

/** Loses and restores the live connection as the adapter reports it. */
async function renderAt(width: number) {
  setViewport(width);
  const subscribe = dataAdapter.subscribe.bind(dataAdapter);
  const listeners = new Set<(event: LiveEvent) => void>();
  vi.spyOn(dataAdapter, "subscribe").mockImplementation((listener) => {
    listeners.add(listener);
    return subscribe(listener);
  });
  render(
    <MemoryRouter initialEntries={["/app/overview"]}>
      <ThemeProvider>
        <AuthProvider>
          <Routes>
            <Route path="/app" element={<AppShell />}>
              <Route path="overview" element={<SessionsDashboard phone={width < 768} />} />
            </Route>
          </Routes>
        </AuthProvider>
      </ThemeProvider>
    </MemoryRouter>,
  );
  await screen.findByRole("heading", { level: 1, name: /are fine$/ });
  const heardAt = new Date(2026, 11, 26, 14, 58).getTime();
  return (live: boolean) => act(() => listeners.forEach((listener) => listener({ type: "CONNECTION", live, heardAt })));
}

describe("a lost connection", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    resetViewport();
  });

  it.each([1440, 390])("never looks live at %i px: the page says since when, and nothing is called fine", async (width) => {
    const connection = await renderAt(width);
    vi.useFakeTimers();
    connection(false);
    act(() => void vi.advanceTimersByTime(CONNECTION_GRACE_MS));
    expect(screen.getByRole("status", { name: "Connection" })).toHaveTextContent("Connection lost. This is what was known at 14:58. Trying again.");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(/Connection lost.*as of 14:58/);
    expect(screen.queryByText(/are fine/)).not.toBeInTheDocument();
    // An answer given now would go nowhere.
    expect(screen.getByRole("region", { name: "Needs you" }).closest("[inert]")).not.toBeNull();

    connection(true);
    expect(screen.queryByRole("status", { name: "Connection" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: /are fine$/ })).toBeInTheDocument();
  });

  it("stays calm through a quick restart", async () => {
    const connection = await renderAt(1440);
    vi.useFakeTimers();
    connection(false);
    act(() => void vi.advanceTimersByTime(CONNECTION_GRACE_MS - 500));
    connection(true);
    act(() => void vi.advanceTimersByTime(CONNECTION_GRACE_MS * 2));
    expect(screen.queryByRole("status", { name: "Connection" })).not.toBeInTheDocument();
  });
});
