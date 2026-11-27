import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { daemonRequest, e2eEnv as env } from "./support/adopt.mjs";
import { expectSignedIn } from "./support/shell";

// Milestone 4.I: an accessibility audit of every page, on the production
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

const DESKTOP = [
  "/app/overview",
  "/app/split",
  "/app/agents",
  "/app/history",
  "/app/recipes",
  "/app/sessions/hidden",
  "/app/settings/machines",
  "/app/settings/agents",
  "/app/settings/notifications",
  "/app/settings/diagnostics",
  "/app/settings/account",
  "SESSION",
];
const PHONE = ["/app/overview", "/app/split", "/app/settings", "SESSION", "SESSION/terminal"];

for (const theme of THEMES) {
  test.describe(`${theme}`, () => {
    test.beforeEach(async ({ page }) => {
      await page.addInitScript((value) => {
        try {
          localStorage.setItem("sentinal.theme", value);
        } catch {
          // A blocked storage just keeps the default theme.
        }
      }, theme);
    });

    test("sign-in page", async ({ page }) => {
      await page.goto("/login");
      await expect(page.getByLabel("Password", { exact: true })).toBeVisible();
      await settle(page);
      expect(await audit(page)).toEqual([]);
    });

    test("every desktop page", async ({ page }) => {
      await page.setViewportSize({ width: 1440, height: 900 });
      await signIn(page);
      const broken: string[] = [];
      for (const path of DESKTOP) {
        await page.goto(path.replace("SESSION", sessionPath));
        await settle(page);
        broken.push(...(await audit(page)).map((line) => `${path}: ${line}`));
      }
      expect(broken).toEqual([]);
    });

    test("every phone page", async ({ browser }) => {
      const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
      await context.addInitScript((value) => {
        try {
          localStorage.setItem("sentinal.theme", value);
        } catch {
          // A blocked storage just keeps the default theme.
        }
      }, theme);
      const page = await context.newPage();
      await page.goto("/login");
      await page.getByLabel("Password", { exact: true }).fill("test-password-for-playwright");
      await page.getByRole("button", { name: /Sign in/ }).click();
      await page.waitForURL(/\/app\//);
      const broken: string[] = [];
      for (const path of PHONE) {
        await page.goto(path.replace("SESSION", sessionPath));
        await settle(page);
        broken.push(...(await audit(page)).map((line) => `${path}: ${line}`));
      }
      await context.close();
      expect(broken).toEqual([]);
    });
  });
}
