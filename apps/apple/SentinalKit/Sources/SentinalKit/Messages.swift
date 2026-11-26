import Foundation

/// What the daemon sends on `/api/v1/ws` (`DaemonMessage` in
/// `crates/protocol/src/message.rs`). Types the apps do not use yet decode as
/// `.other`, so new daemon messages are harmless.
public enum DaemonMessage: Codable, Sendable {
    case machine(Machine)
    case sessions([Session])
    case sessionUpdated(Session)
    case sessionsDeleted([SessionID])
    case event(Event)
    case events([Event])
    case error(String)
    case other(String)

    private enum Keys: String, CodingKey {
        case type, machine, sessions, session, sessionIds, event, events, message
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        let type = try c.decode(String.self, forKey: .type)
        switch type {
        case "MACHINE": self = .machine(try c.decode(Machine.self, forKey: .machine))
        case "SESSIONS": self = .sessions(try c.decode([Session].self, forKey: .sessions))
        case "SESSION_UPDATED": self = .sessionUpdated(try c.decode(Session.self, forKey: .session))
        case "SESSIONS_DELETED": self = .sessionsDeleted(try c.decode([SessionID].self, forKey: .sessionIds))
        case "EVENT": self = .event(try c.decode(Event.self, forKey: .event))
        case "EVENTS": self = .events(try c.decode([Event].self, forKey: .events))
        case "ERROR": self = .error(try c.decode(String.self, forKey: .message))
        default: self = .other(type)
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        switch self {
        case .machine(let machine):
            try c.encode("MACHINE", forKey: .type)
            try c.encode(machine, forKey: .machine)
        case .sessions(let sessions):
            try c.encode("SESSIONS", forKey: .type)
            try c.encode(sessions, forKey: .sessions)
        case .sessionUpdated(let session):
            try c.encode("SESSION_UPDATED", forKey: .type)
            try c.encode(session, forKey: .session)
        case .sessionsDeleted(let ids):
            try c.encode("SESSIONS_DELETED", forKey: .type)
            try c.encode(ids, forKey: .sessionIds)
        case .event(let event):
            try c.encode("EVENT", forKey: .type)
            try c.encode(event, forKey: .event)
        case .events(let events):
            try c.encode("EVENTS", forKey: .type)
            try c.encode(events, forKey: .events)
        case .error(let message):
            try c.encode("ERROR", forKey: .type)
            try c.encode(message, forKey: .message)
        case .other(let type):
            try c.encode(type, forKey: .type)
        }
    }

    /// One frame's text, as the daemon sends it.
    public static func decodeFrame(_ data: Data) throws -> DaemonMessage {
        try Wire.decoder.decode(Envelope<DaemonMessage>.self, from: data).payload
    }
}

/// What the apps send on `/api/v1/ws` (`ClientRequest`). Read-only for now:
/// nothing here changes a Session.
public enum ClientRequest: Encodable, Sendable, Equatable {
    case getMachine
    case listSessions
    /// Recent Events for every Session, to seed progress after connecting.
    case getEvents(limit: Int)

    private enum Keys: String, CodingKey { case type, sessionId, after, limit }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        switch self {
        case .getMachine: try c.encode("GET_MACHINE", forKey: .type)
        case .listSessions: try c.encode("LIST_SESSIONS", forKey: .type)
        case .getEvents(let limit):
            try c.encode("GET_EVENTS", forKey: .type)
            try c.encodeNil(forKey: .sessionId)
            try c.encodeNil(forKey: .after)
            try c.encode(limit, forKey: .limit)
        }
    }

    /// The frame to send: `{"payload":{…},"version":1}`.
    public func frame() throws -> String {
        let data = try Wire.encoder.encode(Envelope(AnyRequest(self)))
        return String(decoding: data, as: UTF8.self)
    }
}

/// `Envelope` needs `Codable`; requests are only ever encoded.
private struct AnyRequest: Codable, Sendable {
    let request: ClientRequest
    init(_ request: ClientRequest) { self.request = request }
    init(from decoder: Decoder) throws {
        throw DecodingError.dataCorrupted(.init(codingPath: [], debugDescription: "requests are not decoded"))
    }
    func encode(to encoder: Encoder) throws { try request.encode(to: encoder) }
}
