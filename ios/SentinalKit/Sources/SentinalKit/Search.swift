// History and search on a phone: what ran where, across every Machine.
//
// Two daemon requests, both asked of each Machine on its own Session socket:
// - SEARCH ranks terminals, Commands, Events and (when a terminal allows it)
//   saved output against what the owner typed (`crates/protocol` search.rs).
// - GET_HISTORY with no Session lists a Machine's recent Commands, for the
//   screen before anything is typed.
// Hits are titles and one line of context the daemon already trimmed; nothing
// here is ever sent to a shell. Recipes are left out: running one wants a form.

import Foundation

/// What a search looks through, and what kind of thing a hit is.
public enum SearchScope: String, Codable, Sendable, CaseIterable {
    case sessions = "SESSIONS", commands = "COMMANDS", events = "EVENTS", recipes = "RECIPES", output = "OUTPUT"
}

/// How a hit ended, for "failed" and "running".
public enum SearchOutcome: String, Codable, Sendable {
    case failed = "FAILED", succeeded = "SUCCEEDED", running = "RUNNING"
}

/// Where a hit leads.
public enum SearchTarget: Decodable, Sendable, Hashable {
    case session(UInt64)
    case command(sessionId: UInt64, commandId: UInt64)
    case event(sessionId: UInt64, eventId: UInt64)
    case recipe(String)

    enum CodingKeys: String, CodingKey { case type; case sessionId = "session_id", commandId = "command_id", eventId = "event_id", recipeId = "recipe_id" }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .type) {
        case "SESSION": self = .session(try c.decode(UInt64.self, forKey: .sessionId))
        case "COMMAND": self = .command(sessionId: try c.decode(UInt64.self, forKey: .sessionId),
                                        commandId: try c.decode(UInt64.self, forKey: .commandId))
        case "EVENT": self = .event(sessionId: try c.decode(UInt64.self, forKey: .sessionId),
                                    eventId: try c.decode(UInt64.self, forKey: .eventId))
        case "RECIPE": self = .recipe(try c.decode(String.self, forKey: .recipeId))
        case let other: throw DecodingError.dataCorruptedError(forKey: .type, in: c, debugDescription: "unknown target \(other)")
        }
    }

    /// The terminal this leads to, when it leads to one.
    public var sessionId: UInt64? {
        switch self {
        case let .session(id): id
        case let .command(id, _), let .event(id, _): id
        case .recipe: nil
        }
    }
}

/// One ranked result as a Machine sent it (`crates/protocol` `SearchHit`).
public struct SearchHit: Decodable, Sendable, Equatable {
    public let kind: SearchScope
    public let title: String
    public let detail: String
    public let target: SearchTarget
    public let at: Timestamp?
    public let score: Double
}

/// One line of the History screen, from any Machine.
public struct HistoryItem: Hashable, Sendable, Identifiable {
    public enum Kind: String, Sendable { case terminal, command, event, output }
    /// How it ended, when it is a Command.
    public enum Result: Sendable, Hashable { case ok, failed(Int32), running, unknown }

    public let machineId: String
    public let kind: Kind
    public let title: String
    public let detail: String
    public let sessionId: UInt64
    public let at: Timestamp?
    public let result: Result
    let score: Double
    let tag: String

    public var id: String { "\(machineId)/\(tag)" }
    public var key: SessionKey { SessionKey(machineId: machineId, sessionId: sessionId) }

    public init(machineId: String, kind: Kind, title: String, detail: String, sessionId: UInt64, at: Timestamp?, result: Result) {
        self.machineId = machineId; self.kind = kind; self.title = title; self.detail = detail
        self.sessionId = sessionId; self.at = at; self.result = result; score = 0; tag = "\(kind.rawValue)/\(sessionId)/\(title)"
    }

    /// A hit, or nil for a Recipe (not shown on the phone).
    public init?(machineId: String, hit: SearchHit) {
        guard let sessionId = hit.target.sessionId else { return nil }
        self.machineId = machineId
        self.sessionId = sessionId
        title = hit.title
        detail = hit.detail
        at = hit.at
        score = hit.score
        switch hit.target {
        case let .command(_, id): tag = "c\(id)"
        case let .event(_, id): tag = "e\(id)"
        default: tag = "\(hit.kind.rawValue)/\(sessionId)/\(hit.title)/\(hit.detail)"
        }
        switch hit.kind {
        case .commands:
            kind = .command
            result = Self.result(detail: hit.detail)
        case .events: kind = .event; result = .unknown
        case .output: kind = .output; result = .unknown
        default: kind = .terminal; result = .unknown
        }
    }

