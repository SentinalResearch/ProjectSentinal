/**
 * 4.I acceptance: `/`, `y`, `↵` answers a waiting Session from every real
 * page, not a stand-in, and every page under /app is reachable from the
 * prompt. A new page in APP_PAGES fails here until it gets both.
 */
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AuthProvider } from "../../../context/AuthContext";
import { ThemeProvider } from "../../../context/ThemeContext";
import { dataAdapter } from "../../../data";
import { resetLifecycle } from "../../../data/lifecycle";
import { resetViewport, setViewport } from "../../../test-viewport";
import { AppShell } from "../AppShell";
import { APP_PAGES } from "../pages";

/** One real page for each route under /app, and how the prompt gets there. */
const PAGES: Record<string, { url: string; prompt: string; to: RegExp }> = {
  overview: { url: "/app/overview", prompt: "go dashboard", to: /^\/app\/overview$/ },
  "sessions/hidden": { url: "/app/sessions/hidden", prompt: "go hidden", to: /^\/app\/sessions\/hidden$/ },
  "sessions/:id": { url: "/app/sessions/qwen", prompt: "go qwen", to: /^\/app\/sessions\/[^/]+$/ },
  // Desktop shows the terminal on the Session page; a phone opens it from there.
  "sessions/:id/terminal": { url: "/app/sessions/qwen/terminal", prompt: "go qwen", to: /^\/app\/sessions\/[^/]+$/ },
  split: { url: "/app/split", prompt: "go split", to: /^\/app\/split$/ },
  "projects/:id": { url: "/app/projects/tim", prompt: "go #tim", to: /^\/app\/projects\/[^/]+$/ },
  agents: { url: "/app/agents", prompt: "go agents", to: /^\/app\/agents$/ },
  jobs: { url: "/app/jobs", prompt: "go jobs", to: /^\/app\/jobs$/ },
  machines: { url: "/app/machines", prompt: "go machines", to: /^\/app\/machines$/ },
  history: { url: "/app/history", prompt: "go history", to: /^\/app\/history$/ },
  recipes: { url: "/app/recipes", prompt: "go recipes", to: /^\/app\/recipes$/ },
  "recipes/:id": { url: "/app/recipes/qwen-vllm", prompt: "run qwen", to: /^\/app\/recipes\/[^/?]+/ },
  // The phone's old More tab: it only redirects to Settings.
  more: { url: "/app/more", prompt: "go settings", to: /^\/app\/settings$/ },
  settings: { url: "/app/settings", prompt: "go settings", to: /^\/app\/settings$/ },
  "settings/:tab": { url: "/app/settings/account", prompt: "go settings account", to: /^\/app\/settings\/account$/ },
};

function Where() {
  const location = useLocation();
  return <div data-testid="where">{`${location.pathname}${location.search}`}</div>;
}

function renderApp(url: string) {
  setViewport(1440);
  return render(
    <MemoryRouter initialEntries={[url]}>
      <ThemeProvider>
        <AuthProvider>
          <Routes>
            <Route path="/app/*" element={<AppShell />}>
              {APP_PAGES.filter((page) => page.path !== "*").map((page) => (
                <Route key={page.path} path={page.path} element={page.element} />
              ))}
            </Route>
          </Routes>
          <Where />
        </AuthProvider>
      </ThemeProvider>
    </MemoryRouter>,
  );
}

async function islandReady() {
  const island = screen.getByRole("navigation", { name: "Sentinal" });
  await within(island).findByRole("link", { name: /^Sessions, \d+ needs? you$/ }, { timeout: 5000 });
}

describe("every page (4.I)", () => {
  afterEach(() => {
    resetViewport();
    resetLifecycle();
    vi.restoreAllMocks();
  });

  it("has a row here for every route under /app", () => {
    const routes = APP_PAGES.map((page) => page.path).filter((path) => path && path !== "*");
    expect(routes.sort()).toEqual(Object.keys(PAGES).sort());
  });

  for (const [route, page] of Object.entries(PAGES)) {
    it(`/ y ↵ answers a waiting Session from ${route}`, async () => {
      const send = vi.spyOn(dataAdapter, "sendInput").mockResolvedValue();
      renderApp(page.url);
      await islandReady();
      const user = userEvent.setup();
      await user.keyboard("/");
      expect(screen.getByRole("combobox", { name: "Command" })).toHaveFocus();
      await user.keyboard("y{Enter}");
      expect(send).toHaveBeenCalledTimes(1);
      expect(send.mock.calls[0][1]).toBe("y\r");
    });
  }

  for (const [route, page] of Object.entries(PAGES)) {
    it(`the prompt reaches ${route} with "${page.prompt}"`, async () => {
      renderApp(route === "overview" ? "/app/history" : "/app/overview");
      await islandReady();
      const user = userEvent.setup();
      await user.keyboard("/");
      await user.keyboard(page.prompt);
      await user.keyboard("{Enter}");
      expect(screen.getByTestId("where").textContent).toMatch(page.to);
    });
  }
});
