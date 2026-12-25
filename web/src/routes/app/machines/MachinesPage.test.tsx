import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { LiveDataProvider } from "../../../data/LiveDataContext";
import { resetSimulation } from "../../../data/mock/simulation";
import { MachinesPage } from "./MachinesPage";

function renderPage(path = "/app/machines") {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <LiveDataProvider>
        <MachinesPage />
      </LiveDataProvider>
    </MemoryRouter>,
  );
}

describe("the Machines page", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    resetSimulation();
  });

  it("says how many Machines answer and puts each one on the map in words too", async () => {
    renderPage();
    expect(await screen.findByRole("heading", { level: 1, name: "3 Machines 2 online" })).toBeInTheDocument();
    const map = within(screen.getByRole("list", { name: "Machines" }));
    expect(map.getAllByRole("button")).toHaveLength(3);
    expect(await map.findByRole("button", { name: /^Mac Mini Control, \d+ sessions, \d+ needs? you/ })).toBeInTheDocument();
    expect(map.getByRole("button", { name: /^MacBook .*not reachable$/ })).toBeInTheDocument();
    expect(map.getByRole("button", { name: /^RTX-PC .*linked$/ })).toBeInTheDocument();
  });

  it("opens the Machine you choose below the map, with its Sessions", async () => {
    renderPage();
    const pc = await screen.findByRole("button", { name: /^RTX-PC/ });
    await userEvent.setup().click(pc);
    expect(pc).toHaveAttribute("aria-pressed", "true");
    const open = within(screen.getByRole("region", { name: "RTX-PC" }));
    expect(open.getByRole("link", { name: /^Qwen Training/ })).toHaveAttribute("href", "/app/sessions/qwen");
    expect(open.queryByRole("link", { name: /Compression/ })).not.toBeInTheDocument();
  });

  it("opens the Machine named in the address", async () => {
    renderPage("/app/machines?machine=mbp");
    const book = within(await screen.findByRole("region", { name: "MacBook" }));
    expect(book.getByText("Nothing is open here.")).toBeInTheDocument();
  });

  it("offers to add a Machine only when this daemon is a control", async () => {
    vi.spyOn(dataAdapter.registry, "list").mockRejectedValue(new Error("not a control"));
    renderPage();
    await screen.findByRole("list", { name: "Machines" });
    expect(screen.queryByRole("button", { name: "Add a Machine →" })).not.toBeInTheDocument();
  });
});
