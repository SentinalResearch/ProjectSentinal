// The Session WebSocket (`/api/v1/ws` on the control, `/api/v1/machines/{id}/ws`
// for a worker through the control): JSON envelopes for requests and replies,
// and binary frames for terminal bytes (8-byte big-endian Session id, then bytes).

import Foundation

/// The protocol version every envelope carries (`crates/protocol` PROTOCOL_VERSION).
public let protocolVersion: UInt32 = 1

/// The few client requests this slice sends.
public enum ClientRequest: Encodable, Sendable, Equatable {
    case getEvents(sessionId: UInt64, after: UInt64, limit: UInt32)

    enum CodingKeys: String, CodingKey {
        case type, after, limit
        case sessionId = "session_id"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .getEvents(sessionId, after, limit):
            try c.encode("GET_EVENTS", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(after, forKey: .after)
            try c.encode(limit, forKey: .limit)
        }
    }

    /// The request as a text frame: `{"version":1,"payload":{…}}`.
    public func envelope() throws -> String {
        struct Envelope: Encodable { let version: UInt32; let payload: ClientRequest }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        return String(decoding: try encoder.encode(Envelope(version: protocolVersion, payload: self)), as: UTF8.self)
    }
}

/// A watcher Event as the owning Machine reports it (only the kinds this slice reads).
public struct WatcherEvent: Decodable, Sendable, Equatable {
    public let id: UInt64
    public let sessionId: UInt64
    public let at: Timestamp
    /// The question on screen when this is a WAITING_FOR_INPUT Event.
    public let prompt: String?
    public let kind: String

    enum CodingKeys: String, CodingKey { case id, at, kind; case sessionId = "session_id" }
    enum KindKeys: String, CodingKey { case type, prompt }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(UInt64.self, forKey: .id)
        sessionId = try c.decode(UInt64.self, forKey: .sessionId)
        at = try c.decode(Timestamp.self, forKey: .at)
        let k = try c.nestedContainer(keyedBy: KindKeys.self, forKey: .kind)
        kind = try k.decode(String.self, forKey: .type)
        prompt = kind == "WAITING_FOR_INPUT" ? try k.decodeIfPresent(String.self, forKey: .prompt) : nil
    }
}

/// The daemon messages this slice reads; everything else is `.other`.
public enum DaemonMessage: Sendable, Equatable {
    case events([WatcherEvent])
    case error(String)
    case other(String)

    /// Decodes one text frame. A different protocol version is an error, as in the Rust `Envelope::decode`.
    public static func decode(_ text: String) throws -> DaemonMessage {
        struct Head: Decodable { let version: UInt32 }
        struct Payload: Decodable {
            let type: String
            let events: [WatcherEvent]?
            let message: String?
        }
        struct Body: Decodable { let payload: Payload }
        let data = Data(text.utf8)
        let version = try JSONDecoder().decode(Head.self, from: data).version
        guard version == protocolVersion else { throw SentinalError.unsupportedVersion(version) }
        let payload = try JSONDecoder().decode(Body.self, from: data).payload
        switch payload.type {
        case "EVENTS": return .events(payload.events ?? [])
        case "ERROR": return .error(payload.message ?? "the daemon reported an error")
        default: return .other(payload.type)
        }
    }
}

/// Terminal bytes on the wire.
public enum TerminalFrame {
    /// Bytes for a Session: its id as 8 big-endian bytes, then the payload.
    public static func encode(sessionId: UInt64, bytes: [UInt8]) -> Data {
        var data = Data(count: 8)
        for i in 0..<8 { data[i] = UInt8((sessionId >> (8 * (7 - UInt64(i)))) & 0xff) }
        data.append(contentsOf: bytes)
        return data
    }

    /// Ctrl-C.
    public static let interrupt: [UInt8] = [0x03]
}

/// Errors this package reports, each saying what failed and with which input.
public enum SentinalError: Error, Equatable, LocalizedError {
    case unsupportedVersion(UInt32)
    case badControlURL(String, reason: String)
    case http(Int, path: String)
    case wrongPassword(attemptsRemaining: Int?)
    case locked(until: Timestamp?)
    case signedOut
    case unreachable(String)

    public var errorDescription: String? {
        switch self {
        case let .unsupportedVersion(v): "The control speaks protocol \(v); this app speaks \(protocolVersion). Update the app."
        case let .badControlURL(url, reason): "'\(url)' is not a control address: \(reason)."
        case let .http(status, path): "The control answered \(status) for \(path)."
        case let .wrongPassword(remaining):
            if let remaining { "Incorrect password. \(remaining) attempt\(remaining == 1 ? "" : "s") left before a lock." } else { "Incorrect password." }
        case let .locked(until):
            if let until { "Too many tries. Try again after \(Date(timeIntervalSince1970: TimeInterval(until) / 1000).formatted(date: .omitted, time: .shortened))." } else { "Too many tries. Try again later." }
        case .signedOut: "Your sign-in ended. Sign in again."
        case let .unreachable(host): "Can't reach \(host). Is Tailscale on?"
        }
    }
}
