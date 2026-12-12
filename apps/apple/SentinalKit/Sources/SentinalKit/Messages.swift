import Foundation

/// What the daemon sends on `/api/v1/ws` (`DaemonMessage` in
/// `crates/protocol/src/message.rs`). Types the apps do not use yet decode as
/// `.other`, so new daemon messages are harmless.
public enum DaemonMessage: Decodable, Sendable {
    case machine(Machine)
    case sessions([Session])
    case sessionUpdated(Session)
    case sessionsDeleted([SessionID])
    case commandUpdated(Command)
    case event(Event)
    case events([Event])
    case history([Command])
    case recipes([Recipe])
    case chat(sessionId: SessionID, linked: Bool, entries: [ChatEntry])
    case machineMetrics(MachineMetrics)
    case machineDetails(MachineDetails)
    case error(String)
    case other(String)

    private enum Keys: String, CodingKey {
        case type, machine, sessions, session, sessionIds, command, event, events, commands, recipes
        case sessionId, linked, entries, metrics, details, message
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        let type = try c.decode(String.self, forKey: .type)
        switch type {
        case "MACHINE": self = .machine(try c.decode(Machine.self, forKey: .machine))
        case "SESSIONS": self = .sessions(try c.decode([Session].self, forKey: .sessions))
        case "SESSION_UPDATED": self = .sessionUpdated(try c.decode(Session.self, forKey: .session))
        case "SESSIONS_DELETED": self = .sessionsDeleted(try c.decode([SessionID].self, forKey: .sessionIds))
        case "COMMAND_UPDATED": self = .commandUpdated(try c.decode(Command.self, forKey: .command))
        case "EVENT": self = .event(try c.decode(Event.self, forKey: .event))
        case "EVENTS": self = .events(try c.decode([Event].self, forKey: .events))
        case "HISTORY": self = .history(try c.decode([Command].self, forKey: .commands))
        case "RECIPES": self = .recipes(try c.decode([Recipe].self, forKey: .recipes))
        case "CHAT":
            self = .chat(sessionId: try c.decode(SessionID.self, forKey: .sessionId),
                         linked: try c.decode(Bool.self, forKey: .linked),
                         entries: try c.decode([ChatEntry].self, forKey: .entries))
        case "MACHINE_METRICS": self = .machineMetrics(try c.decode(MachineMetrics.self, forKey: .metrics))
        case "MACHINE_DETAILS": self = .machineDetails(try c.decode(MachineDetails.self, forKey: .details))
        case "ERROR": self = .error(try c.decode(String.self, forKey: .message))
        default: self = .other(type)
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
    /// Recent Events, for one Session or all of them.
    case getEvents(sessionId: SessionID?, after: Int?, limit: Int)
    /// Commands, newest first, for one Session or all of them.
    case getHistory(sessionId: SessionID?, limit: Int)
    /// Commands whose text matches.
    case searchCommands(query: String, limit: Int)
    case listRecipes
    /// An agent Session's conversation.
    case getChat(sessionId: SessionID)
    case getMachineDetails

    /// All Sessions' recent Events, to seed progress after connecting.
    public static func getEvents(limit: Int) -> ClientRequest { .getEvents(sessionId: nil, after: nil, limit: limit) }

    private enum Keys: String, CodingKey { case type, sessionId, after, limit, query }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        switch self {
        case .getMachine: try c.encode("GET_MACHINE", forKey: .type)
        case .listSessions: try c.encode("LIST_SESSIONS", forKey: .type)
        case .getEvents(let sessionId, let after, let limit):
            try c.encode("GET_EVENTS", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(after, forKey: .after)
            try c.encode(limit, forKey: .limit)
        case .getHistory(let sessionId, let limit):
            try c.encode("GET_HISTORY", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(limit, forKey: .limit)
        case .searchCommands(let query, let limit):
            try c.encode("SEARCH_COMMANDS", forKey: .type)
            try c.encode(query, forKey: .query)
            try c.encode(limit, forKey: .limit)
        case .listRecipes: try c.encode("LIST_RECIPES", forKey: .type)
        case .getChat(let sessionId):
            try c.encode("GET_CHAT", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
        case .getMachineDetails: try c.encode("GET_MACHINE_DETAILS", forKey: .type)
        }
    }

    /// The frame to send: `{"payload":{…},"version":1}`.
    public func frame() throws -> String {
        String(decoding: try Wire.encoder.encode(Envelope(self)), as: UTF8.self)
    }

    /// Which reply answers this request.
    public func isAnswered(by message: DaemonMessage) -> Bool {
        switch (self, message) {
        case (_, .error): return true
        case (.getMachine, .machine), (.listSessions, .sessions), (.getEvents, .events),
             (.getHistory, .history), (.searchCommands, .history), (.listRecipes, .recipes),
             (.getMachineDetails, .machineDetails):
            return true
        case (.getChat(let wanted), .chat(let sessionId, _, _)): return wanted == sessionId
        default: return false
        }
    }
}
