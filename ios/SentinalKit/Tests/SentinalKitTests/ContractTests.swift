// Contract tests: the Swift wire types decode the same JSON fixtures the Rust
// protocol tests use, read in place from crates/protocol/tests/fixtures.
// If a fixture changes on purpose, these fail too, so the app follows.

import Foundation
import Testing
@testable import SentinalKit

enum Fixture {
    static let dir = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("crates/protocol/tests/fixtures")

    static func json(_ name: String) throws -> [String: Any] {
        let data = try Data(contentsOf: dir.appendingPathComponent(name))
        return try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    static func decode<T: Decodable>(_ type: T.Type, from object: Any) throws -> T {
        try JSONDecoder().decode(type, from: JSONSerialization.data(withJSONObject: object))
    }
}

@Suite struct ContractTests {
    @Test func controlSnapshotDecodes() throws {
        let fixture = try Fixture.json("projection.json")
        let snapshot = try Fixture.decode(ControlProjectionSnapshot.self, from: try #require(fixture["control_snapshot"]))
        #expect(snapshot.schemaVersion == 1)
        #expect(snapshot.viewRevision == 992)
        #expect(snapshot.machines.count == 1)
        let machine = try #require(snapshot.machines.first)
        #expect(machine.displayName == "MacBook")
        #expect(machine.registryStatus == .online)
        #expect(machine.freshness == .stale)
    }

    @Test func projectedSessionEventAndMetricsDecodeFromADelta() throws {
        let delta = try #require(try Fixture.json("projection.json")["delta"] as? [String: Any])
        let changes = try #require(delta["changes"] as? [[String: Any]])

        let session = try Fixture.decode(ProjectedSession.self, from: try #require(changes[0]["session"]))
        #expect(session.id == 128)
        #expect(session.title == "Qwen Training")
        #expect(session.state == .running)
        #expect(session.capture == .full)
        #expect(session.capabilities.canSendInput)
        #expect(session.health?.progress == 68)

        let event = try Fixture.decode(ProjectedEventSummary.self, from: try #require(changes[1]["event"]))
        #expect(event.sessionId == 128)
        #expect(event.facts == .progress(current: 68, total: 100, unit: "EPOCH"))

        let metrics = try Fixture.decode(ProjectedMetrics.self, from: try #require(changes[2]["metrics"]))
        #expect(metrics.scope == "SESSION")
        #expect(metrics.gpuPercent == 96)
    }

    @Test func everyProjectedSessionInTheFixturesDecodes() throws {
        let fixture = try Fixture.json("projection.json")
        var found = 0
        func walk(_ value: Any) throws {
            if let object = value as? [String: Any] {
                if let session = object["session"] as? [String: Any], session["capabilities"] != nil {
                    _ = try Fixture.decode(ProjectedSession.self, from: session); found += 1
                }
                if let sessions = object["sessions"] as? [[String: Any]] {
                    for session in sessions { _ = try Fixture.decode(ProjectedSession.self, from: session); found += 1 }
                }
                for child in object.values { try walk(child) }
            } else if let array = value as? [Any] {
                for child in array { try walk(child) }
            }
        }
        try walk(fixture)
        #expect(found > 0)
    }

    @Test func anUnknownStateIsKeptNotRejected() throws {
        let state = try JSONDecoder().decode(SessionState.self, from: Data(#""PAUSED""#.utf8))
        #expect(state == .unknown("PAUSED"))
        #expect(String(decoding: try JSONEncoder().encode(state), as: UTF8.self) == #""PAUSED""#)
    }

    @Test func anUnknownEventCategoryIsKept() throws {
        let facts = try JSONDecoder().decode(ProjectedEventFacts.self, from: Data(#"{"category":"SERVER_STARTED","port":8000}"#.utf8))
        #expect(facts == .other(category: "SERVER_STARTED"))
    }

    @Test func statesRoundTripInScreamingSnakeCase() throws {
        for wire in ["CREATED", "IDLE", "RUNNING", "WAITING", "STALLED", "COMPLETED", "FAILED", "INTERRUPTED", "DISCONNECTED"] {
            let state = SessionState(wire: wire)
            #expect(state.wire == wire)
            #expect(state != .unknown(wire))
        }
        #expect(CaptureLevel(wire: "PROCESS_LOG") == .processLog)
        #expect(ProjectionFreshness(wire: "AUTH_EXPIRED") == .authExpired)
    }
}
