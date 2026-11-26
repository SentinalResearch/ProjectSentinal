import Foundation
import Testing

@testable import SentinalKit

/// One of the daemon's contract fixtures (`crates/protocol/tests/fixtures/`),
/// copied into the test bundle through the `Fixtures` symlink.
private func fixture(_ name: String) throws -> [Any] {
    let url = try #require(Bundle.module.url(forResource: "Fixtures/\(name)", withExtension: nil))
    let data = try Data(contentsOf: url)
    return try #require(JSONSerialization.jsonObject(with: data) as? [Any])
}

@Test func everyDaemonMessageFixtureDecodes() throws {
    var types: [String] = []
    for frame in try fixture("daemon_messages.json") {
        let data = try JSONSerialization.data(withJSONObject: frame)
        let message = try DaemonMessage.decodeFrame(data)
        switch message {
        case .sessionUpdated(let session):
            #expect(session.id == 128)
            #expect(session.title == "Qwen Training")
            #expect(session.state == .running)
            #expect(session.processStartedAt == 1_790_000_000_000)
            types.append("SESSION_UPDATED")
        case .events(let events):
            #expect(events.first?.kind == .progressUpdated(Progress(current: 37, total: 100, unit: "epoch")))
            types.append("EVENTS")
        case .sessionsDeleted(let ids):
            #expect(ids == [129, 128])
            types.append("SESSIONS_DELETED")
        case .error(let message):
            #expect(message == "unknown session #999")
            types.append("ERROR")
        case .machine(let machine):
            #expect(machine.name == "RTX-PC")
            types.append("MACHINE")
        default:
            continue
        }
    }
    #expect(Set(types).isSuperset(of: ["SESSION_UPDATED", "EVENTS", "SESSIONS_DELETED", "ERROR", "MACHINE"]))
}

@Test func requestsMatchTheClientFixtures() throws {
    let fixtures = try fixture("client_requests.json").map { frame in
        String(decoding: try JSONSerialization.data(withJSONObject: frame, options: [.sortedKeys]), as: UTF8.self)
    }
    #expect(fixtures.contains(try ClientRequest.listSessions.frame()))
    #expect(fixtures.contains(try ClientRequest.getMachine.frame()))
    #expect(try ClientRequest.getEvents(limit: 5).frame()
        == #"{"payload":{"after":null,"limit":5,"session_id":null,"type":"GET_EVENTS"},"version":1}"#)
}

@Test func newerDaemonValuesDoNotBreakDecoding() throws {
    let json = #"""
    {"version":1,"payload":{"type":"SESSION_UPDATED","session":{
      "id":7,"machine_id":"m","title":null,"cwd":"/tmp","state":"HIBERNATING",
      "created_at":1,"updated_at":2,"group":"layout-tests/gemma/job-1",
      "estimate":{"basis":"VIBES","confidence":"HIGH","left_secs":240,"brand_new":true},
      "health":{"progress":40,"overall":"SPARKLY","activity":"GOOD","errors":0,"evidence":[]}
    }}}
    """#
    guard case .sessionUpdated(let session) = try DaemonMessage.decodeFrame(Data(json.utf8)) else {
        Issue.record("expected SESSION_UPDATED")
        return
    }
    #expect(session.state == .unknown)
    #expect(session.estimate?.basis == .unknown)
    #expect(session.estimate?.leftSecs == 240)
    #expect(session.health?.overall == .unknown)
    #expect(session.group == "layout-tests/gemma/job-1")
}

@Test func unknownMessageTypesAreKept() throws {
    let frame = #"{"version":1,"payload":{"type":"SOMETHING_NEW","x":1}}"#
    guard case .other(let type) = try DaemonMessage.decodeFrame(Data(frame.utf8)) else {
        Issue.record("expected .other")
        return
    }
    #expect(type == "SOMETHING_NEW")
}

@Test func addressesAreNormalized() throws {
    #expect(try DaemonAuth.normalizedURL("127.0.0.1:7420").absoluteString == "http://127.0.0.1:7420")
    #expect(try DaemonAuth.normalizedURL(" https://box.ts.net/app?x=1 ").absoluteString == "https://box.ts.net")
    #expect(throws: AuthError.self) { try DaemonAuth.normalizedURL("") }
    #expect(throws: AuthError.self) { try DaemonAuth.normalizedURL("ftp://box") }
    let credential = DaemonCredential(baseURL: try DaemonAuth.normalizedURL("https://box.ts.net"), token: "t")
    #expect(credential.webSocketURL.absoluteString == "wss://box.ts.net/api/v1/ws")
}
