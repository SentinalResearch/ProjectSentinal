import { expect, test } from "@playwright/test";
import { daemonRequest, e2eEnv as env } from "./support/adopt.mjs";
import { currentPage, expectSignedIn } from "./support/shell";

const PROOF = "torch.OutOfMemoryError: CUDA out of memory. Tried to allocate 2.00 GiB";

/**
 * Milestone 6.6 in the browser. This suite's terminal only echoes, so a failed
 * Command is put into the daemon's HISTORY replies; finding the reason from
 * real output is tested in `crates/daemon/tests/explain_failure.rs`.
 */
test("a failure says why on desktop and phone, and its button types without Enter", async ({ page }) => {
  const created = (await daemonRequest(env("SENTINAL_E2E_CONTROL_WS"), "test-token", {
    type: "CREATE_SESSION", shell: "/bin/zsh", cwd: "/tmp", cols: 100, rows: 30, origin: "UI", title: "Fit", command: null,
  }, "SESSION_UPDATED")).session as { id: number; machine_id: string };
  const failed = {
    id: 990_001, session_id: created.id, machine_id: created.machine_id, text: "python fit.py --batch-size 64", cwd: "/tmp",
    started_at: Date.now() - 252_000, finished_at: Date.now(), exit_code: 1, class: null,
    failure: { reason: "OUT_OF_GPU_MEMORY", source: "RULE", proof: PROOF, changed: [{ option: "--batch-size", now: "64", before: "32" }] },
  };
  const typed: string[] = [];
  await page.routeWebSocket(/\/ws$/, (socket) => {
    const server = socket.connectToServer();
    socket.onMessage((message) => {
      if (typeof message !== "string") typed.push(message.toString("latin1"));
      server.send(message);
    });
    server.onMessage((message) => {
      const reply = typeof message === "string" ? JSON.parse(message) : undefined;
      if (reply?.payload?.type !== "HISTORY") return socket.send(message);
      if (reply.payload.commands.every((command: { machine_id: string }) => command.machine_id === created.machine_id)) {
        reply.payload.commands.unshift(failed);
      }
      socket.send(JSON.stringify(reply));
    });
  });

  await page.goto("/login");
  await page.getByLabel("Password", { exact: true }).fill("test-password-for-playwright");
  await page.getByRole("button", { name: /Sign in/ }).click();
  await expectSignedIn(page);

  const session = `/app/sessions/${created.machine_id}:${created.id}`;
  const card = page.getByRole("region", { name: "Why it failed" });
  await page.setViewportSize({ width: 390, height: 844 });
  for (const path of [session, "/app/history"]) {
    await page.goto(path);
    await expect(page.getByText("Out of GPU memory").first()).toBeVisible();
    await expect(page.getByText(PROOF).first()).toBeVisible();
    // Nothing sticks out sideways on a phone.
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  }

  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/app/history");
  await expect(page.getByText("Out of GPU memory").first()).toBeVisible();
  await page.goto(session);
  await expect(card).toContainText("Changed since it last worked: --batch-size 64 (was 32)");
  await expect(card.getByRole("group", { name: "Was this right?" })).toBeVisible();

  // A line the local model chose is marked as a guess and offers nothing.
  const known = failed.failure;
  failed.failure = { reason: "UNKNOWN", source: "MODEL", proof: "quota reached, push refused", changed: [] };
  await page.reload();
  await expect(card).toContainText("Sentinal thinks this line shows why");
  await expect(card).toContainText("quota reached, push refused");
  await expect(card.getByRole("button", { name: /Open with/ })).toHaveCount(0);
  failed.failure = known;
  await page.reload();

  await card.getByRole("button", { name: "Open with --batch-size 32" }).click();
  await expect(page).not.toHaveURL(new RegExp(`:${created.id}$`));
  await expect(currentPage(page).getByText("attached", { exact: true })).toBeVisible();
  await expect.poll(() => typed.join("")).toContain("python fit.py --batch-size 32");
  // Typed, not started: Enter stays with the owner.
  expect(typed.join("").split("--batch-size 32")[1]).not.toMatch(/[\r\n]/);
});
