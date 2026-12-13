// Questions and iPhone push (4.N): the open question read over HTTP, line answers that name
// the question they answer, and the APNs device token the control sends notifications to.

import Foundation

/// The kind of question a Session is waiting on (`PromptKind`).
public enum PromptKind: String, Decodable, Sendable { case line = "LINE", menu = "MENU" }

/// The question a Session is waiting on now (`SessionPrompt`, from `GET …/sessions/{id}/prompt`).
/// `prompt` is untrusted program output, at most 2 KiB with control characters removed: show it as plain text.
public struct SessionPrompt: Decodable, Sendable, Equatable {
    public struct Option: Decodable, Sendable, Equatable { public let label: String }

    public let eventId: UInt64
    public let kind: PromptKind
    public let prompt: String?
    public let options: [Option]

    enum CodingKeys: String, CodingKey { case kind, prompt, options; case eventId = "event_id" }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        eventId = try c.decode(UInt64.self, forKey: .eventId)
        kind = try c.decode(PromptKind.self, forKey: .kind)
        prompt = try c.decodeIfPresent(String.self, forKey: .prompt)
        options = try c.decodeIfPresent([Option].self, forKey: .options) ?? []
    }
}

/// A body the daemon sends with a refused HTTP request: `{code, message}`.
struct HTTPFailure: Decodable { let code: String? }

extension SentinalError {
    /// The error for an ERROR's `code` (`RequestErrorCode`), when the app handles it apart.
    static func answerRefusal(_ code: String?) -> SentinalError? {
        switch code {
        case "PROMPT_CHANGED": .promptChanged
        case "NOT_WAITING": .notWaiting
        default: nil
        }
    }
}

extension ControlClient {
    /// The question a Session is waiting on, in one small request (no socket), or nil when none is open.
    /// Throws `.http(404, …)` for a Machine whose daemon predates the route, so the caller can ask over a socket.
    public func currentPrompt(machineId: String, controlMachineId: String?, sessionId: UInt64, token: String) async throws -> SessionPrompt? {
        let url = machineURL(base: base, machineId: machineId, controlMachineId: controlMachineId)
            .appending(component: "sessions").appending(component: String(sessionId)).appending(component: "prompt")
        var request = URLRequest(url: url)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let (data, response) = try await send(request)
        switch response.statusCode {
        case 200: return try JSONDecoder().decode(SessionPrompt.self, from: data)
        case 401: throw SentinalError.signedOut
        case 404:
            let code = (try? JSONDecoder().decode(HTTPFailure.self, from: data))?.code
            if code == "NOT_WAITING" || code == "UNKNOWN_SESSION" { return nil }
            throw SentinalError.http(404, path: url.path())
        default: throw SentinalError.http(response.statusCode, path: url.path())
        }
    }

    /// Answers the line question in Event `eventId` with `text` (and Enter). The daemon refuses with
    /// `.promptChanged`, typing nothing, once a newer question replaced it. A daemon from before
    /// stale-safe answers throws `.answerUnsupported`.
    public func answer(_ text: String, eventId: UInt64, sessionId: UInt64, machineId: String, controlMachineId: String?,
                       token: String, timeout: Duration = .seconds(8)) async throws {
        do {
            _ = try await request(.answerLine(sessionId: sessionId, eventId: eventId, text: text, submit: true),
                                  machineId: machineId, controlMachineId: controlMachineId, token: token, timeout: timeout) { message in
                if case let .sessionUpdated(session) = message, session.id == sessionId { return true }
                return nil
            }
        } catch let SentinalError.refused(reason) where reason.contains("missing field `option`") {
            throw AnswerUnsupported()
        }
    }

    /// Registers this iPhone's APNs device token with the control; returns its id in the device list.
    public func registerPushDevice(token deviceToken: Data, label: String, token: String) async throws -> String {
        var request = authorized("api/v1/push/apns-devices", token: token)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(ApnsDeviceRequest(deviceLabel: label, deviceToken: deviceToken))
        let (data, response) = try await send(request)
        switch response.statusCode {
        case 200, 201: return try JSONDecoder().decode(PushDevice.self, from: data).subscriptionId
        case 401: throw SentinalError.signedOut
        case 409: throw SentinalError.pushNotConfigured
        default: throw SentinalError.http(response.statusCode, path: "/api/v1/push/apns-devices")
        }
    }

    /// Removes a device from the control's notification list (this iPhone's, when notifications are turned off).
    public func removePushDevice(id: String, token: String) async throws {
        var request = authorized("api/v1/push/subscriptions/\(Self.safePathSegment(id))", token: token)
        request.httpMethod = "DELETE"
        let (_, response) = try await send(request)
        switch response.statusCode {
        case 200, 204, 404: return
        case 401: throw SentinalError.signedOut
        default: throw SentinalError.http(response.statusCode, path: "/api/v1/push/subscriptions")
        }
    }
}

/// The Machine's daemon predates stale-safe answers (it wants a menu `option`).
public struct AnswerUnsupported: Error, Equatable {}

/// `ApnsDeviceRequest`: the label the owner sees and the token as lowercase hex.
public struct ApnsDeviceRequest: Encodable, Equatable {
    public let deviceLabel: String
    public let deviceToken: String

    enum CodingKeys: String, CodingKey { case deviceLabel = "device_label", deviceToken = "device_token" }

    /// The control takes a label of at most 48 characters with no control characters.
    public init(deviceLabel: String, deviceToken: Data) {
        let clean = DeviceName.make(deviceLabel)
        self.deviceLabel = String(String.UnicodeScalarView(clean.unicodeScalars.prefix(48))).trimmingCharacters(in: .whitespaces)
        self.deviceToken = deviceToken.map { String(format: "%02x", $0) }.joined()
    }
}

/// The part of `PushSubscriptionInfo` the app keeps.
struct PushDevice: Decodable { let subscriptionId: String; enum CodingKeys: String, CodingKey { case subscriptionId = "subscription_id" } }

/// Where a notification leads: the `route` the control puts beside `aps` (never output or the question's text).
public struct PushRoute: Sendable, Equatable {
    public let machineId: String
    public let sessionId: UInt64
    public let eventId: UInt64

    /// The notification category whose actions answer a waiting question.
    public static let waitingCategory = "SENTINAL_WAITING"

    public init(machineId: String, sessionId: UInt64, eventId: UInt64) {
        self.machineId = machineId; self.sessionId = sessionId; self.eventId = eventId
    }

    /// Reads `route` from a notification's payload; nil when it is missing or malformed.
    public init?(userInfo: [AnyHashable: Any]) {
        guard let route = userInfo["route"] as? [String: Any],
              let machine = route["machine_id"] as? String, !machine.isEmpty,
              let session = Self.number(route["session_id"]), let event = Self.number(route["event_id"]) else { return nil }
        self.init(machineId: machine, sessionId: session, eventId: event)
    }

    private static func number(_ value: Any?) -> UInt64? {
        switch value {
        case let n as NSNumber: n.int64Value >= 0 ? n.uint64Value : nil
        case let s as String: UInt64(s)
        default: nil
        }
    }
}
