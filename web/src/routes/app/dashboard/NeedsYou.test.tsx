import { act, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";

import { dataAdapter } from "../../../data";
import type { Session } from "../../../data/types";
import { ANSWER_LOCK_MS, NeedsYou } from "./NeedsYou";

function asking(id: string, prompt = "Continue? [y/N]", extra: Partial<Session> = {}): Session {
  return { id, machine: "rtx", name: id, state: "WAITING", prompt, ...extra };
}

const page = (sessions: Session[]) => (
  <MemoryRouter>
    <NeedsYou sessions={sessions} machineName={() => "RTX-PC"} onInterrupt={() => undefined} />
  </MemoryRouter>
);
const yes = (name: string) => screen.getByRole("button", { name: `Answer y to ${name}` });
const pass = (ms: number) => act(() => void vi.advanceTimersByTime(ms));

describe("NeedsYou", () => {
  let send: MockInstance<typeof dataAdapter.sendInput>;
  beforeEach(() => {
    vi.useFakeTimers();
    send = vi.spyOn(dataAdapter, "sendInput").mockResolvedValue();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("a double tap answers once and never the question that slides into its place", () => {
    const view = render(page([asking("npm"), asking("deploy")]));
    fireEvent.click(yes("npm"));
    fireEvent.click(yes("npm"));
    expect(send).toHaveBeenCalledTimes(1);
    view.rerender(page([asking("deploy")]));
    fireEvent.click(yes("deploy"));
    expect(send).toHaveBeenCalledTimes(1);
    pass(ANSWER_LOCK_MS);
    fireEvent.click(yes("deploy"));
    expect(send).toHaveBeenLastCalledWith("deploy", "y\r");
  });

  it("holds the next question of the same Session too", () => {
    const view = render(page([asking("claude", "Build it? [y/n]")]));
    view.rerender(page([asking("claude", "Push it? [y/n]")]));
    fireEvent.click(yes("claude"));
    expect(send).not.toHaveBeenCalled();
    pass(ANSWER_LOCK_MS);
    fireEvent.click(yes("claude"));
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("answers at once what you chose yourself", () => {
    render(page([asking("npm"), asking("deploy")]));
    fireEvent.click(screen.getByRole("button", { name: /^deploy/ }));
    fireEvent.click(yes("deploy"));
    expect(send).toHaveBeenCalledWith("deploy", "y\r");
  });

  it("keeps the open one open when something more urgent arrives", () => {
    const view = render(page([asking("npm")]));
    view.rerender(page([asking("urgent"), asking("npm")]));
    expect(screen.getByRole("article")).toHaveAccessibleName("npm");
  });

  it("says when yes would delete files, and offers no key it cannot send", () => {
    const view = render(page([asking("clean", "Run rm -rf dist? [y/N]")]));
    expect(screen.getByRole("note")).toHaveTextContent("This deletes files.");
    view.rerender(page([asking("log", "Continue? [y/N]", { capture: "PROCESS_LOG" })]));
    expect(screen.queryByRole("button", { name: /^Answer/ })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open terminal →" })).toBeInTheDocument();
  });
});
