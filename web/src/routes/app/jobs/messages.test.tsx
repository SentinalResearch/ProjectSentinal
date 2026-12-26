import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { minutesOf } from "../../../data/jobMessages";
import { nextMorning } from "../../../data/jobQueue";
import { EMPTY_DRAFT, limitsText, specOf, type QueueView } from "../../../data/jobs";
import type { JobMessages } from "../../../protocol/JobMessages";
import { resetViewport, setViewport } from "../../../test-viewport";
import { renderAt } from "../phone/harness";
import { SettingsPage } from "../SettingsPage";
import { JobsPage } from "./JobsPage";

const USUAL: JobMessages = { evening: 1260, morning: 480, remind_after: 120 };

function show(messages: JobMessages | null, reach = true, path = "/app/settings/notifications") {
  const queue: QueueView = { list: null, hands_off: false, notes: [], in_use: null, use_settings: null, messages, messages_reach: reach };
  const lists = [{ machineId: "rtx", jobs: [], queue }];
  vi.spyOn(dataAdapter, "getJobs").mockResolvedValue(lists);
  const change = vi.spyOn(dataAdapter, "changeJobs").mockResolvedValue(lists[0]);
  renderAt(path, [{ path: "jobs", element: <JobsPage /> }, { path: "settings/:tab", element: <SettingsPage /> }]);
  return change;
}

describe.each([1440, 390])("messages at %d px", (width) => {
  beforeEach(() => setViewport(width));
  afterEach(() => {
    resetViewport();
    vi.restoreAllMocks();
  });

  const group = async () => within(await screen.findByRole("group", { name: "Messages from RTX-PC" }, { timeout: 5000 }));

  it("shows the times and changes one at a time", async () => {
    const change = show(USUAL);
    const user = userEvent.setup();
    const line = await group();
    expect(screen.queryByText(/Nothing can be sent yet/)).not.toBeInTheDocument();
    expect(line.getByLabelText("Evening")).toHaveValue("21:00");
    await user.click(line.getByRole("switch", { name: "In the evening" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "SET_JOB_MESSAGES", messages: { ...USUAL, evening: null } });
    await waitFor(() => expect(line.getByRole("switch", { name: "In the evening" })).toBeEnabled());

    await user.clear(line.getByLabelText("Morning"));
    await user.type(line.getByLabelText("Morning"), "07:30");
    await user.tab();
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "SET_JOB_MESSAGES", messages: { ...USUAL, morning: 450 } });
    const sent = change.mock.calls.length;

    await user.clear(line.getByLabelText("Remind me after, in hours"));
    await user.type(line.getByLabelText("Remind me after, in hours"), "x{Enter}");
    expect(line.getByRole("alert")).toHaveTextContent("Write the hours as a number");
    expect(change).toHaveBeenCalledTimes(sent);
    await user.clear(line.getByLabelText("Remind me after, in hours"));
    await user.type(line.getByLabelText("Remind me after, in hours"), "1.5{Enter}");
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "SET_JOB_MESSAGES", messages: { ...USUAL, remind_after: 90 } });
  });

  it("turns a message on at its usual time", async () => {
    const change = show({ evening: null, morning: null, remind_after: null });
    const line = await group();
    expect(line.queryByLabelText("Evening")).not.toBeInTheDocument();
    await userEvent.setup().click(line.getByRole("switch", { name: "In the evening" }));
    expect(change).toHaveBeenLastCalledWith("rtx", { type: "SET_JOB_MESSAGES", messages: { evening: 1260, morning: null, remind_after: null } });
  });

  it("says when nothing can be sent", async () => {
    show(USUAL, false);
    expect(await screen.findByText(/Nothing can be sent yet/, {}, { timeout: 5000 })).toBeInTheDocument();
  });

  it("is silent on an older Machine, and its jobs cannot ask first", async () => {
    show(null, true, "/app/jobs");
    await userEvent.setup().click(await screen.findByRole("button", { name: "Add a job" }, { timeout: 5000 }));
    expect(screen.queryByRole("checkbox", { name: /^Ask me first/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: /^Messages from/ })).not.toBeInTheDocument();
  });
});

it("reads and writes the times", () => {
  expect(["21:00", "8:05", "24:00", "8:60", ""].map(minutesOf)).toEqual([1260, 485, null, null, null]);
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
