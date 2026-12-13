// Autocomplete for the compose line (protocol 5.A, `crates/protocol` complete.rs).
//
// The owning Machine ranks the Command lines that start with what is typed,
// from its own history (frecency, this directory and project, success). The
// app only shows them: a tap puts the line in the field, and nothing is sent
// until the owner sends it. A suggestion is history text, never run here.

import Foundation

/// One ranked completion, as the Machine sends it (best first).
public struct Completion: Decodable, Sendable, Hashable, Identifiable {
    public let text: String
    /// HISTORY or RECIPE.
    public let source: String
    public let count: UInt32
    public let lastAt: Timestamp?
    public let lastExit: Int32?
    public let score: Double

    public var id: String { text }
    public var failedLast: Bool { (lastExit ?? 0) != 0 }

    enum CodingKeys: String, CodingKey { case text, source, count, score; case lastAt = "last_at", lastExit = "last_exit" }

    public init(text: String, source: String = "HISTORY", count: UInt32 = 1, lastAt: Timestamp? = nil, lastExit: Int32? = 0, score: Double = 1) {
        self.text = text; self.source = source; self.count = count; self.lastAt = lastAt; self.lastExit = lastExit; self.score = score
    }
}

/// The last answer, kept so typing more letters filters it here instead of asking again.
public struct CompletionCache: Sendable {
    /// Asked for at once; the protocol allows 20.
    public static let limit: UInt32 = 20
    /// Shown above the compose line.
    public static let shown = 3

    public private(set) var prefix: String?
    public private(set) var completions: [Completion] = []

    public init() {}

    /// The answer for `prefix` without asking, when the cached one already holds every match:
    /// a longer prefix only narrows a list that was not cut at the limit.
    public func answer(for prefix: String) -> [Completion]? {
        guard let cached = self.prefix, prefix.hasPrefix(cached) else { return nil }
        guard prefix == cached || completions.count < Int(Self.limit) else { return nil }
        return completions.filter { $0.text.hasPrefix(prefix) }
    }

    public mutating func store(_ completions: [Completion], for prefix: String) {
        self.prefix = prefix
        self.completions = completions
    }

    /// What the strip shows: up to three, not the line already typed.
    public static func suggestions(_ completions: [Completion], typed: String) -> [Completion] {
        Array(completions.filter { $0.text != typed && $0.text.hasPrefix(typed) }.prefix(shown))
    }
}

extension ControlClient {
    /// Ranked Command lines on the Session's Machine that start with `prefix`.
    public func complete(_ prefix: String, sessionId: UInt64, includeFailed: Bool, machineId: String,
                         controlMachineId: String?, token: String) async throws -> [Completion] {
        try await request(.complete(sessionId: sessionId, prefix: prefix, includeFailed: includeFailed, limit: CompletionCache.limit),
                          machineId: machineId, controlMachineId: controlMachineId, token: token, timeout: .seconds(4)) { message in
            if case let .completions(list) = message { return list }
            return nil
        }
    }
}
