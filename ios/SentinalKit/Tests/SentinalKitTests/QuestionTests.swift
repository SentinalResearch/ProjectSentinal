// Stale-safe answers, the question read and iPhone push, against the Rust protocol fixtures.

import Foundation
import Testing
@testable import SentinalKit

@Suite struct QuestionTests {
    private func fixtureArray(_ name: String) throws -> [[String: Any]] {
        let data = try Data(contentsOf: Fixture.dir.appendingPathComponent(name))
        return try #require(JSONSerialization.jsonObject(with: data) as? [[String: Any]])
    }

    private func object(_ text: String) throws -> NSDictionary {
        try #require(JSONSerialization.jsonObject(with: Data(text.utf8)) as? NSDictionary)
    }

    @Test func aLineAnswerIsTheFixturesAnswerPrompt() throws {
        let fixture = try #require(try fixtureArray("client_requests.json").first {
            ($0["payload"] as? [String: Any])?["text"] != nil
        })
        let sent = try ClientRequest.answerLine(sessionId: 128, eventId: 813, text: "y", submit: true).envelope()
        #expect(try object(sent) == fixture as NSDictionary)
    }

    @Test func anErrorKeepsItsCode() throws {
        let messages = try fixtureArray("daemon_messages.json")
        let coded = try #require(messages.first { ($0["payload"] as? [String: Any])?["code"] != nil })
        let text = String(decoding: try JSONSerialization.data(withJSONObject: coded), as: UTF8.self)
        guard case let .error(_, code) = try DaemonMessage.decode(text) else { Issue.record("not an ERROR"); return }
        #expect(code == "PROMPT_CHANGED")
        #expect(SentinalError.answerRefusal(code) == .promptChanged)
        #expect(SentinalError.answerRefusal(nil) == nil)
        let plain = #"{"version":1,"payload":{"type":"ERROR","message":"unknown session #999"}}"#
        #expect(try DaemonMessage.decode(plain) == .error("unknown session #999", code: nil))
    }

    @Test func bothKindsOfQuestionDecode() throws {
        let fixture = try Fixture.json("session_prompts.json")
        let line = try Fixture.decode(SessionPrompt.self, from: try #require(fixture["line"]))
        #expect(line.eventId == 412 && line.kind == .line && line.prompt == "ok? [y/N]" && line.options.isEmpty)
        let menu = try Fixture.decode(SessionPrompt.self, from: try #require(fixture["menu"]))
        #expect(menu.kind == .menu && menu.options.map(\.label) == ["Yes", "No"])
    }

    @Test func theDeviceTokenIsSentAsLowercaseHex() throws {
        let fixture = try #require(try Fixture.json("native_push.json")["apns_device_request"] as? [String: Any])
        let hex = try #require(fixture["device_token"] as? String)
        var bytes = Data()
        var index = hex.startIndex
        while index < hex.endIndex {
            let next = hex.index(index, offsetBy: 2)
            bytes.append(try #require(UInt8(hex[index..<next], radix: 16)))
            index = next
        }
        let request = ApnsDeviceRequest(deviceLabel: try #require(fixture["device_label"] as? String), deviceToken: bytes)
        let body = try JSONSerialization.jsonObject(with: JSONEncoder().encode(request)) as? NSDictionary
        #expect(body == fixture as NSDictionary)
    }

    @Test func aDeviceLabelFitsTheControlsLimit() {
        let long = ApnsDeviceRequest(deviceLabel: String(repeating: "x", count: 80) + "\u{1b}", deviceToken: Data([1]))
        #expect(long.deviceLabel.unicodeScalars.count == 48)
        #expect(ApnsDeviceRequest(deviceLabel: "  \u{7} ", deviceToken: Data()).deviceLabel == "iPhone")
    }

    @Test func aPushRouteIsReadFromThePayload() {
        let payload: [AnyHashable: Any] = [
            "aps": ["category": "SENTINAL_WAITING"],
            "route": ["machine_id": "01M40Q7C0PT4YARGC581HX2Z1V", "session_id": 128, "event_id": 412],
        ]
        #expect(PushRoute(userInfo: payload) == PushRoute(machineId: "01M40Q7C0PT4YARGC581HX2Z1V", sessionId: 128, eventId: 412))
        #expect(PushRoute(userInfo: ["route": ["machine_id": "", "session_id": 1, "event_id": 2]]) == nil)
        #expect(PushRoute(userInfo: ["route": ["machine_id": "m", "session_id": -1, "event_id": 2]]) == nil)
        #expect(PushRoute(userInfo: [:]) == nil)
    }
}
