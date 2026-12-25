import { expect, test, type Page } from "@playwright/test";
import { daemonRequest, e2eEnv as env } from "./support/adopt.mjs";
import { currentPage, expectSignedIn, switchTheme } from "./support/shell";

// Desktop Session page: the terminal is the left half, full height, sticky;
// the details scroll on the right. Measured on the production build.

async function signIn(page: Page) {
  await page.goto("/login");
  await page.getByLabel("Password", { exact: true }).fill("test-password-for-playwright");
  await page.getByRole("button", { name: /Sign in/ }).click();
  await expectSignedIn(page);
}

async function openLiveSession(page: Page) {
  const created = await daemonRequest(env("SENTINAL_E2E_CONTROL_WS"), "test-token", {
    type: "CREATE_SESSION", shell: "/bin/zsh", cwd: "/tmp", cols: 100, rows: 30,
    origin: "UI", title: "Half and half", command: null,
  }, "SESSION_UPDATED");
  const session = created.session as { id: number; machine_id: string };
  await page.goto(`/app/sessions/${session.machine_id}:${session.id}`);
  await expect(page.getByRole("heading", { name: "Half and half" })).toBeVisible();
  await expect(page.getByTestId("terminal-host")).toBeVisible();
}

interface Layout {
  viewportHeight: number;
  main: { left: number; right: number; width: number; scrollWidth: number; clientWidth: number };
  terminal: { left: number; right: number; top: number; height: number };
  details: { left: number; right: number };
  /** Where the menu bar ends. */
  barBottom: number;
  host: { scrollWidth: number; clientWidth: number };
  screenWidth: number;
}

async function measure(page: Page): Promise<Layout> {
  return page.evaluate(() => {
    const rect = (selector: string) => {
      const element = document.querySelector(selector);
      if (!element) throw new Error(`missing ${selector}`);
      return element.getBoundingClientRect();
    };
    // Under the glass shell the page lives in the current frame, beside any sheets.
    const main = (document.querySelector("main [data-current]") ?? document.querySelector("main")) as HTMLElement;
    const mainRect = main.getBoundingClientRect();
    const terminal = rect('section[aria-label="Terminal"]');
    const details = rect('section[aria-label="Session details"]');
    const host = document.querySelector('[data-testid="terminal-host"]') as HTMLElement;
    const screen = host.querySelector(".xterm-screen") as HTMLElement | null;
    return {
      viewportHeight: window.innerHeight,
      main: {
        left: mainRect.left, right: mainRect.right, width: mainRect.width,
        scrollWidth: main.scrollWidth, clientWidth: main.clientWidth,
      },
      terminal: { left: terminal.left, right: terminal.right, top: terminal.top, height: terminal.height },
      details: { left: details.left, right: details.right },
      barBottom: document.querySelector('nav[aria-label="Sentinal"]')?.getBoundingClientRect().bottom ?? 0,
      host: { scrollWidth: host.scrollWidth, clientWidth: host.clientWidth },
      screenWidth: screen?.getBoundingClientRect().width ?? 0,
    };
  });
}

/**
 * Wait until the terminal has settled in its box: the same width twice in a
 * row and no sideways overflow. A resize goes through the daemon (one size per
 * Session, T3), so the screen settles after that round trip, not after a
 * fixed delay, and it may first grow or shrink to a size sent earlier.
 */
async function settle(page: Page) {
  let last = -1;
  await expect.poll(async () => {
    const { host, screenWidth } = await measure(page);
    const steady = screenWidth === last && screenWidth > 0;
    last = screenWidth;
    return steady && Math.max(host.scrollWidth, screenWidth) <= host.clientWidth + 1;
  }, { intervals: [250], timeout: 5_000 }).toBe(true);
}

function expectStacked(layout: Layout) {
  // Full content width on top; the details start below it; nothing sideways.
  expect(Math.abs(layout.terminal.left - layout.main.left)).toBeLessThanOrEqual(1);
  expect(Math.abs(layout.terminal.right - layout.main.right)).toBeLessThanOrEqual(2);
  expect(layout.terminal.height).toBeGreaterThanOrEqual(260);
  expect(layout.terminal.height).toBeLessThan(layout.viewportHeight);
  expect(layout.main.scrollWidth).toBeLessThanOrEqual(layout.main.clientWidth + 1);
  expect(layout.host.scrollWidth).toBeLessThanOrEqual(layout.host.clientWidth + 1);
  expect(layout.screenWidth).toBeLessThanOrEqual(layout.host.clientWidth + 1);
}

