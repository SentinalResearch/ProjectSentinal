import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { dataAdapter } from "../../../data";
import { LiveDataProvider } from "../../../data/LiveDataContext";
import { OlderMachineError } from "../../../data/localModel";
import { resetLocalModels } from "../../../data/mock/localModel";
import { resetSimulation } from "../../../data/mock/simulation";
import { ModelTab } from "./ModelTab";
import { CASES, KNOWN_MODELS } from "./modelFacts";

const [FAST, FIRST] = KNOWN_MODELS;

function show() {
  render(<MemoryRouter><LiveDataProvider><ModelTab /></LiveDataProvider></MemoryRouter>);
}
const theSwitch = () => screen.findByRole("switch", { name: "Local model" }, { timeout: 5000 });
async function turnOn(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await theSwitch());
  await waitFor(async () => expect(await theSwitch()).toBeChecked());
}

describe("ModelTab", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetSimulation();
    resetLocalModels();
  });

  it("turns on with the best file and engine the Machine has", async () => {
    const ask = vi.spyOn(dataAdapter, "localModel");
    show();
    expect(await theSwitch()).not.toBeChecked();
    expect(screen.queryByRole("radiogroup", { name: "Model" })).not.toBeInTheDocument();
    await turnOn(userEvent.setup());
    expect(ask).toHaveBeenCalledWith("rtx", { type: "SET_LOCAL_MODEL", choice: { model: FAST.id, engine: "SENTINAL" } });
    expect(screen.getByRole("radio", { name: /fast file/ })).toBeChecked();
    expect(screen.getByRole("radio", { name: /FunctionGemma/ })).toBeDisabled();
  });

  it("offers only what is on the Machine, and never a place to type a path", async () => {
    const now = await dataAdapter.localModel("rtx");
    vi.spyOn(dataAdapter, "localModel").mockResolvedValue({ ...now, on: true, model: FIRST.id, engine: "LLAMA_SERVER", engines: ["LLAMA_SERVER"], models: now.models.slice(1) });
    show();
    expect(await screen.findByRole("radio", { name: /fast file.*Not on this Machine/ }, { timeout: 5000 })).toBeDisabled();
    expect(screen.getByRole("radio", { name: /^Sentinal engine/ })).toBeDisabled();
    expect(screen.getByRole("radio", { name: /^llama-server/ })).toBeChecked();
    expect(screen.getAllByRole("textbox")).toHaveLength(1);
  });

  it("asks every case, marks the line, and keeps the results of each model to compare", async () => {
    const ask = vi.spyOn(dataAdapter, "localModel");
    const user = userEvent.setup();
    show();
    await turnOn(user);
    await user.click(screen.getByRole("button", { name: "Run all" }));
    const results = await screen.findByRole("table", { name: "Results" }, { timeout: 5000 });
    expect(within(results).getByRole("row", { name: /fast file, Sentinal engine 4 of 5 0.10 s/ })).toBeInTheDocument();
    const asked = ask.mock.calls.flatMap(([, change]) => (change?.type === "TRY_LOCAL_MODEL" ? [change] : []));
    expect(asked.map(({ command, lines }) => [command, lines])).toEqual(CASES.map(({ command, lines }) => [command, lines]));
    const port = within(screen.getByRole("listitem", { name: "python3 port.py" }));
    expect(port.getByText("OSError: [Errno 48] Address already in use").tagName).toBe("MARK");
    expect(screen.getByText(/Wrong: it pointed at line 2\. Right answer: the output does not say why\./)).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: /first file/ }));
    await waitFor(() => expect(screen.getByRole("radio", { name: /first file/ })).toBeChecked());
    await waitFor(() => expect(screen.getByRole("button", { name: "Run all" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Run all" }));
    await waitFor(() => expect(within(screen.getByRole("table", { name: "Results" })).getAllByRole("row")).toHaveLength(3), { timeout: 5000 });
  });

  it("asks about your own output", async () => {
    const user = userEvent.setup();
    show();
    await turnOn(user);
    const own = within(screen.getByRole("form", { name: "Your own" }));
    expect(own.getByRole("button", { name: "Ask the model" })).toBeDisabled();
    await user.type(own.getByRole("textbox"), "building{Enter}quota reached");
    await user.click(own.getByRole("button", { name: "Ask the model" }));
    expect(await own.findByText("It points at line 2.")).toBeInTheDocument();
  });

  it("says why when the Machine refuses, is older, or has nothing to run", async () => {
    const spy = vi.spyOn(dataAdapter, "localModel").mockRejectedValue(new OlderMachineError());
    const { unmount } = render(<MemoryRouter><LiveDataProvider><ModelTab /></LiveDataProvider></MemoryRouter>);
    expect(await screen.findByRole("alert", {}, { timeout: 5000 })).toHaveTextContent("runs an older Sentinal");
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();
    unmount();
    spy.mockResolvedValue({ on: false, model: null, engine: null, running: false, waiting: 0, problem: null, models: [], engines: [], tries: [], test: null, results: [] });
    show();
    expect(await theSwitch()).toBeDisabled();
    expect(screen.getByText(/No model file is on RTX-PC/)).toHaveTextContent("sentinal think on");
  });
});
