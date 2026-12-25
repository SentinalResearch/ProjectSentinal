import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { resetSimulation } from "../../../data/mock/simulation";
import { store } from "../../../data/mock/store";
import { resetViewport, setViewport } from "../../../test-viewport";
import { OverviewPage } from "../OverviewPage";
import { renderAt } from "./harness";

const routes = [{ path: "overview", element: <OverviewPage /> }];

describe("the Sessions page on a phone", () => {
  beforeEach(() => {
    resetSimulation();
    setViewport(390);
  });
  afterEach(() => {
    resetViewport();
    vi.restoreAllMocks();
  });

  it("leads with how many need you, one open, then what runs and the Machines", async () => {
    renderAt("/app/overview", routes);
    expect(await screen.findByRole("heading", { level: 1, name: /^\d+ needs? you \d+ are fine$/ }, { timeout: 5000 })).toBeInTheDocument();
    const needs = within(screen.getByRole("region", { name: "Needs you" }));
    await userEvent.setup().click(needs.getByRole("button", { name: /^npm install/ }));
    expect(needs.getByRole("button", { name: "Answer y to npm install" })).toBeInTheDocument();
    const running = within(screen.getByRole("region", { name: "Running" }));
    expect(within(running.getByRole("link", { name: /Qwen Training/ })).getByRole("img", { name: "68 % done" })).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "Machines" })).getByRole("link", { name: /MacBook/ })).toHaveTextContent(/Offline · last seen/);
  });

  it("shows a delayed Machine as online with its last update", async () => {
    const mini = store.machines.find((machine) => machine.id === "mini")!;
    Object.assign(mini, { freshness: "STALE", syncedAt: Date.now() - 14_400 });
    renderAt("/app/overview", routes);
    const machines = await screen.findByRole("region", { name: "Machines" }, { timeout: 5000 });
    expect(within(machines).getByText(/^Online · updated 1\d s ago$/)).toBeInTheDocument();
  });

  it("answers a waiting prompt with the key and Enter", async () => {
    const send = vi.spyOn(dataAdapter, "sendInput").mockResolvedValue();
    renderAt("/app/overview", routes);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /^npm install/ }, { timeout: 5000 }));
    await user.click(screen.getByRole("button", { name: "Answer y to npm install" }));
    expect(send).toHaveBeenCalledWith("npm", "y\r");
  });

  it("offers no y/n on a waiting Session whose capture cannot send input", async () => {
    renderAt("/app/overview", routes);
    await userEvent.setup().click(await screen.findByRole("button", { name: /^Tailed fine-tune/ }, { timeout: 5000 }));
    expect(screen.getByRole("article", { name: "Tailed fine-tune" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Answer/ })).not.toBeInTheDocument();
  });

  it("filters to what needs you with ?needs=1, with a way back to all", async () => {
    renderAt("/app/overview?needs=1", routes);
    expect(await screen.findByRole("region", { name: "Needs you" }, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Running" })).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("link", { name: "Show all →" }));
    expect(await screen.findByRole("region", { name: "Running" })).toBeInTheDocument();
  });

  it("narrows to one Machine for `go <machine>`, with a way back to all", async () => {
    renderAt("/app/overview?machine=mini", routes);
    expect(await screen.findByRole("heading", { level: 1, name: /^Mac Mini/ }, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.queryByText("Qwen Training")).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("link", { name: "All Machines →" }));
    expect((await screen.findAllByText("Qwen Training")).length).toBeGreaterThan(0);
  });

  it("hides a failed Session from Needs you on the phone too", async () => {
    renderAt("/app/overview", routes);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /^pytest/ }, { timeout: 5000 }));
    await user.click(screen.getByRole("button", { name: "Hide pytest" }));
    await vi.waitFor(() => expect(within(screen.getByRole("region", { name: "Needs you" })).queryByRole("button", { name: /^pytest/ })).toBeNull(), { timeout: 3000 });
  });

  it("lists finished terminals under Done with Hide and a Delete that asks first", async () => {
    renderAt("/app/overview", routes);
    const done = await screen.findByRole("region", { name: "Done" }, { timeout: 5000 });
    const name = within(done).getAllByRole("link")[0].textContent ?? "";
    expect(within(done).getAllByRole("button", { name: /^Hide / }).length).toBeGreaterThan(0);
    await userEvent.setup().click(within(done).getAllByRole("button", { name: /^Delete / })[0]);
    expect(await screen.findByText(/^Permanently delete/)).toBeInTheDocument();
    expect(name.length).toBeGreaterThan(0);
  });
});
