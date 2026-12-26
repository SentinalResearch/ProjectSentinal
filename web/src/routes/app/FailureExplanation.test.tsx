import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../data";
import type { LiveEvent } from "../../data/adapter";
import type { HistoryEntry, Session } from "../../data/types";
import { SessionFailure } from "./FailureExplanation";

afterEach(() => vi.restoreAllMocks());

const session: Session = { id: "rtx:1", machine: "rtx", name: "train", state: "IDLE", cwd: "~/work" };
const failed: HistoryEntry = {
  id: "rtx:9",
  ok: false,
  exitCode: 1,
  command: "python train.py --batch-size 64",
  duration: "4m 12s",
  machine: "rtx",
  cwd: "~/work",
  sessionId: "rtx:1",
  failure: {
    reason: "OUT_OF_GPU_MEMORY",
    source: "RULE",
    proof: "CUDA out of memory, see <a href='https://x.test'>here</a>",
    changed: [{ option: "--batch-size", now: "64", before: "32" }],
  },
};

function show(history: HistoryEntry[]) {
  vi.spyOn(dataAdapter, "getHistory").mockResolvedValue(history);
  return render(
    <MemoryRouter>
      <SessionFailure session={session} />
    </MemoryRouter>,
  );
}

describe("SessionFailure", () => {
  it("shows the reason, the program's own line as plain text, and what changed", async () => {
    show([failed]);
    expect(await screen.findByText("Out of GPU memory")).toBeInTheDocument();
    expect(screen.getByText(failed.failure!.proof!)).toBeInTheDocument();
    expect(screen.queryByRole("link")).toBeNull();
    expect(screen.getByText("Changed since it last worked: --batch-size 64 (was 32)")).toBeInTheDocument();
  });

  it("marks the local model's line as a guess, once it arrives", async () => {
    let send: (event: LiveEvent) => void = () => undefined;
    vi.spyOn(dataAdapter, "subscribe").mockImplementation((listener) => {
      send = listener;
      return () => undefined;
    });
    const unknown: HistoryEntry = { ...failed, exitCode: 4, failure: { reason: "UNKNOWN", source: "RULE" } };
    show([unknown]);
    expect(await screen.findByText("Exit 4. The output does not say why.")).toBeInTheDocument();

    const proof = "quota reached, <b>push refused</b>";
    vi.spyOn(dataAdapter, "getHistory").mockResolvedValue([
      { ...unknown, failure: { reason: "UNKNOWN", source: "MODEL", proof } },
    ]);
    act(() => send({ type: "COMMAND_UPDATED", sessionId: "rtx:2", command: undefined }));
    expect(screen.queryByText(proof)).toBeNull();
    act(() => send({ type: "COMMAND_UPDATED", sessionId: "rtx:1", command: undefined }));
    expect(await screen.findByText("Sentinal thinks this line shows why")).toBeInTheDocument();
    expect(screen.getByText(proof)).toBeInTheDocument();
    expect(screen.getByText("Exit 4")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Open with/ })).toBeNull();
    expect(screen.getByRole("group", { name: "Was this right?" })).toBeInTheDocument();
  });

  it("types the Command with the old value and never presses Enter", async () => {
    const create = vi.spyOn(dataAdapter, "createSession").mockResolvedValue({ ...session, id: "rtx:2" });
    const send = vi.spyOn(dataAdapter, "sendInput").mockResolvedValue();
    show([failed]);
    fireEvent.click(await screen.findByRole("button", { name: "Open with --batch-size 32" }));
    await waitFor(() => expect(send).toHaveBeenCalledWith("rtx:2", "python train.py --batch-size 32"));
    expect(send).toHaveBeenCalledTimes(1);
    expect(create).toHaveBeenCalledWith(expect.objectContaining({ machineId: "rtx", cwd: "~/work" }));
  });

  it("saves an answer only when pressed", async () => {
    const rate = vi.spyOn(dataAdapter, "rateFailure").mockRejectedValueOnce(new Error("offline")).mockResolvedValue();
    show([failed]);
    const no = await screen.findByRole("button", { name: "No" });
    expect(rate).not.toHaveBeenCalled();
    fireEvent.click(no);
    expect(await screen.findByRole("alert")).toHaveTextContent("offline");
    fireEvent.click(screen.getByRole("button", { name: "No" }));
    expect(await screen.findByText("Saved on that Machine only.")).toBeInTheDocument();
    expect(rate).toHaveBeenLastCalledWith("rtx:9", false);
  });

  it("shows nothing once a newer Command runs or worked", async () => {
    const { container } = show([{ ...failed, id: "rtx:10", ok: null, failure: undefined }, failed]);
    await waitFor(() => expect(dataAdapter.getHistory).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });
});
