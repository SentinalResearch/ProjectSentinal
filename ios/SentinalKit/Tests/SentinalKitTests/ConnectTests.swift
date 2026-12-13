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

    @Test func aDeviceSignInAddsItsName() throws {
        let fixture = try Fixture.json("auth_login_device_request.json")
        let request = AuthLoginRequest(password: try #require(fixture["password"] as? String), deviceName: try #require(fixture["device_name"] as? String))
        let body = try JSONSerialization.jsonObject(with: JSONEncoder().encode(request)) as? [String: String]
        #expect(body == fixture as? [String: String])
        let plain = try JSONSerialization.jsonObject(with: JSONEncoder().encode(AuthLoginRequest(password: "pw"))) as? [String: String]
        #expect(plain == ["password": "pw"])
    }

    @Test func aDeviceNameAlwaysPassesTheControlsCheck() {
        #expect(DeviceName.make("  Sohith's iPhone \n") == "Sohith's iPhone")
        #expect(DeviceName.make("bad\u{1B}[31mname\u{7}") == "bad[31mname")
        #expect(DeviceName.make("   ", fallback: "iPad") == "iPad")
        #expect(DeviceName.make("\u{0}\u{1}") == "iPhone")
        let long = DeviceName.make(String(repeating: "é", count: 100))
        #expect(long.unicodeScalars.count == DeviceName.maxCharacters)
        let combining = DeviceName.make(String(repeating: "e\u{301}", count: 50))
        #expect(combining.unicodeScalars.count <= DeviceName.maxCharacters)
    }

    @Test func theSessionInfoGivesTheCurrentExpiry() throws {
        let info = try JSONDecoder().decode(AuthSessionInfo.self, from: Data(#"{"expires_at":1795184000000}"#.utf8))
        #expect(info.expiresAt == 1_795_184_000_000)
    }

    @Test func aWrongPasswordSaysHowManyTriesAreLeft() {
        let failure = AuthFailure(code: "INVALID_PASSWORD", message: "", attemptsRemaining: 4, retryAt: nil)
        #expect(failure.error == .wrongPassword(attemptsRemaining: 4))
        #expect(failure.error.errorDescription == "Incorrect password. 4 attempts left before a lock.")
        let other = AuthFailure(code: "SETUP_REQUIRED", message: "Finish setup on the host", attemptsRemaining: nil, retryAt: nil)
        #expect(other.error == .refused("Finish setup on the host"))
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
        #expect(try ControlAddress.parse("HTTPS://mac-mini.tail1a2b.ts.net").absoluteString == "https://mac-mini.tail1a2b.ts.net")
        #expect(throws: SentinalError.self) { try ControlAddress.parse("https://.ts.net") }
        #expect(throws: SentinalError.self) { try ControlAddress.parse("ftp://localhost:7461", allowLoopback: true) }
    }

    @Test func machinePathSegmentBlocksTraversal() {
        #expect(ControlClient.safePathSegment("..") == "_")
        #expect(ControlClient.safePathSegment(".") == "_")
        #expect(ControlClient.safePathSegment("../admin") == "_")
        #expect(ControlClient.safePathSegment("mac-mini") == "mac-mini")
    }
}

@Suite struct TerminalProtocolTests {
    func fixtureRequests() throws -> [[String: Any]] {
        try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("client_requests.json"))) as? [[String: Any]])
    }

    func same(_ request: ClientRequest, as fixture: [String: Any]) throws -> Bool {
        let ours = try #require(try JSONSerialization.jsonObject(with: Data(request.envelope().utf8)) as? [String: Any])
        return NSDictionary(dictionary: ours) == NSDictionary(dictionary: fixture)
    }

    @Test func attachViewerStateResizeAndDetachMatchTheFixtures() throws {
        let fixtures = try fixtureRequests()
        func find(_ type: String, _ match: ([String: Any]) -> Bool = { _ in true }) throws -> [String: Any] {
            try #require(fixtures.first { let p = $0["payload"] as? [String: Any]; return p?["type"] as? String == type && match(p ?? [:]) })
        }
        #expect(try same(.attach(sessionId: 128, history: true, cols: 132, rows: 40, mode: .interactive), as: find("ATTACH") { $0["mode"] as? String == "INTERACTIVE" }))
        #expect(try same(.viewerState(sessionId: 128, cols: 132, rows: 40, active: true), as: find("VIEWER_STATE")))
        #expect(try same(.resize(sessionId: 128, cols: 80, rows: 24), as: find("RESIZE")))
        #expect(try same(.detach(sessionId: 128), as: find("DETACH")))
    }

    @Test func sessionSizeDecodesFromTheFixture() throws {
        let messages = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("daemon_messages.json"))) as? [Any])
        let sizes = try messages.compactMap { message -> DaemonMessage? in
            guard ((payloadOf(message))?["type"] as? String) == "SESSION_SIZE" else { return nil }
            return try DaemonMessage.decode(String(decoding: JSONSerialization.data(withJSONObject: message), as: UTF8.self))
        }
        #expect(sizes == [.sessionSize(sessionId: 128, cols: 132, rows: 40, owner: true), .sessionSize(sessionId: 128, cols: 132, rows: 40, owner: false)])
    }

    func payloadOf(_ message: Any) -> [String: Any]? { (message as? [String: Any])?["payload"] as? [String: Any] }

    @Test func framesRoundTrip() throws {
        let decoded = try #require(TerminalFrame.decode(TerminalFrame.encode(sessionId: 300, bytes: [0x68, 0x69])))
        #expect(decoded.sessionId == 300)
        #expect(Array(decoded.bytes) == [0x68, 0x69])
        #expect(TerminalFrame.decode(Data([0, 1, 2])) == nil)
    }

    @Test func fullScreenProgramsAreNoticedEvenAcrossFrames() {
        var tracker = AlternateScreenTracker()
        func feed(_ text: String) -> Bool { tracker.feed(Array(text.utf8)) }
        let plain = feed("plain output\r\n")
        #expect(!plain)
        let enter = feed("\u{1b}[?1049h\u{1b}[H")
        #expect(enter && tracker.active)
        let more = feed("more")
        #expect(!more)
        let half = feed("bye\u{1b}[?10")          // split here …
        let rest = feed("49l")                      // … and finished here
        #expect(!half && rest && !tracker.active)
        let old = feed("\u{1b}[?47h")
        let cursor = feed("\u{1b}[?25l")           // hiding the cursor is not a screen switch
        #expect(old && !cursor && tracker.active)
    }

    @Test func keysAndControlLetters() {
        #expect(TerminalKey.up.bytes == [0x1b, 0x5b, 0x41])
        #expect(TerminalKey.escape.bytes == [0x1b])
        #expect(TerminalKey.control("c") == [0x03])
        #expect(TerminalKey.control("D") == [0x04])
        #expect(TerminalKey.control("1") == nil)
    }

    @Test func alternateScreenHandlesLongNumbersMultiParamsAndSanitizer() {
        var tracker = AlternateScreenTracker()
        // Long numeric parameter must not overflow Int.
        let overflowChanged = tracker.feed(Array("\u{1b}[?999999999999999999999999999h".utf8))
        #expect(!overflowChanged)
        #expect(!tracker.active)
        // Multi-parameter DECSET sequence.
        let entered = tracker.feed(Array("\u{1b}[?25;1049h".utf8))
        #expect(entered)
        #expect(tracker.active)
        let left = tracker.feed(Array("\u{1b}[?1049;25l".utf8))
        #expect(left)
        #expect(!tracker.active)
        // Sanitizer strips ESC/OSC/C1 controls from untrusted error text.
        #expect(TerminalText.sanitize("bad \u{1b}]52;c;YQ==\u{07}text\u{9b}31m") == "bad ]52;c;YQ==text31m")
    }

    @Test func scrollbackClearTrackerDetectsCsi3JAcrossFrames() {
        var tracker = ScrollbackClearTracker()
        let ed2 = tracker.feed(Array("\u{1b}[H\u{1b}[2J".utf8))
        #expect(!ed2)
        let privateEd3 = tracker.feed(Array("\u{1b}[?3J".utf8))
        #expect(!privateEd3)
        let part1 = tracker.feed(Array("ok\u{1b}[3".utf8))
        #expect(!part1)
        let part2 = tracker.feed(Array("J\u{1b}[H\u{1b}[2J".utf8))
        #expect(part2)
        let leadingZero = tracker.feed(Array("\u{1b}[03J".utf8))
        #expect(leadingZero)
        let longNumber = tracker.feed(Array("\u{1b}[3000000000000000000000J".utf8))
        #expect(!longNumber)
    }

    @Test func openQuestionsIncludesEventIdZero() {
        var snapshot = Demo.snapshot
        snapshot.machines[1].events = [
            ProjectedEventSummary(id: 0, sessionId: 7, at: 1, facts: .waiting),
        ]
        #expect(OpenQuestions.events(in: snapshot) == [SessionKey(machineId: "mac-mini", sessionId: 7): 0])
    }
}

