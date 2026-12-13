// History search, hiding on the Machine, and the agent line, against the Rust protocol shapes.

import Foundation
import Testing
@testable import SentinalKit

@Suite struct SearchTests {
    private func object(_ text: String) throws -> NSDictionary {
        try #require(JSONSerialization.jsonObject(with: Data(text.utf8)) as? NSDictionary)
    }

    private func fixtureRequest(_ type: String) throws -> NSDictionary {
        let data = try Data(contentsOf: Fixture.dir.appendingPathComponent("client_requests.json"))
        let all = try #require(JSONSerialization.jsonObject(with: data) as? [[String: Any]])
        return try #require(all.first { ($0["payload"] as? [String: Any])?["type"] as? String == type }) as NSDictionary
    }

    @Test func hideAndRestoreAreTheFixtures() throws {
        #expect(try object(ClientRequest.dismiss(sessionId: 128).envelope()) == fixtureRequest("DISMISS_SESSION"))
        #expect(try object(ClientRequest.restore(sessionId: 128).envelope()) == fixtureRequest("RESTORE_SESSION"))
    }

    @Test func recentCommandsAskForTheWholeMachine() throws {
        let sent = try object(ClientRequest.recentCommands(limit: 60).envelope())
        let payload = try #require(sent["payload"] as? [String: Any])
        #expect(payload["type"] as? String == "GET_HISTORY")
        #expect(payload["session_id"] is NSNull)
        #expect(payload["limit"] as? Int == 60)
    }

    @Test func aSearchIsTheShapeTheDaemonReads() throws {
        // crates/protocol/tests/search.rs parses this shape.
        let sent = try object(ClientRequest.search(query: "oom", scopes: [.commands, .events], outcome: .failed, limit: 20).envelope())
        let expected = try object(#"{"version":1,"payload":{"type":"SEARCH","query":"oom","scopes":["COMMANDS","EVENTS"],"filters":{"since":null,"outcome":"FAILED"},"limit":20}}"#)
        #expect(sent == expected)
        let all = try object(ClientRequest.search(query: "py", scopes: [], outcome: nil, limit: 5).envelope())
        let filters = try #require((all["payload"] as? [String: Any])?["filters"] as? [String: Any])
        #expect(filters["outcome"] is NSNull)
    }

    @Test func hitsBecomeHistoryLines() throws {
        let text = """
        {"version":1,"payload":{"type":"SEARCH_RESULTS","hits":[
          {"kind":"COMMANDS","title":"python train.py","detail":"exit 1 · ~/ml","target":{"type":"COMMAND","session_id":3,"command_id":9},"at":5,"score":95.0},
          {"kind":"EVENTS","title":"Error","detail":"CUDA out of memory","target":{"type":"EVENT","session_id":3,"event_id":4},"at":6,"score":40.0},
          {"kind":"SESSIONS","title":"train","detail":"failed","target":{"type":"SESSION","session_id":3},"at":null,"score":60.0},
          {"kind":"RECIPES","title":"deploy","detail":"","target":{"type":"RECIPE","recipe_id":"deploy"},"at":null,"score":80.0}
        ]}}
        """
        guard case let .searchResults(hits) = try DaemonMessage.decode(text) else { Issue.record("not SEARCH_RESULTS"); return }
        #expect(hits.count == 4)
        let items = hits.compactMap { HistoryItem(machineId: "gpu", hit: $0) }
        #expect(items.count == 3)                              // a Recipe is not a phone line
        let command = items[0]
        #expect(command.kind == .command && command.result == .failed(1) && command.context == "~/ml")
        #expect(command.key == SessionKey(machineId: "gpu", sessionId: 3))
        #expect(items[1].kind == .event && items[2].kind == .terminal)
        #expect(Set(items.map(\.id)).count == 3)
    }

    @Test func commandResultsReadTheDetail() {
        #expect(HistoryItem.result(detail: "exit 0 · ~") == .ok)
        #expect(HistoryItem.result(detail: "exit 137 · /srv") == .failed(137))
        #expect(HistoryItem.result(detail: "running · ~") == .running)
        #expect(HistoryItem.result(detail: "finished · ~") == .unknown)
    }

    @Test func recentAndRankedMerge() {
        func command(_ id: UInt64, at: Timestamp, exit: Int32?) -> RecordedCommand {
            RecordedCommand(id: id, sessionId: 1, text: "c\(id)", cwd: "~", startedAt: at, finishedAt: exit == nil ? nil : at + 1, exitCode: exit)
        }
        let a = [command(1, at: 10, exit: 0), command(2, at: 30, exit: 2)].map { HistoryItem(machineId: "a", command: $0) }
        let b = [command(1, at: 20, exit: nil)].map { HistoryItem(machineId: "b", command: $0) }
        let recent = HistoryResults.recent([a, b])
        #expect(recent.map(\.title) == ["c2", "c1", "c1"])
        #expect(recent.map(\.machineId) == ["a", "b", "a"])
        #expect(recent.filter(HistoryFilter.failed.keeps).map(\.title) == ["c2"])
        #expect(recent.filter(HistoryFilter.running.keeps).map(\.machineId) == ["b"])
        #expect(HistoryResults.recent([a, b], limit: 1).count == 1)
    }

    @Test func anAgentSaysHowFarAlongItIs() throws {
        let session = try JSONDecoder().decode(MachineSession.self, from: Data(contentsOf: Fixture.dir.appendingPathComponent("session_agent_state_progress.json")))
        let projected = session.projected
        #expect(projected.agentState?.step == 3 && projected.agentState?.steps == 8)
        #expect(AgentLine.text(projected) == "Agent · working · step 3 of 8 · migrate tests · about 15 m left")
        #expect(!AgentLine.needsYou(projected))

        var blocked = projected
        blocked.codingAgent = CodingAgentSummary(agent: "CLAUDE", working: false)
        blocked.agentState = AgentReportedState(status: "BLOCKED", detail: "needs approval for cargo test", reportedAt: 1)
        #expect(AgentLine.text(blocked) == "Claude · blocked · needs approval for cargo test")
        #expect(AgentLine.needsYou(blocked))

        var detected = projected
        detected.agentState = nil
        detected.codingAgent = CodingAgentSummary(agent: "CODEX", working: true, toolUses: 4)
        #expect(AgentLine.text(detected) == "Codex · working · 4 tool calls")
        detected.codingAgent = nil
        #expect(AgentLine.text(detected) == nil)
    }

    @Test func durationsAreShort() {
        #expect(AgentLine.duration(45) == "45 s")
        #expect(AgentLine.duration(720) == "12 m")
        #expect(AgentLine.duration(7500) == "2 h 5 m")
        #expect(AgentLine.duration(7200) == "2 h")
    }
}
