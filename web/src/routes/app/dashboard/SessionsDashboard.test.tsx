import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it } from "vitest";

import { LiveDataProvider } from "../../../data/LiveDataContext";
import { store } from "../../../data/mock/store";
import { resetSimulation } from "../../../data/mock/simulation";
import { SessionsDashboard } from "./SessionsDashboard";

function renderDashboard() {
  return render(
    <MemoryRouter initialEntries={["/app/overview"]}>
      <LiveDataProvider>
        <SessionsDashboard />
      </LiveDataProvider>
    </MemoryRouter>,
  );
}

describe("the Sessions page", () => {
  afterEach(() => resetSimulation());

  it("leads with how many need you, one of them open and the rest to choose from", async () => {
    renderDashboard();
    expect(await screen.findByRole("heading", { level: 1, name: /^\d+ needs? you \d+ are fine$/ })).toBeInTheDocument();
    const needs = within(screen.getByRole("region", { name: "Needs you" }));
    expect(needs.getAllByRole("article")).toHaveLength(1);
    const user = userEvent.setup();
    await user.click(needs.getByRole("button", { name: /^pytest/ }));
    expect(needs.getByRole("button", { name: /^pytest/ })).toHaveAttribute("aria-pressed", "true");
    const open = within(needs.getByRole("article", { name: "pytest" }));
    expect(open.getByRole("link", { name: "pytest" })).toHaveAttribute("href", "/app/sessions/pytest");
    expect(open.getByRole("link", { name: "Last passing run" })).toBeInTheDocument();
    await user.click(needs.getByRole("button", { name: /stalled/ }));
    expect(needs.getByRole("button", { name: "Kill…" })).toBeInTheDocument();
  });

  it("answers a waiting prompt inline and drops it", async () => {
    renderDashboard();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /^npm install/ }));
    await user.click(screen.getByRole("button", { name: "Answer y to npm install" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: /^npm install/ })).not.toBeInTheDocument(), { timeout: 3_000 });
  });

  it("keeps an unreachable Machine's last Sessions, marked, never as live (milestone 4.A)", async () => {
    const mini = store.machines.find((machine) => machine.id === "mini")!;
    Object.assign(mini, { status: "DISCONNECTED", lastSeen: "3m" });
    renderDashboard();
    const machines = await screen.findByRole("region", { name: "Machines" });
    expect(within(machines).getByText("Disconnected · last seen 3m ago")).toBeInTheDocument();
    const row = within(screen.getByRole("region", { name: "Running" })).getByRole("link", { name: /Compression/ });
    expect(row).toHaveTextContent("Mac Mini is disconnected");
    expect(row).toHaveTextContent("seen 3m ago");
  });

  it("draws progress as dots that say what they mean, and links to the Session", async () => {
    renderDashboard();
    const running = await screen.findByRole("region", { name: "Running" });
    const row = within(running).getByRole("link", { name: /Qwen Training/ });
    expect(within(row).getByRole("img", { name: "68 % done" })).toBeInTheDocument();
    expect(row).toHaveAttribute("href", "/app/sessions/qwen");
  });

  it("feeds notable Events and offline Machines, not process churn", async () => {
    renderDashboard();
    const feed = await screen.findByRole("region", { name: "While you were away" });
    expect(await within(feed).findByText("Checkpoint saved")).toBeInTheDocument();
    expect(within(feed).getByText("MacBook went offline")).toBeInTheDocument();
  });

  it("badges AI coding agents and filters to them (6.1)", async () => {
    const qwen = store.sessions.find((session) => session.name === "Qwen Training")!;
    const before = store.sessions.length;
    store.sessions.push({
      ...qwen,
      id: "rtx-agent",
      name: "refactor",
      state: "RUNNING",
      progress: undefined,
      codingAgent: { agent: "CLAUDE", working: true, toolUses: 12, tokens: 120_000, costUsd: 1.25 },
    });
    try {
      renderDashboard();
      const user = userEvent.setup();
      const lane = await screen.findByRole("region", { name: "Running" });
      const card = within(lane).getByRole("link", { name: /refactor/ });
      expect(within(card).getByText("Claude Code")).toBeInTheDocument();
      expect(within(card).getByLabelText("Claude Code is working")).toBeInTheDocument();

      const filter = screen.getByRole("button", { name: "AI agents only" });
      expect(filter).toHaveAttribute("aria-pressed", "false");
      await user.click(filter);
      expect(filter).toHaveAttribute("aria-pressed", "true");
      expect(within(lane).getByRole("link", { name: /refactor/ })).toBeInTheDocument();
      expect(within(lane).queryByRole("link", { name: /Qwen Training/ })).not.toBeInTheDocument();
    } finally {
      store.sessions.length = before;
    }
  });

  it("hides a failed Session from Needs you", async () => {
    renderDashboard();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /^pytest/ }));
    await user.click(screen.getByRole("button", { name: "Hide pytest" }));
    await waitFor(() => expect(within(screen.getByRole("region", { name: "Needs you" })).queryByRole("button", { name: /^pytest/ })).not.toBeInTheDocument());
  });
});