@Suite struct DeviceListTests {
    @Test func theSignedInAppsDecode() throws {
        let fixture = try Fixture.json("device_sign_ins.json")
        let devices = try Fixture.decode([DeviceSignIn].self, from: try #require(fixture["devices"]))
        #expect(devices == [DeviceSignIn(id: "3f9a1c2b7d4e5f60", name: "Owner's iPhone", createdAt: 1790000000000,
                                         lastActiveAt: 1792592000000, expiresAt: 1795184000000)])
    }

    @Test func aLoginFindsItsOwnSignIn() {
        let mine = DeviceSignIn(id: "a", name: "iPhone", createdAt: 1, lastActiveAt: 1, expiresAt: 500)
        let other = DeviceSignIn(id: "b", name: "iPad", createdAt: 1, lastActiveAt: 1, expiresAt: 400)
        let session = AuthSession(token: "t", expiresAt: 500)
        #expect(DeviceSignIn.made(by: session, in: [other, mine]) == mine)
        #expect(DeviceSignIn.made(by: session, in: [other]) == nil)
        let twin = DeviceSignIn(id: "c", name: "iPhone", createdAt: 1, lastActiveAt: 1, expiresAt: 500)
        #expect(DeviceSignIn.made(by: session, in: [mine, twin]) == nil)
    }
}
