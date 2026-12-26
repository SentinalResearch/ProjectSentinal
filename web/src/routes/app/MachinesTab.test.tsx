import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PairingCodeStatus } from "../../protocol/PairingCodeStatus";
import type { RegistryMachine } from "../../protocol/RegistryMachine";
import { MachinesTab } from "./MachinesTab";

const CODE = "7KQ4M-2XZ9C";

const registry = vi.hoisted(() => ({
  list: vi.fn(),
  createCode: vi.fn(),
  codeStatus: vi.fn(),
  cancelCode: vi.fn(),
  rename: vi.fn(),
  revoke: vi.fn(),
  remove: vi.fn(),
}));

const insights = vi.hoisted(() => ({ details: vi.fn(), metrics: vi.fn() }));
const health = vi.hoisted(() => ({ summary: vi.fn(), incidents: vi.fn() }));

vi.mock("../../data", async () => {
  const { RegistryError } = await vi.importActual<typeof import("../../data/adapter")>("../../data/adapter");
  return { isMockData: false, dataAdapter: { registry, machineInsights: insights, health }, RegistryError };
});

const live = vi.hoisted(() => ({
  machines: [] as { id: string; name: string; os: string; hardware: string; status: string; freshness?: string; syncedAt?: number }[],
}));

vi.mock("../../data/LiveDataContext", () => ({
  useLiveData: () => ({ machines: live.machines, sessions: [], terminals: [], loading: false }),
}));

function machine(overrides: Partial<RegistryMachine>): RegistryMachine {
  return {
    machine_id: "01J9Z3K8V6Q2T7M4X5C0RNB8DA",
    display_name: "RTX PC",
    role: "WORKER",
    status: "ONLINE",
    last_seen: Date.now(),
    endpoint: { address: "100.64.1.10", port: 7420, dns_name: null },
    os: "LINUX",
    daemon_version: "0.0.1",
    capabilities: ["SESSIONS"],
    credential: { link_id: "lk_1", created_at: 1, expires_at: Date.now() + 86_400_000, last_used_at: null },
    ...overrides,
  };
}

const control = machine({
  machine_id: "01J9Y0CTRL0000000000000000",
  display_name: "Mac mini",
  role: "CONTROL",
  endpoint: null,
  credential: null,
});
const workerA = machine({});
const workerB = machine({ machine_id: "01J9Z6BBBBBBBBBBBBBBBBBBBB" });

function status(state: PairingCodeStatus["state"], machine_id: string | null = null): PairingCodeStatus {
  return { code_id: "pc_1", state, expires_at: Date.now() + 600_000, machine_id };
}

beforeEach(() => {
  live.machines = [{ id: "local", name: "Development Mac", os: "macOS", hardware: "Apple Silicon", status: "ONLINE" }];
  for (const mock of Object.values(registry)) mock.mockReset();
  insights.details.mockReset().mockRejectedValue(new Error("older"));
  insights.metrics.mockReset().mockRejectedValue(new Error("older"));
  health.summary.mockReset().mockRejectedValue(new Error("older"));
  health.incidents.mockReset().mockRejectedValue(new Error("older"));
  registry.list.mockResolvedValue([control, workerA, workerB]);
  registry.createCode.mockResolvedValue({
    code_id: "pc_1",
    code: CODE,
    expires_at: Date.now() + 600_000,
    connect_command: "sentinal connect https://sentinal-control.example.ts.net",
  });
  registry.codeStatus.mockResolvedValue(status("WAITING"));
  registry.cancelCode.mockResolvedValue(undefined);
});

afterEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});

/** The Machines to pick from, in their order. */
const machineRows = () => screen.findAllByRole("radio", { name: /(Control|Worker)/ });
const row = (radio: HTMLElement) => within(radio.closest("label")!);
const tab = () => render(<MemoryRouter><MachinesTab pollMs={10} /></MemoryRouter>);


