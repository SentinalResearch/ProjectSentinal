import Foundation
import Testing
@testable import SentinalKit

@Suite struct AuthContractTests {
    @Test func signInAndFailureFixturesDecode() throws {
        let session = try JSONDecoder().decode(AuthSession.self, from: Data(contentsOf: Fixture.dir.appendingPathComponent("auth_session.json")))
        #expect(session.token == "f1c17b3e9f40c215")
        #expect(session.expiresAt == 1_790_086_400_000)

        let failure = try JSONDecoder().decode(AuthFailure.self, from: Data(contentsOf: Fixture.dir.appendingPathComponent("auth_failure.json")))
        #expect(failure.error == .locked(until: 1_790_000_300_000))

        let status = try JSONDecoder().decode(AuthStatus.self, from: Data(contentsOf: Fixture.dir.appendingPathComponent("auth_status.json")))
        #expect(status.setupRequired)
    }

    @Test func theLoginBodyIsThePasswordOnly() throws {
        let body = try JSONSerialization.jsonObject(with: JSONEncoder().encode(AuthLoginRequest(password: "pw"))) as? [String: String]
        let expected = try Fixture.json("auth_login_request.json").keys.sorted()
        #expect(body.map { Array($0.keys).sorted() } == expected)
    }

    @Test func aWrongPasswordSaysHowManyTriesAreLeft() {
        let failure = AuthFailure(code: "INVALID_PASSWORD", message: "", attemptsRemaining: 4, retryAt: nil)
        #expect(failure.error == .wrongPassword(attemptsRemaining: 4))
        #expect(failure.error.errorDescription == "Incorrect password. 4 attempts left before a lock.")
    }
}

