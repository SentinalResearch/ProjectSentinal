import { expect, test, type Page } from "@playwright/test";
import { daemonRequest, e2eEnv } from "./support/adopt.mjs";
import { expectSignedIn } from "./support/shell";

const password = "test-password-for-playwright";

/** Save a reviewed artifact for the screen (not a pixel golden). */
async function shot(page: Page, name: string) {
  await page.screenshot({ path: test.info().outputPath(`${name}.png`), animations: "disabled" });
}

async function signIn(page: Page) {
  await page.goto("/login");
  const field = page.getByLabel("Password", { exact: true });
  await expect(field).toBeVisible();
  await shot(page, "b1-sign-in");
  await field.fill(password);
  await page.getByRole("button", { name: /Sign in/ }).click();
  await expect(page.getByRole("navigation", { name: "Sentinal" }).getByRole("link", { name: "Sentinal, home" })).toBeVisible();
}

/** Nothing scrolls sideways except the deliberate chip rows and key bar, which scroll inside themselves. */
async function expectNoHorizontalOverflow(page: Page) {
  const overflow = await page.evaluate(() => {
    const roots = [document.documentElement, ...Array.from(document.querySelectorAll("main"))];
    return roots.some((element) => element.scrollWidth > element.clientWidth + 1);
  });
  expect(overflow).toBe(false);
}

const PLACE = { Sessions: "dashboard", Terminals: "terminals", History: "history", Recipes: "recipes", Settings: "settings" } as const;
const PATH = { Sessions: /\/app\/overview$/, Terminals: /\/app\/split$/, History: /\/app\/history/, Recipes: /\/app\/recipes$/, Settings: /\/app\/settings$/ };

/** Switch top-level pages the phone way: the prompt's `go`. */
async function goTo(page: Page, label: keyof typeof PLACE) {
  await page.getByRole("button", { name: "Search or type a command" }).click();
  await page.getByRole("combobox", { name: "Command" }).fill(`go ${PLACE[label]}`);
  await expect(page.getByRole("option", { selected: true })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(PATH[label]);
}

/** A synthetic left-edge swipe (Chromium with touch). */
async function swipeFromLeftEdge(page: Page) {
  await page.evaluate(() => {
    const touch = (x: number) => new Touch({ identifier: 1, target: document.body, clientX: x, clientY: 400 });
    window.dispatchEvent(new TouchEvent("touchstart", { touches: [touch(6)], changedTouches: [touch(6)] }));
    window.dispatchEvent(new TouchEvent("touchend", { touches: [], changedTouches: [touch(180)] }));
  });
}

async function expectNoBrowserCredential(page: Page) {
  const stored = await page.evaluate(() => JSON.stringify({ ...localStorage, ...sessionStorage }));
  // Only preferences: theme, the learning tip, notification read / auto-clear choices.
  const preferences = ["sentinal.theme", "sentinal.learn", "sentinal.lifecycle"];
  expect(Object.keys(JSON.parse(stored)).filter((key) => !preferences.includes(key))).toEqual([]);
  expect(stored).not.toContain(password);
  expect(page.url()).not.toMatch(/token=/i);
}

/** Text of the terminal rows wholly inside the visible terminal box (DOM renderer under automation). */
async function visibleTerminalRows(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const host = [...document.querySelectorAll<HTMLElement>('[data-testid="terminal-host"]')].find((element) => element.offsetParent);
    if (!host) return [];
    const box = host.getBoundingClientRect();
    return [...host.querySelectorAll(".xterm-rows > div")]
      .filter((row) => {
        const rect = row.getBoundingClientRect();
        return rect.top >= box.top - 1 && rect.bottom <= box.bottom + 1;
      })
      .map((row) => (row.textContent ?? "").trimEnd());
  });
}

/** One finger dragged vertically over the terminal, as a phone sends it. */
async function dragTerminal(page: Page, fromY: number, toY: number) {
  const cdp = await page.context().newCDPSession(page);
  const point = (y: number) => [{ x: 195, y }];
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: point(fromY) });
  for (let step = 1; step <= 10; step += 1) {
    await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: point(fromY + ((toY - fromY) * step) / 10) });
  }
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await cdp.detach();
}

