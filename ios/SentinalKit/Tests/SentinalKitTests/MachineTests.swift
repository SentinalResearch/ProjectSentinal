import Foundation
import Testing
@testable import SentinalKit

@Suite struct MachineTests {
    func requests() throws -> [[String: Any]] {
        try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("client_requests.json"))) as? [[String: Any]])
    }

    func json(_ request: ClientRequest) throws -> [String: Any] {
        try #require(try JSONSerialization.jsonObject(with: Data(request.envelope().utf8)) as? [String: Any])
    }

    @Test func listSessionsAndKillMatchTheFixtures() throws {
        let fixtures = try requests()
        let list = try #require(fixtures.first { ($0["payload"] as? [String: Any])?["type"] as? String == "LIST_SESSIONS" })
        #expect(NSDictionary(dictionary: try json(.listSessions)) == NSDictionary(dictionary: list))
        let kill = try #require(fixtures.first { ($0["payload"] as? [String: Any])?["type"] as? String == "KILL" })
        #expect(NSDictionary(dictionary: try json(.kill(sessionId: 128))) == NSDictionary(dictionary: kill))
    }

    @Test func aNewTerminalIsTheOwnersShellFromTheApp() throws {
        let payload = try #require(try json(.createSession(cwd: "~/web", title: nil, cols: 54, rows: 19))["payload"] as? [String: Any])
        #expect(payload["type"] as? String == "CREATE_SESSION")
        #expect(payload["origin"] as? String == "UI")
        #expect(payload["shell"] is NSNull && payload["command"] is NSNull && payload["title"] is NSNull)
        #expect(payload["cwd"] as? String == "~/web")
        // Same keys as the fixture's CREATE_SESSION (sandbox is optional and left out).
        let fixture = try #require(try requests().first { ($0["payload"] as? [String: Any])?["type"] as? String == "CREATE_SESSION" })
        #expect(Set(payload.keys) == Set((fixture["payload"] as? [String: Any] ?? [:]).keys))
    }

    @Test func aMachinesOwnSessionListDecodes() throws {
        let session = try JSONDecoder().decode(MachineSession.self, from: Data(contentsOf: Fixture.dir.appendingPathComponent("session.json")))
        #expect(session.id == 128 && session.machineId == "rtx-pc" && session.state == .running && session.capture == .full)
        let projected = session.projected
        #expect(projected.title == "Qwen Training" && projected.capabilities.canSendInput && projected.origin == "WATCH")

        let messages = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("daemon_messages.json"))) as? [Any])
        let sessions = try #require(messages.first { (($0 as? [String: Any])?["payload"] as? [String: Any])?["type"] as? String == "SESSIONS" })
        #expect(try DaemonMessage.decode(String(decoding: JSONSerialization.data(withJSONObject: sessions), as: UTF8.self)) == .sessions([]))
        let updated = try #require(messages.first { (($0 as? [String: Any])?["payload"] as? [String: Any])?["type"] as? String == "SESSION_UPDATED" })
        guard case let .sessionUpdated(one) = try DaemonMessage.decode(String(decoding: JSONSerialization.data(withJSONObject: updated), as: UTF8.self)) else {
            Issue.record("not SESSION_UPDATED"); return
        }
        #expect(one.id == 128)
    }

    @Test func machineMetricsCarryMemoryAndGpu() throws {
        let delta = try #require(try Fixture.json("projection.json")["delta"] as? [String: Any])
        let changes = try #require(delta["changes"] as? [[String: Any]])
        let metrics = try Fixture.decode(ProjectedMetrics.self, from: try #require(changes[2]["metrics"]))
        #expect(metrics.ramUsedBytes == 4_294_967_296 && metrics.ramTotalBytes == nil)
        #expect(metrics.vramUsedBytes == 21_400_000_000)
    }

    @Test func aMachineWithoutAProjectionIsAskedDirectly() throws {
        let raw = try #require(try Fixture.json("projection.json")["control_snapshot"])
        var machine = try #require(try Fixture.decode(ControlProjectionSnapshot.self, from: raw).machines.first)
        #expect(machine.projectionAvailable && !machine.needsDirectSessionList)
        machine.projectionAvailable = false
        #expect(machine.needsDirectSessionList)
        machine.projectionAvailable = true
        machine.omittedSessions = 12
        #expect(machine.needsDirectSessionList)
    }
}
