// The Session WebSocket (`/api/v1/ws` on the control, `/api/v1/machines/{id}/ws`
// for a worker through the control): JSON envelopes for requests and replies,
// and binary frames for terminal bytes (8-byte big-endian Session id, then bytes).

import Foundation

/// The protocol version every envelope carries (`crates/protocol` PROTOCOL_VERSION).
public let protocolVersion: UInt32 = 1

/// How a viewer attaches (T3): an interactive one may type and take the size.
public enum ViewerMode: String, Encodable, Sendable { case interactive = "INTERACTIVE", observe = "OBSERVE" }

/// The client requests the app sends.
public enum ClientRequest: Encodable, Sendable, Equatable {
    case getEvents(sessionId: UInt64, after: UInt64, limit: UInt32)
    /// Stream a Session's output: scrollback first when `history`, then the screen.
    case attach(sessionId: UInt64, history: Bool, cols: UInt16, rows: UInt16, mode: ViewerMode)
    /// This viewer's box changed, or it became (in)active; the active one sets the size.
    case viewerState(sessionId: UInt64, cols: UInt16, rows: UInt16, active: Bool)
    /// Resize the PTY directly (only for an older daemon that never sent SESSION_SIZE).
    case resize(sessionId: UInt64, cols: UInt16, rows: UInt16)
    case detach(sessionId: UInt64)
    /// The Commands the daemon recorded for a Session (trusted: nonce-checked marks only).
    case getHistory(sessionId: UInt64, limit: UInt32)
    /// Every Session on the Machine this socket reaches.
    case listSessions
    /// A new terminal started from the app (`origin` UI, the owner's shell, no command).
    case createSession(cwd: String?, title: String?, cols: UInt16, rows: UInt16)
    /// Ends a Session's process; the daemon audit-logs it and the Session finishes.
    case kill(sessionId: UInt64)
    /// Answers the line question in WAITING Event `eventId` (`[y/N]`): the daemon types `text`
    /// (and Enter when `submit`), or refuses with PROMPT_CHANGED once a newer question replaced it.
    case answerLine(sessionId: UInt64, eventId: UInt64, text: String, submit: Bool)
    /// The Machine's most recent Commands across all its Sessions (GET_HISTORY with no Session).
    case recentCommands(limit: UInt32)
    /// Ranked hits for what the owner typed (SEARCH).
    case search(query: String, scopes: [SearchScope], outcome: SearchOutcome?, limit: UInt32)
    /// Hide a finished Session on its Machine (DISMISS_SESSION); it stays searchable.
    case dismiss(sessionId: UInt64)
    /// Show a hidden Session again (RESTORE_SESSION).
    case restore(sessionId: UInt64)
    /// Command lines that start with `prefix`, ranked by the Machine (COMPLETE, 5.A).
    case complete(sessionId: UInt64, prefix: String, includeFailed: Bool, limit: UInt32)

