import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { daemonRequest, e2eEnv as env } from "./support/adopt.mjs";
import { currentPage, expectSignedIn } from "./support/shell";

// Milestone 4.I: an accessibility audit of every page and the main overlays, on the production
// build against a real daemon, in light and dark, desktop and phone. axe-core
// runs the same rules as Lighthouse's accessibility score; the gate is no
// WCAG 2.1 A/AA violation at all, which is stricter than a score of 95.

const TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"];
const THEMES = ["light", "dark"] as const;

async function signIn(page: Page) {
  await page.goto("/login");
  await page.getByLabel("Password", { exact: true }).fill("test-password-for-playwright");
  await page.getByRole("button", { name: /Sign in/ }).click();
  await expectSignedIn(page);
}

/** Every rule broken on the page, one line each, for a readable failure. */
async function audit(page: Page): Promise<string[]> {
  // The terminal is xterm's canvas and hidden helper textarea: what it shows
  // is the program's own output, not ours to grade.
  const results = await new AxeBuilder({ page }).withTags(TAGS).exclude(".xterm").analyze();
  return results.violations.map(
    (violation) =>
      `${violation.id} (${violation.impact}): ${violation.help} — ${violation.nodes
        .slice(0, 3)
        .map((node) => `${node.target.join(" ")} ${node.html.slice(0, 160)} ${(node.failureSummary ?? "").split("\n").slice(1, 2).join("")}`)
        .join(" | ")}`,
  );
}

async function settle(page: Page) {
  await page.waitForLoadState("networkidle").catch(() => undefined);
  // Let the glass shell's entry transitions finish before colours are read.
  await page.waitForTimeout(400);
}

let sessionPath = "";

test.beforeAll(async () => {
  const created = await daemonRequest(env("SENTINAL_E2E_CONTROL_WS"), "test-token", {
    type: "CREATE_SESSION", shell: "/bin/zsh", cwd: "/tmp", cols: 100, rows: 30,
    origin: "UI", title: "Audited", command: null,
  }, "SESSION_UPDATED");
  const session = created.session as { id: number; machine_id: string };
  sessionPath = `/app/sessions/${session.machine_id}:${session.id}`;
});

const SETTINGS = ["machines", "model", "agents", "notifications", "diagnostics", "account", "setup"].map((tab) => `/app/settings/${tab}`);
const PAGES = [
  "/app/overview",
  "/app/split",
  "/app/agents",
  "/app/jobs",
  "/app/machines",
  "/app/history",
  "/app/recipes",
  "RECIPE",
  // A control's projection carries no project, so this is what it shows:
  // "Project not found." (docs/TASKS.md Q17).
  "/app/projects/any",
  "/app/sessions/hidden",
  "/app/settings",
  ...SETTINGS,
  "SESSION",
];

async function usePage(page: Page, theme: string) {
  await page.addInitScript((value) => localStorage.setItem("sentinal.theme", value), theme);
}

/** Every page, checking that each is the one asked for, loaded, in this theme. */
async function auditPages(page: Page, paths: string[], theme: string): Promise<string[]> {
  await page.goto("/app/recipes");
  await page.getByRole("button").or(page.getByRole("link")).filter({ hasText: "cargo test" }).first().click({ timeout: 10_000 });
  await expect(page).toHaveURL(/\/app\/recipes\/./);
  const recipe = new URL(page.url()).pathname;
  const broken: string[] = [];
  for (const path of paths) {
    const url = path.replace("SESSION", sessionPath).replace("RECIPE", recipe);
    await page.goto(url);
    await settle(page);
    expect(decodeURIComponent(new URL(page.url()).pathname)).toContain(decodeURIComponent(url));
    await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
    await expect(currentPage(page)).toContainText(/\S/);
    await expect(currentPage(page).getByText("Loading…", { exact: true })).toHaveCount(0);
    broken.push(...(await audit(page)).map((line) => `${path}: ${line}`));
  }
  return broken;
}

for (const theme of THEMES) {
  test.describe(theme, () => {
    test("sign-in and first-time setup", async ({ page }) => {
      await usePage(page, theme);
      await page.goto("/login");
      await expect(page.getByLabel("Password", { exact: true })).toBeVisible();
      await settle(page);
      const broken = (await audit(page)).map((line) => `login: ${line}`);
      // This daemon already has a password; only its answer is replaced.
      await page.route("**/api/v1/auth/status", (route) => route.fulfill({ json: { setup_required: true } }));
      await page.goto("/setup");
      await expect(page.getByLabel("Machine token")).toBeVisible();
      await settle(page);
      broken.push(...(await audit(page)).map((line) => `setup: ${line}`));
      expect(broken).toEqual([]);
    });

    test("every desktop page", async ({ page }) => {
      test.setTimeout(120_000);
      await usePage(page, theme);
      await page.setViewportSize({ width: 1440, height: 900 });
      await signIn(page);
      expect(await auditPages(page, PAGES, theme)).toEqual([]);
    });

    test("desktop overlays", async ({ page }) => {
      test.setTimeout(120_000);
      await usePage(page, theme);
      await page.setViewportSize({ width: 1440, height: 900 });
      await signIn(page);
      const broken: string[] = [];
      const check = async (name: string) => {
        await settle(page);
        broken.push(...(await audit(page)).map((line) => `${name}: ${line}`));
      };
      await page.goto("/app/settings/account");
      await page.getByRole("button", { name: "Sign out everywhere" }).click();
      await expect(page.getByText("Sign out every browser and terminal?")).toBeVisible();
      await check("confirm dialog");
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Search or type a command" }).click();
      await expect(page.getByRole("combobox", { name: "Command" })).toBeVisible();
      await check("prompt");
      await page.keyboard.press("Escape");
      // Below 768 px the places are behind Menu.
      const size = page.viewportSize();
      await page.setViewportSize({ width: 390, height: 844 });
      await page.getByRole("button", { name: "Menu", exact: true }).click();
      await expect(page.getByRole("dialog", { name: "Menu" })).toBeVisible();
      await check("phone menu");
      await page.keyboard.press("Escape");
      if (size) await page.setViewportSize(size);
      await page.getByRole("button", { name: /unread notification|^Notifications$/ }).first().click();
      await expect(page.getByRole("dialog", { name: "Notifications" })).toBeVisible();
      await check("notifications");
      await page.keyboard.press("Escape");
      await page.goto("/app/settings/machines");
      await page.getByRole("button", { name: "Add a Machine" }).first().click();
      await expect(page.getByRole("dialog", { name: "Add Machine" })).toBeVisible();
      await check("Add Machine");
      expect(broken).toEqual([]);
    });

    test("every phone page and its prompt", async ({ browser }) => {
      test.setTimeout(120_000);
      const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
      const page = await context.newPage();
      await usePage(page, theme);
      await page.goto("/login");
      await page.getByLabel("Password", { exact: true }).fill("test-password-for-playwright");
      await page.getByRole("button", { name: /Sign in/ }).click();
      await page.waitForURL(/\/app\//);
      const broken = await auditPages(page, [...PAGES, "SESSION/terminal"], theme);
      await page.goto("/app/overview");
      await page.getByRole("button", { name: /^Search or type a command/ }).click();
      await expect(page.getByRole("combobox", { name: "Command" })).toBeVisible();
      await settle(page);
      broken.push(...(await audit(page)).map((line) => `prompt: ${line}`));
      await context.close();
      expect(broken).toEqual([]);
    });
  });
}
