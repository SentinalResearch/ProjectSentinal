import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { messagesText, minutesOf } from "../../../data/jobMessages";
import { nextMorning } from "../../../data/jobQueue";
import { EMPTY_DRAFT, limitsText, specOf, type QueueView } from "../../../data/jobs";
import type { JobMessages } from "../../../protocol/JobMessages";
import { resetViewport, setViewport } from "../../../test-viewport";
import { renderAt } from "../phone/harness";
import { JobsPage } from "./JobsPage";

const USUAL: JobMessages = { evening: 1260, morning: 480, remind_after: 120 };

function show(messages: JobMessages | null, reach = true) {
  const queue: QueueView = { list: null, hands_off: false, notes: [], in_use: null, use_settings: null, messages, messages_reach: reach };
  const lists = [{ machineId: "rtx", jobs: [], queue }];
  vi.spyOn(dataAdapter, "getJobs").mockResolvedValue(lists);
  const change = vi.spyOn(dataAdapter, "changeJobs").mockResolvedValue(lists[0]);
  renderAt("/app/jobs", [{ path: "jobs", element: <JobsPage /> }]);
  return change;
}

describe.each([1440, 390])("messages at %d px", (width) => {
  beforeEach(() => setViewport(width));
  afterEach(() => {
    resetViewport();
    vi.restoreAllMocks();
  });

  it("shows the times and changes them", async () => {
    const change = show(USUAL);
    const user = userEvent.setup();
    const line = within(await screen.findByRole("group", { name: /^Messages from/ }, { timeout: 5000 }));
    expect(line.getByText('Writes to you at 21:00 and 08:00, and 2 h after you forget "I\'m done".')).toBeInTheDocument();
    expect(line.queryByText(/Nothing can be sent yet/)).not.toBeInTheDocument();
    await user.click(line.getByRole("button", { name: /^Change messages/ }));
    const form = within(screen.getByRole("form", { name: /^Messages from/ }));
    await user.click(form.getByRole("checkbox", { name: /In the evening/ }));
    expect(form.queryByLabelText("Evening")).not.toBeInTheDocument();
    await user.clear(form.getByLabelText("Morning"));
    await user.type(form.getByLabelText("Morning"), "07:30");
    await user.clear(form.getByLabelText(/^Remind me after/));
    await user.type(form.getByLabelText(/^Remind me after/), "x");
    await user.click(form.getByRole("button", { name: "Save" }));
    expect(form.getByRole("alert")).toHaveTextContent("Write the hours as a number");
    expect(change).not.toHaveBeenCalled();
    await user.clear(form.getByLabelText(/^Remind me after/));
    await user.type(form.getByLabelText(/^Remind me after/), "1.5");
    await user.click(form.getByRole("button", { name: "Save" }));
    expect(change).toHaveBeenLastCalledWith("rtx", {
      type: "SET_JOB_MESSAGES",
      messages: { evening: null, morning: 450, remind_after: 90 },
    });
    await waitFor(() => expect(screen.queryByRole("form", { name: /^Messages from/ })).not.toBeInTheDocument());
  });

  it("says when nothing can be sent, and is silent on an older Machine", async () => {
    show(USUAL, false);
    expect(await screen.findByText(/Nothing can be sent yet/, {}, { timeout: 5000 })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Turn on notifications" })).toHaveAttribute("href", "/app/settings/notifications");
  });

  it("offers neither messages nor asking first on an older Machine", async () => {
    show(null);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Add a job" }, { timeout: 5000 }));
    expect(screen.queryByRole("checkbox", { name: /^Ask me first/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: /^Messages from/ })).not.toBeInTheDocument();
  });
});

it("reads and writes the times", () => {
  expect(["21:00", "8:05", "24:00", "8:60", ""].map(minutesOf)).toEqual([1260, 485, null, null, null]);
  expect(messagesText({ evening: null, morning: null, remind_after: null })).toBe("Writes to you only when a job has a question.");
  expect(messagesText({ evening: null, morning: 480, remind_after: null })).toBe("Writes to you at 08:00.");
  const at = new Date(nextMorning(new Date(2026, 11, 26, 22, 0).getTime(), 450));
  expect([at.getDate(), at.getHours(), at.getMinutes()]).toEqual([27, 7, 30]);
});

it("does not try a Job again that asks first", () => {
  const draft = { ...EMPTY_DRAFT, command: "train", cwd: "~/work", limit: "12h", ask: true };
  const made = specOf(draft);
  expect(made).toMatchObject({ spec: { ask_first: true } });
  expect("spec" in made && limitsText(made.spec)).toBe("Asks you after 12h.");
  expect(specOf({ ...draft, retries: "2" })).toHaveProperty("problem");
  expect(specOf({ ...draft, ask: false })).not.toHaveProperty("spec.ask_first");
});