    enum CodingKeys: String, CodingKey {
        case type, after, limit, history, cols, rows, mode, active, shell, cwd, origin, title, command, text, submit
        case query, scopes, filters, prefix
        case includeFailed = "include_failed"
        case sessionId = "session_id", eventId = "event_id"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .getEvents(sessionId, after, limit):
            try c.encode("GET_EVENTS", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(after, forKey: .after)
            try c.encode(limit, forKey: .limit)
        case let .attach(sessionId, history, cols, rows, mode):
            try c.encode("ATTACH", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(history, forKey: .history)
            try c.encode(cols, forKey: .cols)
            try c.encode(rows, forKey: .rows)
            try c.encode(mode, forKey: .mode)
        case let .viewerState(sessionId, cols, rows, active):
            try c.encode("VIEWER_STATE", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(cols, forKey: .cols)
            try c.encode(rows, forKey: .rows)
            try c.encode(active, forKey: .active)
        case let .resize(sessionId, cols, rows):
            try c.encode("RESIZE", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(cols, forKey: .cols)
            try c.encode(rows, forKey: .rows)
        case let .detach(sessionId):
            try c.encode("DETACH", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
        case let .getHistory(sessionId, limit):
            try c.encode("GET_HISTORY", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(limit, forKey: .limit)
        case .listSessions:
            try c.encode("LIST_SESSIONS", forKey: .type)
        case let .createSession(cwd, title, cols, rows):
            try c.encode("CREATE_SESSION", forKey: .type)
            try c.encodeNil(forKey: .shell)
            if let cwd { try c.encode(cwd, forKey: .cwd) } else { try c.encodeNil(forKey: .cwd) }
            try c.encode(cols, forKey: .cols)
            try c.encode(rows, forKey: .rows)
            try c.encode("UI", forKey: .origin)
            if let title { try c.encode(title, forKey: .title) } else { try c.encodeNil(forKey: .title) }
            try c.encodeNil(forKey: .command)
        case let .kill(sessionId):
            try c.encode("KILL", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
        case let .answerLine(sessionId, eventId, text, submit):
            try c.encode("ANSWER_PROMPT", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(eventId, forKey: .eventId)
            try c.encode(text, forKey: .text)
            if submit { try c.encode(true, forKey: .submit) }
        case let .recentCommands(limit):
            try c.encode("GET_HISTORY", forKey: .type)
            try c.encodeNil(forKey: .sessionId)
            try c.encode(limit, forKey: .limit)
        case let .search(query, scopes, outcome, limit):
            struct Filters: Encodable {
                let outcome: SearchOutcome?
                func encode(to encoder: Encoder) throws {
                    enum K: String, CodingKey { case since, outcome }
                    var c = encoder.container(keyedBy: K.self)
                    try c.encodeNil(forKey: .since)
                    if let outcome { try c.encode(outcome, forKey: .outcome) } else { try c.encodeNil(forKey: .outcome) }
                }
            }
            try c.encode("SEARCH", forKey: .type)
            try c.encode(query, forKey: .query)
            try c.encode(scopes, forKey: .scopes)
            try c.encode(Filters(outcome: outcome), forKey: .filters)
            try c.encode(limit, forKey: .limit)
        case let .dismiss(sessionId):
            try c.encode("DISMISS_SESSION", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
        case let .restore(sessionId):
            try c.encode("RESTORE_SESSION", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
        case let .complete(sessionId, prefix, includeFailed, limit):
            try c.encode("COMPLETE", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(prefix, forKey: .prefix)
            try c.encodeNil(forKey: .cwd)
            if includeFailed { try c.encode(true, forKey: .includeFailed) }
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
    case history([RecordedCommand])
    case searchResults([SearchHit])
    case completions([Completion])
    case sessions([MachineSession])
    case sessionUpdated(MachineSession)
    /// The Session's size, set by its latest active viewer; `owner` says whether that is this viewer.
    case sessionSize(sessionId: UInt64, cols: UInt16, rows: UInt16, owner: Bool)
    /// A refusal; `code` (RequestErrorCode) is set for the ones a client handles differently.
    case error(String, code: String? = nil)
    case other(String)

    /// Decodes one text frame. A different protocol version is an error, as in the Rust `Envelope::decode`.
    public static func decode(_ text: String) throws -> DaemonMessage {
        struct Head: Decodable { let version: UInt32 }
        struct Payload: Decodable {
            let type: String
            let events: [WatcherEvent]?
            let commands: [RecordedCommand]?
            let hits: [SearchHit]?
            let completions: [Completion]?
            let sessions: [MachineSession]?
            let session: MachineSession?
            let message: String?
            let session_id: UInt64?
            let cols: UInt16?
            let rows: UInt16?
            let owner: Bool?
            let code: String?
        }
        struct Body: Decodable { let payload: Payload }
        let data = Data(text.utf8)
        let version = try JSONDecoder().decode(Head.self, from: data).version
        guard version == protocolVersion else { throw SentinalError.unsupportedVersion(version) }
        let payload = try JSONDecoder().decode(Body.self, from: data).payload
        switch payload.type {
        case "EVENTS": return .events(payload.events ?? [])
        case "HISTORY": return .history(payload.commands ?? [])
        case "SEARCH_RESULTS": return .searchResults(payload.hits ?? [])
        case "COMPLETIONS": return .completions(payload.completions ?? [])
        case "SESSIONS": return .sessions(payload.sessions ?? [])
        case "SESSION_UPDATED":
            guard let session = payload.session else { return .other(payload.type) }
            return .sessionUpdated(session)
        case "SESSION_SIZE":
            guard let id = payload.session_id, let cols = payload.cols, let rows = payload.rows else { return .other(payload.type) }
            return .sessionSize(sessionId: id, cols: cols, rows: rows, owner: payload.owner ?? false)
        case "ERROR": return .error(payload.message ?? "the daemon reported an error", code: payload.code)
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

    /// Splits a binary frame into its Session id and bytes; nil when shorter than the header.
    public static func decode(_ data: Data) -> (sessionId: UInt64, bytes: ArraySlice<UInt8>)? {
        guard data.count >= 8 else { return nil }
        let bytes = [UInt8](data)
        let id = bytes[0..<8].reduce(UInt64(0)) { $0 << 8 | UInt64($1) }
        return (id, bytes[8...])
    }
}

/// Follows whether a full-screen program (vim, htop, less) holds the screen,
/// from the alternate-screen switches in the output (`ESC [ ? 1049|1047|47 h/l`).
/// Supports multi-parameter DECSET sequences (`ESC [ ? 25 ; 1049 h`) and
/// switches split across frames, without overflowing on long digit runs.
public struct AlternateScreenTracker: Sendable {
    public private(set) var active = false
    private var tail: [UInt8] = []

    /// The longest incomplete DEC private mode prefix carried across chunks.
    private static let maxTailLength = 64

    public init() {}

    /// Reads more output; returns true when `active` changed.
    public mutating func feed<C: Collection>(_ bytes: C) -> Bool where C.Element == UInt8 {
        let before = active
        let data = tail + Array(bytes)
        tail = []
        var i = 0
        while i < data.count {
            guard data[i] == 0x1b else { i += 1; continue }
            if i + 1 == data.count {
                tail = [0x1b]
                break
            }
            guard data[i + 1] == 0x5b else { i += 1; continue }            // ESC [
            if i + 2 == data.count {
                tail = Array(data[i...])
                break
            }
            guard data[i + 2] == 0x3f else { i += 2; continue }            // ESC [ ?
            var j = i + 3
            var number = 0
            var hasDigits = false
            var matched = false
            var complete = false
            while j < data.count {
                let b = data[j]
                if (0x30...0x39).contains(b) {
                    hasDigits = true
                    if number <= 1049 { number = number * 10 + Int(b - 0x30) }
                    j += 1
                } else if b == 0x3b {                                      // ';'
                    if hasDigits, [1049, 1047, 47].contains(number) { matched = true }
                    number = 0
                    hasDigits = false
                    j += 1
                } else {
                    if hasDigits, [1049, 1047, 47].contains(number) { matched = true }
                    if matched {
                        if b == 0x68 { active = true } else if b == 0x6c { active = false }
                    }
                    complete = true
                    j += 1
                    break
                }
            }
            if complete {
                i = j
            } else {
                if data.count - i <= Self.maxTailLength { tail = Array(data[i...]) }
                break
            }
        }
        return active != before
    }
}

/// Detects CSI Erase Saved Lines (`ESC [ 3 J`) across frame boundaries so the
/// terminal view can re-sync its scroll geometry after `clear` trims scrollback.
public struct ScrollbackClearTracker: Sendable {
    private var tail: [UInt8] = []
    private static let maxTailLength = 32

    public init() {}

    /// Reads more output; returns true when at least one `ESC [ 3 J` sequence appeared.
    public mutating func feed<C: Collection>(_ bytes: C) -> Bool where C.Element == UInt8 {
        var cleared = false
        let data = tail + Array(bytes)
        tail = []
        var i = 0
        while i < data.count {
            guard data[i] == 0x1b else { i += 1; continue }
            if i + 1 == data.count {
                tail = [0x1b]
                break
            }
            guard data[i + 1] == 0x5b else { i += 1; continue }            // ESC [
            var j = i + 2
            var firstParam = 0
            var hasDigits = false
            var inFirstParam = true
            var complete = false
            while j < data.count {
                let b = data[j]
                if (0x30...0x39).contains(b) {
                    if inFirstParam {
                        hasDigits = true
                        if firstParam <= 3 { firstParam = firstParam * 10 + Int(b - 0x30) }
                    }
                    j += 1
                } else if b == 0x3b {                                      // ';'
                    inFirstParam = false
                    j += 1
                } else if b == 0x1b {
                    complete = true
                    break
                } else {
                    if b == 0x4a, hasDigits, firstParam == 3 {             // 'J'
                        cleared = true
                    }
                    complete = true
                    j += 1
                    break
                }
            }
            if complete {
                i = j
            } else {
                if data.count - i <= Self.maxTailLength { tail = Array(data[i...]) }
                break
            }
        }
        return cleared
    }
}

/// Strips ASCII/C1 control characters from untrusted text before printing it into a terminal.
public enum TerminalText {
    public static func sanitize(_ text: String) -> String {
        String(text.unicodeScalars.filter { scalar in
            let v = scalar.value
            return v >= 0x20 && v != 0x7f && !(0x80...0x9f).contains(v)
        })
    }
}

/// Bytes for the keys a phone keyboard lacks.
public enum TerminalKey: String, CaseIterable, Sendable {
    case escape, tab, up, down, right, left, home, end, pageUp, pageDown

    public var bytes: [UInt8] {
        switch self {
        case .escape: [0x1b]
        case .tab: [0x09]
        case .up: Array("\u{1b}[A".utf8)
        case .down: Array("\u{1b}[B".utf8)
        case .right: Array("\u{1b}[C".utf8)
        case .left: Array("\u{1b}[D".utf8)
        case .home: Array("\u{1b}[H".utf8)
        case .end: Array("\u{1b}[F".utf8)
        case .pageUp: Array("\u{1b}[5~".utf8)
        case .pageDown: Array("\u{1b}[6~".utf8)
        }
    }

    /// Ctrl + a letter: the letter's code with the top three bits cleared (`^C` is 0x03).
    public static func control(_ letter: Character) -> [UInt8]? {
        guard let ascii = letter.lowercased().first?.asciiValue, (0x61...0x7a).contains(ascii) else { return nil }
        return [ascii & 0x1f]
    }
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
    /// TLS certificate or handshake validation failed.
    case tlsFailed(String)
    /// The daemon refused a request and said why.
    case refused(String)
    /// A newer question replaced the one answered; nothing was typed.
    case promptChanged
    /// The Session is no longer waiting for an answer; nothing was typed.
    case notWaiting
    /// The control has no Apple push key, so it can't notify this iPhone.
    case pushNotConfigured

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
        case let .tlsFailed(host): "Could not verify a secure HTTPS connection to \(host)."
        case let .refused(reason): "The Machine refused: \(reason)."
        case .promptChanged: "The question changed. Look again before answering."
        case .notWaiting: "It isn't waiting for an answer any more."
        case .pushNotConfigured: "Your control has no Apple push key yet (docs/SETUP.md, \"iPhone notifications\")."
        }
    }
}