describe("MachinesTab (control registry)", () => {
  it("lists the registry and tells duplicate display names apart by ID", async () => {
    tab();

    const rows = await machineRows();
    expect(rows).toHaveLength(3);
    expect(row(rows[0]).getByText("Mac mini")).toBeInTheDocument();
    expect(row(rows[0]).getByText("Control, Linux")).toBeInTheDocument();
    expect(row(rows[1]).getByText("Worker, Linux, 01J9Z3")).toBeInTheDocument();
    expect(row(rows[2]).getByText("Worker, Linux, 01J9Z6")).toBeInTheDocument();
    expect(row(rows[1]).getByText("Online")).toBeInTheDocument();
    // The control is shown first, and cannot be removed here.
    expect(rows[0]).toBeChecked();
    expect(screen.getByRole("region", { name: "Mac mini" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Revoke…" })).not.toBeInTheDocument();
  });

  it("says a worker whose updates are late is online and delayed", async () => {
    live.machines = [{
      id: workerA.machine_id, name: "RTX PC", os: "Linux", hardware: "", status: "ONLINE",
      freshness: "STALE", syncedAt: Date.now() - 14_400,
    }];
    tab();

    const rows = await machineRows();
    expect(row(rows[1]).getByText("Online · updated 14 s ago")).toBeInTheDocument();
    expect(row(rows[2]).getByText("Online")).toBeInTheDocument();
  });

  it("explains when the daemon is not a control Machine", async () => {
    const { RegistryError } = await import("../../data/adapter");
    registry.list.mockRejectedValue(new RegistryError("NOT_CONTROL", "this daemon is not a control Machine"));

    tab();

    expect(await screen.findByText(/is not a control Machine/)).toBeInTheDocument();
    expect(screen.getByText("Development Mac")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Add a Machine" })).not.toBeInTheDocument();
  });

  it("Add a Machine shows the code, a code-free command, and reaches Connected", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    tab();
    await machineRows();

    await user.click(screen.getByRole("button", { name: "Add a Machine" }));

    const dialog = await screen.findByRole("dialog", { name: "Add Machine" });
    expect(within(dialog).getByText(CODE)).toBeInTheDocument();
    expect(within(dialog).getByText(/Expires in \d\d:\d\d/)).toBeInTheDocument();
    const command = within(dialog).getByText("sentinal connect https://sentinal-control.example.ts.net");
    expect(command.textContent).not.toContain(CODE);
    await user.click(within(dialog).getByRole("button", { name: "Copy command" }));
    expect(writeText).toHaveBeenCalledWith("sentinal connect https://sentinal-control.example.ts.net");
    await user.click(within(dialog).getByRole("button", { name: "Copy code" }));
    expect(writeText).toHaveBeenLastCalledWith(CODE);
    // Both buttons confirm independently; the code button no longer says "Copy code".
    expect(within(dialog).queryByRole("button", { name: "Copy code" })).not.toBeInTheDocument();
    expect(within(dialog).getAllByRole("button", { name: "Copied to clipboard" })).toHaveLength(2);
    expect(within(dialog).getAllByRole("status").some((status) => status.textContent === "Copied to clipboard")).toBe(true);

    registry.codeStatus.mockResolvedValue(status("CONNECTED", workerB.machine_id));
    expect(await within(dialog).findByText(/Connected/)).toBeInTheDocument();
    expect(within(dialog).getByText(workerB.machine_id)).toBeInTheDocument();
    expect(within(dialog).queryByText(CODE)).not.toBeInTheDocument();
    await waitFor(() => expect(registry.list.mock.calls.length).toBeGreaterThan(1));

    expect(JSON.stringify({ ...localStorage })).not.toContain(CODE);
    expect(JSON.stringify({ ...sessionStorage })).not.toContain(CODE);
    expect(window.location.href).not.toContain(CODE);
  });

  it("cancelling the dialog cancels the outstanding code", async () => {
    const user = userEvent.setup();
    tab();
    await machineRows();
    await user.click(screen.getByRole("button", { name: "Add a Machine" }));
    await screen.findByText(CODE);

    await user.click(screen.getByRole("button", { name: "Cancel" }));

    expect(registry.cancelCode).toHaveBeenCalledWith("pc_1");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("an expired code offers a fresh one", async () => {
    registry.codeStatus.mockResolvedValue(status("EXPIRED"));
    const user = userEvent.setup();
    tab();
    await machineRows();
    await user.click(screen.getByRole("button", { name: "Add a Machine" }));

    expect(await screen.findByText(/This code expired/)).toBeInTheDocument();
    expect(screen.queryByText(CODE)).not.toBeInTheDocument();
    registry.codeStatus.mockResolvedValue(status("WAITING"));
    await user.click(screen.getByRole("button", { name: "Create a new code" }));
    expect(registry.createCode).toHaveBeenCalledTimes(2);
  });

  it("a refused code request shows the reason and can be retried", async () => {
    const { RegistryError } = await import("../../data/adapter");
    registry.createCode.mockRejectedValueOnce(new RegistryError("RATE_LIMITED", "too many pairing codes"));
    const user = userEvent.setup();
    tab();
    await machineRows();
    await user.click(screen.getByRole("button", { name: "Add a Machine" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("too many pairing codes");
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText(CODE)).toBeInTheDocument();
  });

  it("shows the chosen Machine in full: how busy it is, who is on its GPU, and how it is reached", async () => {
    const GIB = 1024 ** 3;
    insights.metrics.mockResolvedValue([{ at: 1, cpuPct: 31.4, ramPct: 52 }]);
    insights.details.mockResolvedValue({
      hostname: "rtx", osVersion: "Debian 13", daemonVersion: "0.0.1", startedAt: Date.now() - 7_200_000, bind: "", processes: [], pauseChecks: [],
      gpus: [{ index: 0, usedBytes: 12 * GIB, totalBytes: 16 * GIB, holders: [{ pid: 7, command: "python train.py", memBytes: 11 * GIB }] }],
    });
    health.summary.mockResolvedValue({ machines: [{ machine_id: workerA.machine_id, stats: [{ metric: "LINK_RTT_MS", stat: { count: 3, p50: 9, p95: 12, max: 12 } }] }] });
    health.incidents.mockResolvedValue({ incidents: [{ machine_id: workerA.machine_id, kind: "RELAYED", detail: "fra", started_at: 1, ended_at: null }] });
    const user = userEvent.setup();
    tab();
    await user.click((await machineRows())[1]);

    const about = within(await screen.findByRole("region", { name: "RTX PC" }));
    expect(await about.findByRole("img", { name: "Processor: 31 % used" })).toBeInTheDocument();
    expect(about.getByRole("img", { name: "Memory: 52 % used" })).toBeInTheDocument();
    expect(about.getByRole("img", { name: "GPU memory: 75 % used" })).toBeInTheDocument();
    expect(about.getByText("Worker. Up 2h 0m.")).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "On the GPU" })).getByText("python train.py")).toBeInTheDocument();
    const connection = within(screen.getByRole("region", { name: "Connection" }));
    expect(await connection.findByText("9 ms")).toBeInTheDocument();
    expect(connection.getByText("Relayed · fra")).toBeInTheDocument();
    expect(connection.getByText("100.64.1.10:7420")).toBeInTheDocument();
  });

  it("says so when a worker is not on the control's release", async () => {
    registry.list.mockResolvedValue([{ ...control, daemon_version: "2.16.0" }, { ...workerA, daemon_version: "2.15.0" }]);
    tab();
    expect(row((await machineRows())[1]).getByText("2.15.0, the control has 2.16.0")).toBeInTheDocument();
  });

  it("renaming allows duplicate names and shows validation errors", async () => {
    const { RegistryError } = await import("../../data/adapter");
    registry.rename.mockResolvedValueOnce({ ...workerA, display_name: "Mac mini" });
    const user = userEvent.setup();
    tab();
    await user.click((await machineRows())[1]);

    await user.click(screen.getByRole("button", { name: "Rename" }));
    const input = screen.getByRole("textbox", { name: "Display name" });
    await user.clear(input);
    await user.type(input, "Mac mini");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(registry.rename).toHaveBeenCalledWith(workerA.machine_id, "Mac mini");

    registry.rename.mockRejectedValueOnce(new RegistryError("INVALID_REQUEST", "display_name must not be empty"));
    await user.click((await machineRows())[2]);
    await user.click(screen.getByRole("button", { name: "Rename" }));
    await user.clear(screen.getByRole("textbox", { name: "Display name" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("must not be empty");
  });

  it("revoking one Machine needs confirmation and leaves the other online", async () => {
    registry.revoke.mockResolvedValue(undefined);
    const user = userEvent.setup();
    tab();
    await user.click((await machineRows())[1]);

    await user.click(screen.getByRole("button", { name: "Revoke…" }));
    expect(screen.getByRole("dialog")).toHaveTextContent("Revoke RTX PC?");
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(registry.revoke).not.toHaveBeenCalled();
    registry.list.mockResolvedValue([control, { ...workerA, status: "REVOKED", credential: null, endpoint: null }, workerB]);
    await user.click(screen.getByRole("button", { name: "Revoke…" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Revoke" }));

    expect(registry.revoke).toHaveBeenCalledWith(workerA.machine_id);
    await waitFor(async () => expect(row((await machineRows())[1]).getByText("Revoked")).toBeInTheDocument());
    expect(row((await machineRows())[2]).getByText("Online")).toBeInTheDocument();
  });

  it("deletes only a revoked Machine, after a confirmation", async () => {
    registry.list.mockResolvedValue([control, { ...workerA, status: "REVOKED", credential: null, endpoint: null }, workerB]);
    registry.remove.mockResolvedValue(undefined);
    const user = userEvent.setup();
    tab();
    const rows = await machineRows();
    for (const other of [rows[0], rows[2]]) {
      await user.click(other);
      expect(screen.queryByRole("button", { name: "Delete…" })).not.toBeInTheDocument();
    }
    await user.click(rows[1]);
    expect(screen.queryByRole("button", { name: "Revoke…" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Delete…" }));
    const dialog = within(screen.getByRole("dialog"));
    expect(dialog.getByText("Delete RTX PC?")).toBeInTheDocument();
    expect(registry.remove).not.toHaveBeenCalled();
    registry.list.mockResolvedValue([control, workerB]);
    await user.click(dialog.getByRole("button", { name: "Delete" }));

    expect(registry.remove).toHaveBeenCalledWith(workerA.machine_id);
    expect(registry.revoke).not.toHaveBeenCalled();
    await waitFor(async () => expect(await machineRows()).toHaveLength(2));
  });

  it("reload shows the registry the control persisted", async () => {
    const first = tab();
    await machineRows();
    first.unmount();
    registry.list.mockResolvedValue([control, { ...workerA, display_name: "Renamed" }]);
    await act(async () => {
      tab();
    });
    expect(await screen.findByRole("radio", { name: /Renamed/ })).toBeInTheDocument();
  });
});