    /// A recent Command from a Machine's history.
    public init(machineId: String, command: RecordedCommand) {
        self.machineId = machineId
        sessionId = command.sessionId
        kind = .command
        title = command.text
        at = command.startedAt
        score = 0
        tag = "c\(command.id)"
        switch (command.finishedAt, command.exitCode) {
        case (nil, _): result = .running; detail = command.cwd
        case let (_, code?): result = code == 0 ? .ok : .failed(code); detail = command.cwd
        default: result = .unknown; detail = command.cwd
        }
    }

    /// The daemon writes a Command hit's detail as "exit 2 · /cwd", "running · /cwd" or "finished · /cwd".
    static func result(detail: String) -> Result {
        let head = detail.components(separatedBy: " · ").first ?? ""
        if head == "running" { return .running }
        if head.hasPrefix("exit "), let code = Int32(head.dropFirst(5)) { return code == 0 ? .ok : .failed(code) }
        return .unknown
    }

    /// The context line without the state the result glyph already shows.
    public var context: String {
        guard kind == .command else { return detail }
        let parts = detail.components(separatedBy: " · ")
        guard parts.count > 1, ["running", "finished"].contains(parts[0]) || parts[0].hasPrefix("exit ") else { return detail }
        return parts.dropFirst().joined(separator: " · ")
    }
}

/// History filters a phone needs: what failed, what is still running.
public enum HistoryFilter: String, CaseIterable, Sendable {
    case all = "All", failed = "Failed", running = "Running"

    var outcome: SearchOutcome? {
        switch self {
        case .all: nil
        case .failed: .failed
        case .running: .running
        }
    }

    public func keeps(_ item: HistoryItem) -> Bool {
        switch (self, item.result) {
        case (.all, _): true
        case (.failed, .failed): true
        case (.running, .running): true
        default: false
        }
    }
}

/// What the History screen shows: hits from every Machine that answered, merged.
public struct HistoryResults: Sendable, Equatable {
    public var items: [HistoryItem]
    /// Machines that did not answer (offline, too old, or slow).
    public var unavailable: [String]

    public init(items: [HistoryItem], unavailable: [String]) {
        self.items = items; self.unavailable = unavailable
    }

    /// Search hits: best first, then newest; at most `limit`.
    public static func ranked(_ perMachine: [[HistoryItem]], limit: Int = 60) -> [HistoryItem] {
        Array(perMachine.flatMap { $0 }.sorted { l, r in
            l.score != r.score ? l.score > r.score : (l.at ?? 0) > (r.at ?? 0)
        }.prefix(limit))
    }

    /// Recent Commands: newest first; at most `limit`.
    public static func recent(_ perMachine: [[HistoryItem]], limit: Int = 60) -> [HistoryItem] {
        Array(perMachine.flatMap { $0 }.sorted { ($0.at ?? 0) > ($1.at ?? 0) }.prefix(limit))
    }
}

extension ControlClient {
    /// One Machine's ranked hits for `query` (terminals, Commands, Events, allowed output).
    public func search(_ query: String, filter: HistoryFilter, machineId: String, controlMachineId: String?,
                       token: String, limit: UInt32 = 50) async throws -> [HistoryItem] {
        let scopes: [SearchScope] = [.sessions, .commands, .events, .output]
        return try await request(.search(query: query, scopes: scopes, outcome: filter.outcome, limit: min(limit, 50)),
                                 machineId: machineId, controlMachineId: controlMachineId, token: token) { message in
            if case let .searchResults(hits) = message { return hits.compactMap { HistoryItem(machineId: machineId, hit: $0) } }
            return nil
        }
    }

    /// One Machine's most recent Commands, newest first.
    public func recentCommands(machineId: String, controlMachineId: String?, token: String, limit: UInt32 = 60) async throws -> [HistoryItem] {
        try await request(.recentCommands(limit: limit), machineId: machineId, controlMachineId: controlMachineId, token: token) { message in
            if case let .history(commands) = message {
                return commands.map { HistoryItem(machineId: machineId, command: $0) }.sorted { ($0.at ?? 0) > ($1.at ?? 0) }
            }
            return nil
        }
    }

    /// Hides a finished terminal on its Machine (it stays searchable), or shows it again.
    public func setHidden(_ hidden: Bool, sessionId: UInt64, machineId: String, controlMachineId: String?, token: String) async throws {
        _ = try await request(hidden ? .dismiss(sessionId: sessionId) : .restore(sessionId: sessionId),
                              machineId: machineId, controlMachineId: controlMachineId, token: token) { message in
            if case let .sessionUpdated(session) = message, session.id == sessionId { return true }
            return nil
        }
    }
}
