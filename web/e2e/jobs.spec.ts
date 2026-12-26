import { expect, test } from "@playwright/test";
import { currentPage, expectSignedIn } from "./support/shell";

// The Jobs page against real daemons (J2). Their terminals are fake, so a Job
// runs until it is stopped; how Jobs end is tested in crates/daemon/tests/jobs.rs.

test("a Job is checked, runs in an approved list, and is stopped", async ({ page }) => {
  await page.goto("/login");
  await page.getByLabel("Password", { exact: true }).fill("test-password-for-playwright");
  await page.getByRole("button", { name: /Sign in/ }).click();
  await expectSignedIn(page);
  await page.goto("/app/jobs");
  const jobs = currentPage(page);

  const add = async (name: string, folder: string) => {
    await jobs.getByRole("button", { name: "Add a job" }).click();
    const form = jobs.getByRole("form", { name: "Add a job" });
    await form.getByLabel("Command", { exact: true }).fill("ls -la | cat");
    await form.getByLabel("Folder", { exact: true }).fill(folder);
    await form.getByLabel("Name", { exact: true }).fill(name);
    await form.getByRole("button", { name: "Add to the list" }).click();
    await expect(form).toHaveCount(0);
  };
  await add("e2e list", "/tmp");
  await add("e2e lost", "/tmp/no-such-folder-for-sentinal");

  await expect(jobs.getByRole("region", { name: "Needs attention" })).toContainText("Folder not found: /tmp/no-such-folder-for-sentinal");
  const ready = jobs.getByRole("region", { name: "Ready" });
  await expect(ready).toContainText("e2e list");
  await expect(jobs.getByRole("region", { name: "Running now" })).toHaveCount(0);

  // An approved list runs by itself (J3): what runs is shown before it is approved.
  await jobs.getByRole("button", { name: /^Run a list/ }).first().click();
  const list = jobs.getByRole("form", { name: /^Run a list on/ });
  await expect(list).toContainText("ls -la | cat");
  await expect(list).not.toContainText("e2e lost");
  await list.getByRole("button", { name: "Start this list" }).click();
  await expect(list).toHaveCount(0);
  const running = jobs.getByRole("region", { name: "Running now" });
  await expect(running.getByRole("link", { name: "e2e list" })).toHaveAttribute("href", /\/app\/sessions\//, { timeout: 15_000 });
  await expect(jobs.getByText(/^1 of 1 approved job left/)).toBeVisible();
  await running.getByRole("button", { name: /^Stop: e2e list/ }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Stop the job" }).click();
  const finished = jobs.getByRole("region", { name: "Finished" });
  await expect(finished).toContainText("Cancelled");
  await finished.getByRole("button", { name: /^Remove: e2e list/ }).click();
  await expect(finished).toHaveCount(0);

  // The owner takes the Machine and gives it back (J4).
  await jobs.getByRole("button", { name: /^I'm using/ }).first().click();
  await expect(jobs.getByText("Yours. The queue starts nothing.")).toBeVisible();
  await page.reload();
  await jobs.getByRole("button", { name: /^I'm done/ }).click();
  await expect(jobs.getByText("Yours. The queue starts nothing.")).toHaveCount(0);
  await expect(jobs.getByRole("button", { name: /^I'm done/ })).toHaveCount(0, { timeout: 15_000 });
});