test.describe("phone 390×844", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("menu, prompt, Session, terminal, and Ctrl-C sheet on the production build", async ({ page }) => {
    test.setTimeout(120_000);
    // Time keeps flowing; installing the clock only lets the test jump ahead.
    await page.clock.install();
    await signIn(page);

    // The mark on top; Menu, search and New at the bottom.
    const island = page.getByRole("navigation", { name: "Sentinal" });
    await expect(page.getByRole("navigation", { name: "Tabs" })).toHaveCount(0);
    await expect(island.getByRole("link", { name: "Sentinal, home" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Search or type a command" })).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await shot(page, "m1-dashboard");

    // The prompt does what the menu's search did.
    await page.getByRole("button", { name: "Search or type a command" }).click();
    await page.getByRole("combobox", { name: "Command" }).fill("Watched");
    await expect(page.getByRole("option", { name: /Watched job|watched-job/ }).first()).toBeVisible();
    await shot(page, "m2-prompt");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog", { name: "Prompt" })).toHaveCount(0);

    // Menu covers the page with every place; the current one is marked.
    await page.getByRole("button", { name: "Menu", exact: true }).click();
    const menu = page.getByRole("dialog", { name: "Menu" });
    await expect(menu.getByRole("link", { name: "Sessions" })).toHaveAttribute("aria-current", "page");
    await shot(page, "m1-menu");
    await menu.getByRole("link", { name: "Machines" }).click();
    await expect(page).toHaveURL(/\/app\/machines$/);
    await expect(menu).toHaveCount(0);

    // Only what needs you, and back to everything.
    await page.goto("/app/overview?needs=1");
    await expect(page.getByRole("region", { name: "Running" })).toHaveCount(0);
    await shot(page, "m1-needs-you");
    await page.getByRole("link", { name: "Show all →" }).click();
    await expect(page.getByRole("region", { name: "Running" })).toBeVisible();

    // A Session row opens the Session.
    // Targets "Watched job" (created once in session-smoke.spec.ts, never torn
    // down) specifically, not just the first row: by this point in the chain
    // adopted-log.spec.ts's reduced-capture Session can legitimately sort
    // first (most recently updated), and this test needs an attachable
    // FULL-capture Session for its later "Open terminal" step.
    const row = page.locator("main a[href^='/app/sessions/']", { hasText: "Watched job" }).first();
    await expect(row).toBeVisible();
    await row.click();
    await expect(page.getByRole("button", { name: "Back to Sessions" })).toBeVisible();
    await expect(page.getByRole("list", { name: "Metrics" })).toBeVisible();
    await shot(page, "b3-session");

    // A swipe from the left edge goes back, like the ‹ on top.
    const sessionUrl = page.url();
    await swipeFromLeftEdge(page);
    await expect(page.getByRole("navigation", { name: "Sentinal" }).getByRole("link", { name: "Sentinal, home" })).toBeVisible();
    await page.goto(sessionUrl);
    await expect(page.getByRole("list", { name: "Metrics" })).toBeVisible();

    await page.getByRole("link", { name: "Open terminal" }).click();
    await expect(page.getByRole("button", { name: "Back to Session" })).toBeVisible();
    // The built-in keyboard replaces the OS one (MOBILE_GLASS_SPEC §4).
    await expect(page.locator(".xterm-helper-textarea")).toHaveAttribute("inputmode", "none");
    const keys = page.getByRole("group", { name: "Terminal keys" });
    await expect(keys.getByRole("button", { name: "Ctrl" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Search or type a command" })).toHaveCount(0);
    await shot(page, "m3-terminal");

    // Make it a long job: five minutes later, ^C asks first (MOBILE_GLASS_SPEC §5, ≥ 30 s).
    await page.clock.fastForward("05:00");
    await keys.getByRole("button", { name: "Ctrl" }).click();
    await shot(page, "m5-ctrl");
    await page.getByRole("button", { name: /Control C, interrupt/ }).click();
    const sheet = page.getByRole("dialog", { name: /^Send \^C to / });
    await expect(sheet).toBeVisible();
    await shot(page, "c2-ctrl-c-sheet");
    await sheet.getByRole("button", { name: "Cancel" }).click();
    await expect(sheet).toHaveCount(0);

    // Rotation keeps the same terminal screen; nothing reloads.
    await page.setViewportSize({ width: 844, height: 390 });
    await expect(page.getByRole("button", { name: "Back to Session" })).toBeVisible();
    await expect(page.getByTestId("terminal-host")).toBeVisible();
    await shot(page, "c1-terminal-landscape");
    await page.setViewportSize({ width: 390, height: 844 });

    await page.getByRole("button", { name: "Back to Session" }).click();
    await expect(page.getByRole("list", { name: "Metrics" })).toBeVisible();
    await expectNoBrowserCredential(page);
  });

  test("a terminal sized by another device keeps its newest rows in view and scrolls back by touch", async ({ page, browser }) => {
    test.setTimeout(120_000);
    const created = await daemonRequest(e2eEnv("SENTINAL_E2E_CONTROL_WS"), "test-token", {
      type: "CREATE_SESSION", shell: "/bin/zsh", cwd: "/tmp", cols: 100, rows: 30,
      origin: "WATCH", title: "Laptop sized", command: null,
    }, "SESSION_UPDATED");
    const session = created.session as { id: number; machine_id: string };
    const path = `/app/sessions/${session.machine_id}:${session.id}`;

    // The laptop types, so the Session takes the laptop's (larger) size. The
    // echoing test PTY prints what is typed: 80 numbered lines, then a marker.
    const laptop = await browser.newContext({ viewport: { width: 1400, height: 900 } });
    const desk = await laptop.newPage();
    await desk.goto("/login");
    await desk.getByLabel("Password", { exact: true }).fill(password);
    await desk.getByRole("button", { name: /Sign in/ }).click();
    await expectSignedIn(desk);
    await desk.goto(path);
    await desk.getByTestId("terminal-host").locator(".xterm-screen").click();
    const lines = Array.from({ length: 80 }, (_, index) => `row ${String(index + 1).padStart(3, "0")}`);
    for (const line of lines) {
      await desk.keyboard.insertText(line);
      // CR then LF: the echo is a line break on the screen.
      await desk.keyboard.press("Enter");
      await desk.keyboard.press("Control+J");
    }
    await desk.keyboard.insertText("THE-END");

    await signIn(page);
    await page.goto(`${path}/terminal`);
    await expect(page.getByText(/Sized for another device/)).toBeVisible();
    const clean = (rows: string[]) => rows.every((row) => /^(row \d{3}|THE-END)?$/.test(row));

    // Attach: the newest row is in view, nothing drawn over anything.
    await expect.poll(() => visibleTerminalRows(page)).toContain("THE-END");
    expect(clean(await visibleTerminalRows(page))).toBe(true);
    await shot(page, "c1-terminal-other-size");

    // A swipe down shows older output, never the page or the keyboard.
    const firstBefore = (await visibleTerminalRows(page)).find((row) => row.startsWith("row")) ?? "row 999";
    for (let swipe = 0; swipe < 3; swipe += 1) await dragTerminal(page, 150, 450);
    await expect.poll(async () => (await visibleTerminalRows(page)).find((row) => row.startsWith("row")) ?? "")
      .toMatch(/^row \d{3}$/);
    const firstAfter = (await visibleTerminalRows(page)).find((row) => row.startsWith("row")) ?? "";
    expect(firstAfter < firstBefore).toBe(true);
    expect(await page.evaluate(() => window.scrollY)).toBe(0);
    await page.getByRole("button", { name: "Back to the latest" }).click();
    await expect.poll(() => visibleTerminalRows(page)).toContain("THE-END");

    // Keyboard hidden and shown, and rotation: still the newest rows, still clean.
    for (const name of ["Hide keyboard", "Show keyboard"]) {
      await page.getByRole("button", { name }).click();
      await expect.poll(() => visibleTerminalRows(page)).toContain("THE-END");
      expect(clean(await visibleTerminalRows(page))).toBe(true);
    }
    await page.setViewportSize({ width: 844, height: 390 });
    await expect.poll(() => visibleTerminalRows(page)).toContain("THE-END");
    expect(clean(await visibleTerminalRows(page))).toBe(true);
    await page.setViewportSize({ width: 390, height: 844 });
    await laptop.close();
  });

  test("a notification link to a missing Session stays on its Machine and goes back to Sessions", async ({ page }) => {
    await signIn(page);
    const first = await page.locator("main a[href^='/app/sessions/']").first().getAttribute("href");
    const machine = decodeURIComponent(first ?? "").replace("/app/sessions/", "").split(":")[0];
    await page.goto(`/app/sessions/${encodeURIComponent(`${machine}:999999`)}`);
    await expect(page.getByText(/Session missing/)).toBeVisible();
    await shot(page, "b3-missing");
    await page.getByRole("button", { name: "Back to Sessions" }).click();
    await expect(page.getByRole("navigation", { name: "Sentinal" }).getByRole("link", { name: "Sentinal, home" })).toBeVisible();
  });

  test("Terminals, History filters, Recipes, Settings, and theme", async ({ page }) => {
    test.setTimeout(120_000);
    await signIn(page);

    await goTo(page, "Terminals");
    await expect(page.getByText(/open · tap one to go full screen/)).toBeVisible();
    await shot(page, "c3-terminals");

    await goTo(page, "History");
    await expect(page.getByRole("searchbox", { name: "Search commands" })).toBeVisible();
    await shot(page, "d1-history");
    await page.getByRole("button", { name: /^Filters/ }).click();
    const filters = page.getByRole("dialog", { name: "Filters" });
    await expect(filters.getByRole("group", { name: "Result" })).toBeVisible();
    await shot(page, "d2-filters");
    await filters.getByRole("button", { name: /^Show \d+ results?$/ }).click();
    await expect(filters).toHaveCount(0);

    await goTo(page, "Recipes");
    const recipe = page.locator("main a[href^='/app/recipes/']").first();
    await expect(recipe).toBeVisible();
    await shot(page, "d3-recipes");
    await recipe.click();
    await expect(page.getByRole("radiogroup", { name: "Target machine" })).toBeVisible();
    await shot(page, "d4-run-recipe");
    // Run it on the Machine that owns this catalog entry: the new Session
    // opens on a phone screen under that Machine's composite identity.
    const owner = decodeURIComponent(new URL(page.url()).pathname.split("/").pop() ?? "").split("/")[0];
    const runButton = page.getByRole("button", { name: /^Run on / });
    await expect(runButton).toBeEnabled();
    await runButton.click();
    await expect(page.getByRole("button", { name: "Back to Sessions" })).toBeVisible({ timeout: 10_000 });
    expect(decodeURIComponent(new URL(page.url()).pathname)).toMatch(new RegExp(`^/app/sessions/${owner}:\\d+$`));
    await shot(page, "d4-recipe-session");

    // Back returns along in-app history: Session → Run Recipe → Recipes.
    await page.getByRole("button", { name: "Back to Sessions" }).click();
    await page.getByRole("button", { name: "Back to Recipes" }).click();
    await goTo(page, "Settings");
    await expect(page.getByRole("region", { name: "Machines" })).toBeVisible();
    await shot(page, "e1-settings");
    await page.getByRole("link", { name: /Notifications/ }).click();
    await expect(page.getByRole("button", { name: "Back to Settings" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Turn on here" })).toBeVisible();
    await shot(page, "e3-notifications");
    await page.getByRole("button", { name: "Back to Settings" }).click();
    await page.getByRole("region", { name: "Settings" }).getByRole("link", { name: /^Machines/ }).click();
    await expect(page.getByRole("radiogroup", { name: "Machine" }).getByRole("radio").first()).toBeChecked();
    await shot(page, "e2-machines");
    await page.getByRole("button", { name: "Back to Settings" }).click();
    await page.getByRole("link", { name: /^Local model/ }).click();
    await expect(page.getByRole("switch", { name: "Local model" })).toBeVisible({ timeout: 30_000 });
    await shot(page, "e5-local-model");
    await page.getByRole("button", { name: "Back to Settings" }).click();
    await page.getByRole("link", { name: /Account/ }).click();
    await expect(page.getByRole("heading", { name: "Account" })).toBeVisible();
    await shot(page, "e4-account");

    await page.getByRole("button", { name: "Back to Settings" }).click();
    await page.getByRole("radio", { name: "Light" }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
    await goTo(page, "Sessions");
    await shot(page, "b2-overview-light");
    await goTo(page, "Settings");
    await page.getByRole("radio", { name: "Dark" }).click();
    await expectNoBrowserCredential(page);
  });

  test("startup hands a signed-out phone to sign-in", async ({ page }) => {
    await page.context().clearCookies();
    await page.goto("/");
    await expect(page.getByRole("list", { name: "Startup checks" })).toBeVisible();
    await shot(page, "a1-startup");
    await expect(page).toHaveURL(/\/login$/);
    await expect(page.getByRole("heading", { name: "Sign in to Sentinal" })).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await shot(page, "a2-sign-in");
  });
});

test.describe("small phone 320×568", () => {
  test.use({ viewport: { width: 320, height: 568 }, hasTouch: true, isMobile: true });

  test("Sessions and one Session fit without sideways scrolling", async ({ page }) => {
    await signIn(page);
    await expectNoHorizontalOverflow(page);
    await shot(page, "b2-overview-320");
    await page.locator("main a[href^='/app/sessions/']").first().click();
    await expect(page.getByRole("list", { name: "Metrics" })).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await shot(page, "b3-session-320");
  });
});
