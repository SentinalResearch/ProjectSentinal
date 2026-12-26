import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AgentInfo } from "../../protocol/AgentInfo";
import { mayText } from "./agentLevels";
import { AgentsTab } from "./AgentsTab";

const calls = vi.hoisted(() => ({
  list: vi.fn(),
  create: vi.fn(),
  revoke: vi.fn(),
  activity: vi.fn(),
}));

vi.mock("../../data", () => ({
  dataAdapter: { agents: calls },
}));

const CLAUDE: AgentInfo = { id: "agt_3f9c1a2b4d5e6f70", name: "claude", level: "OBSERVE", created_at: Date.now() - 86_400_000 };
const TOKEN = `sat_agt_00aa11bb22cc33dd_${"f".repeat(64)}`;

beforeEach(() => {
  vi.clearAllMocks();
  calls.list.mockResolvedValue([CLAUDE]);
  calls.revoke.mockResolvedValue(undefined);
  calls.activity.mockResolvedValue({ agent: CLAUDE, via: "via claude (level 0)", total_calls: 0, calls: [] });
});

const agent = (name: RegExp) => screen.findByRole("radio", { name });

describe("AgentsTab", () => {
  it("lists agents with their level and never a key", async () => {
    render(<AgentsTab />);
    const claude = (await agent(/claude/)).closest("label")!;
    expect(claude).toHaveTextContent("Look");
    expect(claude).toHaveTextContent("never used");
    expect(document.body.textContent).not.toMatch(/sat_/);
  });

  it("says what the chosen agent may do, and what no agent may", async () => {
    calls.list.mockResolvedValue([CLAUDE, { ...CLAUDE, id: "agt_2", name: "codex", level: "SUGGEST" }]);
    render(<AgentsTab />);
    await userEvent.setup().click(await agent(/codex/));
    const about = within(screen.getByRole("region", { name: "codex" }));
    const answers = about.getAllByRole("row").slice(1).map((row) => within(row).getAllByRole("cell").at(-1)!.textContent);
    expect(answers).toEqual(["Yes", "Yes", "Yes", "Yes", "Never", "Never"]);
    expect(mayText({ what: "", level: "ANNOTATE" }, "OBSERVE")).toBe("No");
  });

  it("offers levels 0 to 2 only", async () => {
    render(<AgentsTab />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Add an agent" }));
    const levels = within(screen.getByRole("radiogroup", { name: "Level" })).getAllByRole("radio");
    expect(levels.map((level) => level.closest("label")!.textContent)).toEqual([
      expect.stringMatching(/^Look/), expect.stringMatching(/^Add notes/), expect.stringMatching(/^Suggest/),
    ]);
  });

  it("shows a new key once with the MCP command, then forgets it", async () => {
    const user = userEvent.setup();
    calls.create.mockResolvedValue({ agent: { ...CLAUDE, id: "agt_00aa11bb22cc33dd", name: "codex" }, token: TOKEN });
    render(<AgentsTab />);
    await user.click(await screen.findByRole("button", { name: "Add an agent" }));
    await user.type(screen.getByLabelText("Name"), "codex");
    await user.click(screen.getByRole("radio", { name: /^Suggest/ }));
    await user.click(screen.getByRole("button", { name: "Create key" }));

    expect(calls.create).toHaveBeenCalledWith("codex", "SUGGEST");
    const reveal = await screen.findByRole("region", { name: "New agent key" });
    expect(within(reveal).getByText(TOKEN)).toBeInTheDocument();
    expect(within(reveal).getByText(/sentinal mcp --control/)).toBeInTheDocument();
    expect(within(reveal).getByText(/shown only now/i)).toBeInTheDocument();

    await user.click(within(reveal).getByRole("button", { name: "I've saved it" }));
    expect(screen.queryByText(TOKEN)).not.toBeInTheDocument();
    expect(calls.list).toHaveBeenCalledTimes(2);
  });

  it("checks the name before asking the control", async () => {
    const user = userEvent.setup();
    render(<AgentsTab />);
    await user.click(await screen.findByRole("button", { name: "Add an agent" }));
    await user.type(screen.getByLabelText("Name"), "rm -rf");
    await user.click(screen.getByRole("button", { name: "Create key" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/letters, digits/);
    expect(calls.create).not.toHaveBeenCalled();
  });

  it("takes a key away only after confirming", async () => {
    const user = userEvent.setup();
    render(<AgentsTab />);
    const take = await screen.findByRole("button", { name: "Take its key away…" });
    await user.click(take);
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(calls.revoke).not.toHaveBeenCalled();
    await user.click(take);
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Take it away" }));
    await waitFor(() => expect(calls.revoke).toHaveBeenCalledWith(CLAUDE.id));
  });

  it("explains when this Machine is not the control", async () => {
    calls.list.mockRejectedValue(Object.assign(new Error("this daemon is not a control Machine"), { code: "NOT_CONTROL" }));
    render(<AgentsTab />);
    expect(await screen.findByText(/only on the control Machine/i)).toBeInTheDocument();
  });

  it("shows what an agent did, and what it was refused (6.0)", async () => {
    calls.activity.mockResolvedValue({
      agent: CLAUDE,
      via: "via claude (level 0)",
      total_calls: 3,
      calls: [
        { at: Date.now() - 4 * 60_000, tool: "snapshot", outcome: "ALLOWED" },
        { at: Date.now() - 60 * 60_000, tool: "propose_events", outcome: "DENIED" },
      ],
    });
    render(<AgentsTab />);
    const did = within(await screen.findByRole("region", { name: "What it did" }));
    expect(await did.findByText("3 calls since the control started.")).toBeInTheDocument();
    expect(calls.activity).toHaveBeenCalledWith(CLAUDE.id);
    expect(did.getAllByRole("row").slice(1).map((row) => within(row).getAllByRole("cell").map((cell) => cell.textContent))).toEqual([
      ["4 min ago", "snapshot", "Allowed"],
      ["1 h ago", "propose_events", "Refused: its level is Look"],
    ]);
  });
});
