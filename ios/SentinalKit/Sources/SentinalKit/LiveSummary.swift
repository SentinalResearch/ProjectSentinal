// What the Live Activity shows (ROADMAP 4.N, docs/TASKS.md F11), as a plain value.
//
// One activity for the whole control: how many terminals wait for the owner
// and how many run, and the first three of them. Its content is closed, as
// the design says (§3.4): state, name, Machine, start time, progress. Never
// output and never the question's text, which stays inside the app.
//
// Without the paid Developer Program the control cannot push updates, so the
// app updates the activity while it runs and marks it stale after a while.

import Foundation

public struct LiveCard: Codable, Hashable, Sendable, Identifiable {
    public let machineId: String
    public let sessionId: UInt64
    public let name: String
    public let machine: String
    /// The wire state: WAITING, STALLED or RUNNING.
    public let state: String
    public let startedAt: Timestamp
    /// "42%" or "step 3 of 8", when known.
    public let progress: String?

    public var id: String { "\(machineId)/\(sessionId)" }
    public var sessionState: SessionState { SessionState(wire: state) }

    /// `sentinal://session/<machine>/<id>`: opens this terminal's page.
    public var link: URL? { LiveSummary.link(machineId: machineId, sessionId: sessionId) }
}

public struct LiveSummary: Codable, Hashable, Sendable {
    public let waiting: Int
    public let running: Int
    public let cards: [LiveCard]

    public static let shown = 3

    public init(waiting: Int, running: Int, cards: [LiveCard]) {
        self.waiting = waiting; self.running = running; self.cards = cards
    }

    /// nil when nothing waits or runs: then there is no activity.
    /// Failed terminals are left out: they stay failed until hidden, and would keep it up for ever.
    public init?(overview: OverviewModel) {
        let waiting = overview.needs.filter { $0.state == .waiting || $0.state == .stalled }
        let running = overview.lanes.flatMap(\.rows).filter { $0.state == .running }
            .sorted { $0.startedAt > $1.startedAt }
        guard !waiting.isEmpty || !running.isEmpty else { return nil }
        self.waiting = waiting.count
        self.running = running.count
        self.cards = (waiting + running).prefix(Self.shown).map { row in
            LiveCard(machineId: row.key.machineId, sessionId: row.key.sessionId, name: row.name, machine: row.machineName,
                     state: row.state.wire, startedAt: row.startedAt, progress: row.percent.map { "\($0)%" })
        }
    }

    /// "2 waiting · 3 running"
    public var headline: String {
        [waiting > 0 ? "\(waiting) waiting" : nil, running > 0 ? "\(running) running" : nil]
            .compactMap { $0 }.joined(separator: " · ")
    }

    public static let scheme = "sentinal"

    public static func link(machineId: String, sessionId: UInt64) -> URL? {
        var parts = URLComponents()
        parts.scheme = scheme
        parts.host = "session"
        parts.path = "/" + machineId + "/" + String(sessionId)
        return parts.url
    }

    /// The terminal a `sentinal://session/<machine>/<id>` link names; anything else is nil.
    /// The link only opens a page: it never answers or types anything.
    public static func session(from url: URL) -> SessionKey? {
        guard url.scheme == scheme, url.host() == "session" else { return nil }
        let parts = url.pathComponents.filter { $0 != "/" }
        guard parts.count == 2, !parts[0].isEmpty, parts[0].count <= 128, let id = UInt64(parts[1]) else { return nil }
        return SessionKey(machineId: parts[0], sessionId: id)
    }
}