@Suite struct LiveTests {
    @Test func liveFixturesDecode() throws {
        let fixture = try Fixture.json("projection.json")
        let delta = try Fixture.decode(ControlProjectionMessage.self, from: try #require(fixture["control_delta"]))
        #expect(delta == .delta(machineId: "01M40Q6XWORKER", fromRevision: 992, toRevision: 995, changes: []))
        let required = try Fixture.decode(ControlProjectionMessage.self, from: try #require(fixture["snapshot_required"]))
        #expect(required == .snapshotRequired(currentRevision: 1210))
    }

    @Test func aDeltaInOrderUpdatesTheSnapshot() {
        var snapshot = Demo.snapshot
        snapshot.viewRevision = 10
        var npm = snapshot.machines[1].sessions[0]
        npm.state = .running
        let message = ControlProjectionMessage.delta(machineId: "mac-mini", fromRevision: 10, toRevision: 13, changes: [
            .sessionUpsert(npm),
            .sessionTombstone(sessionId: 11),
            .eventAppend(ProjectedEventSummary(id: 500, sessionId: 9, at: 1, facts: .waiting)),
        ])
        #expect(snapshot.apply(message) == .applied)
        #expect(snapshot.viewRevision == 13)
        #expect(snapshot.machines[1].sessions.first { $0.id == 7 }?.state == .running)
        #expect(!snapshot.machines[1].sessions.contains { $0.id == 11 })
        #expect(snapshot.machines[1].events.last?.id == 500)
    }

    @Test func anOldDeltaIsIgnoredAndAGapAsksForASnapshot() {
        var snapshot = Demo.snapshot
        snapshot.viewRevision = 10
        #expect(snapshot.apply(.delta(machineId: "mac-mini", fromRevision: 8, toRevision: 9, changes: [])) == .applied)
        #expect(snapshot.apply(.delta(machineId: "mac-mini", fromRevision: 11, toRevision: 12, changes: [])) == .needsSnapshot)
        #expect(snapshot.apply(.delta(machineId: "nowhere", fromRevision: 10, toRevision: 12, changes: [])) == .needsSnapshot)
        #expect(snapshot.apply(.snapshotRequired(currentRevision: 40)) == .needsSnapshot)
        #expect(snapshot.viewRevision == 10)
    }

    @Test func theOpenQuestionIsTheLatestWaitingEventOfAWaitingSession() {
        var snapshot = Demo.snapshot
        snapshot.machines[1].events = [
            ProjectedEventSummary(id: 40, sessionId: 7, at: 1, facts: .waiting),
            ProjectedEventSummary(id: 44, sessionId: 7, at: 2, facts: .waiting),
            ProjectedEventSummary(id: 45, sessionId: 7, at: 3, facts: .checkpoint),
            ProjectedEventSummary(id: 46, sessionId: 11, at: 4, facts: .waiting), // zsh is idle, so no open question
        ]
        #expect(OpenQuestions.events(in: snapshot) == [SessionKey(machineId: "mac-mini", sessionId: 7): 44])
    }

    @Test func eventsAreBoundedPerMachine() {
        var snapshot = Demo.snapshot
        snapshot.viewRevision = 1
        let changes = (1...100).map { ProjectionChange.eventAppend(ProjectedEventSummary(id: UInt64($0), sessionId: 7, at: Int64($0), facts: .checkpoint)) }
        _ = snapshot.apply(.delta(machineId: "mac-mini", fromRevision: 1, toRevision: 2, changes: changes))
        #expect(snapshot.machines[1].events.count == ControlProjectionSnapshot.eventLimit)
        #expect(snapshot.machines[1].events.last?.id == 100)
    }
}

@Suite struct SessionSocketTests {
    @Test func getEventsMatchesTheClientRequestFixture() throws {
        let fixtures = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("client_requests.json"))) as? [[String: Any]])
        let expected = try #require(fixtures.first { ($0["payload"] as? [String: Any])?["type"] as? String == "GET_EVENTS" })
        let ours = try JSONSerialization.jsonObject(with: Data(ClientRequest.getEvents(sessionId: 128, after: 3, limit: 100).envelope().utf8))
        #expect(NSDictionary(dictionary: try #require(ours as? [String: Any])) == NSDictionary(dictionary: expected))
    }

    @Test func eventsRepliesDecodeIncludingTheWaitingPrompt() throws {
        let messages = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("daemon_messages.json"))) as? [Any])
        let events = try #require(messages.first { (($0 as? [String: Any])?["payload"] as? [String: Any])?["type"] as? String == "EVENTS" })
        let text = String(decoding: try JSONSerialization.data(withJSONObject: events), as: UTF8.self)
        guard case let .events(list) = try DaemonMessage.decode(text) else { Issue.record("not EVENTS"); return }
        #expect(list.first?.kind == "PROGRESS_UPDATED")

        let waiting = #"{"version":1,"payload":{"type":"EVENTS","events":[{"id":7,"session_id":129,"command_id":null,"at":1790000820000,"kind":{"type":"WAITING_FOR_INPUT","prompt":"Continue? [y/N]"}}]}}"#
        #expect(try DaemonMessage.decode(waiting) == .events([try JSONDecoder().decode(WatcherEvent.self, from: Data(#"{"id":7,"session_id":129,"at":1790000820000,"kind":{"type":"WAITING_FOR_INPUT","prompt":"Continue? [y/N]"}}"#.utf8))]))
    }

    @Test func aDifferentProtocolVersionIsRefused() {
        #expect(throws: SentinalError.unsupportedVersion(2)) { try DaemonMessage.decode(#"{"version":2,"payload":{"type":"EVENTS","events":[]}}"#) }
    }

    @Test func terminalFramesCarryABigEndianSessionId() {
        let frame = TerminalFrame.encode(sessionId: 0x0102, bytes: Array("y\r".utf8))
        #expect(Array(frame) == [0, 0, 0, 0, 0, 0, 1, 2, 0x79, 0x0d])
        #expect(Array(TerminalFrame.encode(sessionId: 7, bytes: TerminalFrame.interrupt)) == [0, 0, 0, 0, 0, 0, 0, 7, 3])
    }
}

@Suite struct ControlAddressTests {
    @Test func tailnetAddressesAreAccepted() throws {
        #expect(try ControlAddress.parse("mac-mini.tail1a2b.ts.net").absoluteString == "https://mac-mini.tail1a2b.ts.net")
        #expect(try ControlAddress.parse("https://mac-mini.tail1a2b.ts.net/app/overview?x=1").absoluteString == "https://mac-mini.tail1a2b.ts.net")
        #expect(try ControlAddress.parse("https://100.101.2.3:8443").absoluteString == "https://100.101.2.3:8443")
    }

    @Test func otherAddressesAreRefusedWithAReason() {
        #expect(throws: SentinalError.badControlURL("http://mac-mini.tail1a2b.ts.net", reason: "it must use https")) {
            try ControlAddress.parse("http://mac-mini.tail1a2b.ts.net")
        }
        #expect(throws: SentinalError.self) { try ControlAddress.parse("https://example.com") }
        #expect(throws: SentinalError.self) { try ControlAddress.parse("https://192.168.1.20") }
        #expect(throws: SentinalError.self) { try ControlAddress.parse("https://100.128.0.1") }
        #expect(throws: SentinalError.self) { try ControlAddress.parse("https://owner:pw@mac-mini.tail1a2b.ts.net") }
        #expect(throws: SentinalError.self) { try ControlAddress.parse("http://127.0.0.1:7461") }
    }

    @Test func loopbackOnlyWhenAllowed() throws {
        #expect(try ControlAddress.parse("http://127.0.0.1:7461", allowLoopback: true).absoluteString == "http://127.0.0.1:7461")
    }
}
