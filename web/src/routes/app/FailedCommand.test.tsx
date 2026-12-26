import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { AuthProvider } from "../../context/AuthContext";
import { ThemeProvider } from "../../context/ThemeContext";
import { interruptTarget } from "../../data/format";
import { lifecycle, resetLifecycle } from "../../data/lifecycle";
import { store } from "../../data/mock/store";
import { resetSimulation } from "../../data/mock/simulation";
import type { Session } from "../../data/types";
import { resetViewport, setViewport } from "../../test-viewport";
import { AppShell } from "./AppShell";
import { SessionsDashboard } from "./dashboard/SessionsDashboard";

const broken: Session = {
  id: "oom", machine: "mini", name: "python3 oom.py", state: "IDLE", updatedAt: 5_000,
  failedCommand: { exitCode: 1, reason: "OUT_OF_GPU_MEMORY" },
};

describe("a failed Command in a terminal that is still open", () => {
  beforeEach(() => {
    setViewport(1440);
    resetLifecycle();
    store.sessions.push(structuredClone(broken));
  });
  afterEach(() => {
    resetSimulation();
    resetLifecycle();
    resetViewport();
  });

  it("needs you, with the reason, in the overview and the inbox, until you have opened it", async () => {
    render(
      <MemoryRouter initialEntries={["/app/overview"]}>
        <ThemeProvider>
          <AuthProvider>
            <Routes>
              <Route path="/app" element={<AppShell />}>
                <Route path="overview" element={<SessionsDashboard />} />
              </Route>
            </Routes>
          </AuthProvider>
        </ThemeProvider>
      </MemoryRouter>,
    );
    const needs = await screen.findByRole("region", { name: "Needs you" });
    expect(within(needs).getByRole("button", { name: /python3 oom\.py/ })).toHaveTextContent("failed · exit 1 · out of GPU memory");
    expect(screen.queryByRole("region", { name: "Idle" })?.textContent ?? "").not.toContain("oom.py");

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: /unread notification/ }));
    const inbox = within(await screen.findByRole("dialog", { name: "Notifications" }));
    expect(inbox.getByRole("button", { name: /python3 oom\.py failed/ })).toHaveTextContent("exit 1 · out of GPU memory");

    act(() => lifecycle.markSeen(broken));
    await waitFor(() => expect(within(needs).queryByRole("button", { name: /oom\.py/ })).not.toBeInTheDocument());
    expect(screen.getByRole("region", { name: "Idle" })).toHaveTextContent("python3 oom.py");
  });
});

describe("what Ctrl-C would stop", () => {
  const running: Session = { id: "1", machine: "mini", name: "python3 oom.py --batch-size 32", state: "RUNNING" };
  it("is the Command running now, not what the terminal is called", () => {
    expect(interruptTarget({ ...running, commandLabel: "sleep" })).toBe("sleep");
    // Its name says the same and more.
    expect(interruptTarget({ ...running, commandLabel: "python3 oom.py" })).toBe(running.name);
    // Unknown: claim no name for it.
    expect(interruptTarget({ ...running, commandLabel: null })).toBe(`the Command in ${running.name}`);
    expect(interruptTarget(running)).toBe(running.name);
  });
});