function expectHalves(layout: Layout) {
  // From the menu bar to the bottom edge, flush left in the content area, exactly half its width.
  expect(layout.barBottom).toBeGreaterThan(0);
  expect(Math.abs(layout.terminal.top - layout.barBottom)).toBeLessThanOrEqual(1);
  expect(Math.abs(layout.terminal.top + layout.terminal.height - layout.viewportHeight)).toBeLessThanOrEqual(1);
  expect(Math.abs(layout.terminal.left - layout.main.left)).toBeLessThanOrEqual(1);
  expect(Math.abs(layout.terminal.right - layout.main.left - layout.main.width / 2)).toBeLessThanOrEqual(2);
  // Nothing sits behind the terminal, and nothing scrolls sideways.
  expect(layout.details.left).toBeGreaterThanOrEqual(layout.terminal.right - 1);
  expect(layout.details.right).toBeLessThanOrEqual(layout.main.right + 1);
  expect(layout.main.scrollWidth).toBeLessThanOrEqual(layout.main.clientWidth + 1);
  expect(layout.host.scrollWidth).toBeLessThanOrEqual(layout.host.clientWidth + 1);
  expect(layout.screenWidth).toBeLessThanOrEqual(layout.host.clientWidth + 1);
}

test("the terminal fills the left half and stays put while the details scroll", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await openLiveSession(page);

  // ≥ 1024 px is the glass shell: no sidebar, the menu bar on top.
  for (const width of [1280, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    await expect.poll(async () => (await measure(page)).terminal.height).toBeGreaterThan(0);
    await settle(page);
    expectHalves(await measure(page));
    await page.screenshot({ path: test.info().outputPath(`session-${width}.png`), animations: "disabled" });
  }

  // A short window forces the details to scroll; the terminal must not move.
  await page.setViewportSize({ width: 1280, height: 280 });
  await settle(page);
  const scrolled = await page.evaluate(() => {
    // The glass Session page scrolls its details column; the classic one scrolls main.
    const details = document.querySelector('section[aria-label="Session details"]') as HTMLElement;
    const scroller = details.scrollHeight > details.clientHeight ? details : (document.querySelector("main") as HTMLElement);
    scroller.scrollTop = scroller.scrollHeight;
    return scroller.scrollTop;
  });
  expect(scrolled).toBeGreaterThan(0);
  await settle(page);
  expectHalves(await measure(page));
  const terminalColour = await page.evaluate(() => {
    const viewport = document.querySelector('[data-testid="terminal-host"] .xterm-viewport') as HTMLElement;
    return getComputedStyle(viewport).backgroundColor;
  });
  expect(terminalColour).toBe("rgb(20, 20, 20)");
  await page.screenshot({ path: test.info().outputPath("session-1280-scrolled.png"), animations: "disabled" });

  // 1024 px still splits in two halves with nothing hidden behind the terminal.
  await page.setViewportSize({ width: 1024, height: 800 });
  await settle(page);
  expectHalves(await measure(page));

  // Below 960 px (UX pass, 2026-11-17) halves squeezed the terminal to about
  // 240 px: it now spans the full width on top, with the details below it.
  await page.setViewportSize({ width: 768, height: 800 });
  await settle(page);
  expectStacked(await measure(page));

  // xterm reflows: a narrower window gives a narrower screen, never a sideways scroll.
  await page.setViewportSize({ width: 1920, height: 900 });
  await settle(page);
  const wide = await measure(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  await settle(page);
  const narrow = await measure(page);
  expect(narrow.screenWidth).toBeLessThan(wide.screenWidth);
  expectHalves(narrow);

  // The terminal follows the theme: paper in light, with nothing dark left behind.
  await switchTheme(page, "light");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  const colours = await page.evaluate(() => {
    const column = document.querySelector('section[aria-label="Terminal"]') as HTMLElement;
    const key = column.querySelector('[aria-label="Terminal keys"] button:nth-child(2)') as HTMLElement;
    return {
      column: getComputedStyle(column).backgroundColor,
      viewport: getComputedStyle(column.querySelector(".xterm-viewport") as HTMLElement).backgroundColor,
      key: getComputedStyle(key).backgroundColor,
      keyText: getComputedStyle(key).color,
    };
  });
  expect(colours.column).toBe("rgb(236, 234, 227)");
  expect(colours.viewport).toBe(colours.column);
  expect(colours.key).toBe("rgb(239, 238, 233)");
  expect(colours.keyText).toBe("rgb(10, 10, 10)");
  await page.screenshot({ path: test.info().outputPath("session-1280-light.png"), animations: "disabled" });
  await switchTheme(page, "dark");
});

test("a finished Session is hidden, restored, and deleted on a real daemon", async ({ page }) => {
  await signIn(page);
  const url = env("SENTINAL_E2E_CONTROL_WS");
  const created = await daemonRequest(url, "test-token", {
    type: "CREATE_SESSION", shell: "/bin/zsh", cwd: "/tmp", cols: 100, rows: 30,
    origin: "UI", title: "Remove me", command: null,
  }, "SESSION_UPDATED");
  const session = created.session as { id: number; machine_id: string };
  const list = async () => {
    const reply = await daemonRequest(url, "test-token", { type: "LIST_SESSIONS" }, "SESSIONS");
    return reply.sessions as Array<{ id: number; state: string; dismissed_at?: number | null }>;
  };
  const stored = async () => (await list()).find((entry) => entry.id === session.id);

  // A live Session offers neither; it must be stopped first.
  await page.goto(`/app/sessions/${session.machine_id}:${session.id}`);
  await expect(page.getByRole("heading", { name: "Remove me" })).toBeVisible();
  await expect(currentPage(page).getByRole("button", { name: "Hide" })).toHaveCount(0);

  await daemonRequest(url, "test-token", { type: "KILL", session_id: session.id }, "SESSION_UPDATED");
  await expect.poll(async () => ["COMPLETED", "FAILED", "INTERRUPTED"].includes((await stored())?.state ?? "")).toBe(true);

  const hide = currentPage(page).getByRole("button", { name: "Hide" });
  await expect(hide).toBeVisible();
  await hide.click();
  await expect(page).toHaveURL(/\/app\/overview$/);
  await expect.poll(async () => Boolean((await stored())?.dismissed_at)).toBe(true);
  await expect(currentPage(page).getByText("Remove me")).toHaveCount(0);

  await page.goto("/app/sessions/hidden");
  const row = currentPage(page).getByRole("listitem").filter({ hasText: "Remove me" });
  await row.getByRole("button", { name: "Restore" }).click();
  await expect.poll(async () => Boolean((await stored())?.dismissed_at)).toBe(false);

  await page.goto(`/app/sessions/${session.machine_id}:${session.id}`);
  await currentPage(page).getByRole("button", { name: "Delete…" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete" }).click();
  await expect(page).toHaveURL(/\/app\/overview$/);
  await expect.poll(stored).toBeUndefined();
  await expect(currentPage(page).getByText("Remove me")).toHaveCount(0);
});

// T3.6: one size per Session. Two windows of different sizes on the same
// Session draw the same screen, cell for cell, whichever one was typed in last.
test("two windows of different sizes show the same screen, whoever types", async ({ browser }) => {
  const created = await daemonRequest(env("SENTINAL_E2E_CONTROL_WS"), "test-token", {
    type: "CREATE_SESSION", shell: "/bin/zsh", cwd: "/tmp", cols: 100, rows: 30,
    origin: "UI", title: "Two windows", command: null,
  }, "SESSION_UPDATED");
  const session = created.session as { id: number; machine_id: string };
  const url = `/app/sessions/${session.machine_id}:${session.id}`;

  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const wide = await context.newPage();
  await signIn(wide);
  const narrow = await context.newPage();
  await narrow.setViewportSize({ width: 1024, height: 700 });

  const open = async (page: Page) => {
    await page.goto(url);
    await expect(page.getByRole("heading", { name: "Two windows" })).toBeVisible();
    await expect(currentPage(page).getByText("attached", { exact: true })).toBeVisible();
  };
  await open(wide);
  await open(narrow);

  /** Every row of the terminal, as text. */
  const screen = (page: Page) =>
    page.getByTestId("terminal-host").locator(".xterm-rows > div").evaluateAll((rows) =>
      rows.map((row) => (row.textContent ?? "").replace(/ /g, " ").trimEnd()),
    );
  const typeIn = async (page: Page, text: string) => {
    await page.getByTestId("terminal-host").click();
    await page.keyboard.type(text);
  };
  const sameScreen = async () => {
    // Both sides are read on every try: either window may still be resizing.
    await expect.poll(async () => {
      const [a, b] = await Promise.all([screen(narrow), screen(wide)]);
      return JSON.stringify(a) === JSON.stringify(b) ? "same" : `${JSON.stringify(a)} != ${JSON.stringify(b)}`;
    }, { timeout: 10_000 }).toBe("same");
  };

  await typeIn(wide, "typed in the wide window ");
  await expect(wide.getByTestId("terminal-host")).toContainText("typed in the wide window");
  await sameScreen();
  // The narrow window shows the wide window's screen and can take the size.
  await expect(narrow.getByText(/Sized for another device/)).toBeVisible();
  await expect(wide.getByText(/Sized for another device/)).toHaveCount(0);

  await typeIn(narrow, "then in the narrow one");
  await expect(narrow.getByTestId("terminal-host")).toContainText("then in the narrow one");
  await expect(wide.getByText(/Sized for another device/)).toBeVisible({ timeout: 10_000 });
  await expect(narrow.getByText(/Sized for another device/)).toHaveCount(0);
  await sameScreen();
  await expect(wide.getByTestId("terminal-host")).toContainText("typed in the wide window");

  // One tap gives the size back.
  await wide.getByRole("button", { name: "Use this size" }).click();
  await expect(wide.getByText(/Sized for another device/)).toHaveCount(0, { timeout: 10_000 });
  await sameScreen();
  await context.close();
});
