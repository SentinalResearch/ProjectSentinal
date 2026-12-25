import { resetLifecycle } from "../../../data/lifecycle";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../../context/AuthContext";
import { ThemeProvider } from "../../../context/ThemeContext";
import { dataAdapter } from "../../../data";
import { resetViewport, setViewport } from "../../../test-viewport";
import { AppShell } from "../AppShell";
import { PageTitle } from "./PageTitle";

function Where() {
  const location = useLocation();
  return <div data-testid="where">{`${location.pathname}${location.search}`}</div>;
}

function TopLevel({ title }: { title: string }) {
  return (
    <>
      <PageTitle>{title}</PageTitle>
      <Where />
    </>
  );
}

function renderShell(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <ThemeProvider>
        <AuthProvider>
          <Routes>
            <Route path="/app" element={<AppShell />}>
              <Route path="overview" element={<TopLevel title="Sessions" />} />
              <Route path="split" element={<TopLevel title="Terminals" />} />
              <Route path="history" element={<TopLevel title="History" />} />
              <Route path="*" element={<Where />} />
            </Route>
          </Routes>
        </AuthProvider>
      </ThemeProvider>
    </MemoryRouter>,
  );
}

describe("phone shell (MOBILE_GLASS_SPEC.md §1)", () => {
  afterEach(() => {
    resetLifecycle();
    resetViewport();
    vi.restoreAllMocks();
  });

  it("over the terminal the top row docks to the edge and the bottom bar steps aside", () => {
    setViewport(390);
    renderShell("/app/sessions/qwen/terminal");
    expect(screen.getByRole("navigation", { name: "Sentinal" })).toHaveAttribute("data-docked", "true");
    expect(screen.queryByRole("button", { name: /^Search or type a command/ })).not.toBeInTheDocument();
  });

  it("elsewhere the top row is not docked", () => {
    setViewport(390);
    renderShell("/app/overview");
    expect(screen.getByRole("navigation", { name: "Sentinal" })).not.toHaveAttribute("data-docked");
  });

  it("has the mark and unread count on top, and Menu, search and New at the bottom", async () => {
    setViewport(390);
    renderShell("/app/overview");
    const top = screen.getByRole("navigation", { name: "Sentinal" });
    expect(within(top).getByRole("link", { name: "Sentinal, home" })).toBeInTheDocument();
    expect(await within(top).findByRole("button", { name: /^\d+ unread notifications?$/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Menu" })).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByRole("button", { name: "Search or type a command" })).toHaveTextContent("Search");
    expect(screen.getByRole("button", { name: "New session" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Tabs" })).not.toBeInTheDocument();
  });

  it("Menu shows every place as a full page; choosing one goes there and closes it", async () => {
    setViewport(390);
    renderShell("/app/overview");
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Menu" }));
    const menu = within(screen.getByRole("dialog", { name: "Menu" }));
    expect(menu.getAllByRole("link").map((link) => link.textContent)).toEqual(["Sessions", "Agents", "Jobs", "Machines", "History", "Recipes", "Settings"]);
    expect(menu.getByRole("link", { name: "Sessions" })).toHaveAttribute("aria-current", "page");
    expect(menu.getByRole("radio", { name: "Light" })).toBeInTheDocument();
    // The page under it cannot be reached meanwhile.
    expect(document.querySelector("main")).toHaveAttribute("inert");
    await user.click(menu.getByRole("link", { name: "History" }));
    expect(screen.getByTestId("where")).toHaveTextContent("/app/history");
    expect(screen.queryByRole("dialog", { name: "Menu" })).not.toBeInTheDocument();
    expect(document.querySelector("main")).not.toHaveAttribute("inert");
  });

  it("the menu closes on Escape, on Close, and on the page you are already on", async () => {
    setViewport(390);
    renderShell("/app/overview");
    const user = userEvent.setup();
    const closed = () => expect(screen.queryByRole("dialog", { name: "Menu" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Menu" }));
    await user.keyboard("{Escape}");
    closed();
    expect(screen.getByRole("button", { name: "Menu" })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Menu" }));
    await user.click(screen.getByRole("button", { name: "Close" }));
    closed();
    await user.click(screen.getByRole("button", { name: "Menu" }));
    await user.click(screen.getByRole("link", { name: "Sessions" }));
    closed();
  });

  it("uses the desktop glass shell from 768 px (START_HERE.md)", () => {
    setViewport(900);
    renderShell("/app/overview");
    expect(screen.getByRole("navigation", { name: "Sentinal" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Menu" })).not.toBeInTheDocument();
  });

  it("has the glass island and prompt at 1440 px (GLASS_SPEC.md)", () => {
    setViewport(1440);
    renderShell("/app/overview");
    expect(screen.getByRole("navigation", { name: "Sentinal" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Menu" })).not.toBeInTheDocument();
  });

  it("keeps the phone layout when a phone turns to landscape, but not for a short desktop window", () => {
    setViewport(844, { height: 390, coarse: true });
    const { unmount } = renderShell("/app/overview");
    expect(screen.getByRole("button", { name: "Menu" })).toBeInTheDocument();
    unmount();
    setViewport(844, { height: 390, coarse: false });
    renderShell("/app/overview");
    expect(screen.queryByRole("button", { name: "Menu" })).not.toBeInTheDocument();
  });

  it("the prompt pill opens the prompt; go navigates and the menu's job is done by the prompt", async () => {
    setViewport(390);
    renderShell("/app/overview");
    const user = userEvent.setup();
    const pill = screen.getByRole("button", { name: /^Search or type a command/ });
    await user.click(pill);
    await user.keyboard("go history");
    await user.keyboard("{Enter}");
    expect(screen.getByTestId("where")).toHaveTextContent("/app/history");
    await user.click(pill);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Prompt" })).not.toBeInTheDocument();
    expect(pill).toHaveFocus();
  });

  it("the prompt sheet is typed on the built-in keyboard: y, ⏎ answers the waiting prompt (M2)", async () => {
    setViewport(390);
    const send = vi.spyOn(dataAdapter, "sendInput").mockResolvedValue();
    renderShell("/app/history");
    const user = userEvent.setup();
    await screen.findByRole("button", { name: /^\d+ unread notifications?$/ });
    await user.click(screen.getByRole("button", { name: /^Search or type a command/ }));
    const command = screen.getByRole("combobox", { name: "Command" });
    expect(command).toHaveAttribute("inputmode", "none");
    const keys = screen.getByRole("group", { name: "Terminal keyboard" });
    expect(within(keys).queryByRole("button", { name: "Ctrl" })).not.toBeInTheDocument();
    await user.click(within(keys).getByRole("button", { name: "y" }));
    expect(command).toHaveValue("y");
    await user.click(within(keys).getByRole("button", { name: "Enter" }));
    expect(send).toHaveBeenCalledWith(expect.any(String), "y\r");
    expect(screen.queryByRole("dialog", { name: "Prompt" })).not.toBeInTheDocument();
  });

  it("the unread count opens the inbox under the top row; Open goes to that Session", async () => {
    setViewport(390);
    renderShell("/app/history");
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /^\d+ unread notifications?$/ }));
    const inbox = screen.getByRole("dialog", { name: "Notifications" });
    expect(within(inbox).getByRole("region", { name: "Needs you" })).toBeInTheDocument();
    await user.click(within(inbox).getAllByRole("button", { name: "Open" })[0]);
    expect(screen.getByTestId("where")).toHaveTextContent(/^\/app\/sessions\//);
    expect(screen.queryByRole("dialog", { name: "Notifications" })).not.toBeInTheDocument();
  });

  it("detail screens put ‹ back in the island", () => {
    setViewport(390);
    renderShell("/app/sessions/rtx:1");
    expect(screen.queryByRole("banner")).not.toBeInTheDocument();
  });
});
