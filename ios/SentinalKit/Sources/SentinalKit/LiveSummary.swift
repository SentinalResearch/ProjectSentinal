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

/// How far a terminal has got, when it says: a percent its Machine reports, or an AI agent's
/// step N of M and the time it expects to need. Never guessed: without these there is no bar.
public struct LiveProgress: Codable, Hashable, Sendable {
    /// 0 through 100.
    public var percent: Int?
    public var step: UInt32?
    public var steps: UInt32?
    /// When the estimate says it ends, and when that estimate's span began; the lock screen
    /// can fill a bar between the two on its own, with no update from the app.
    public var startsAt: Timestamp?
    public var endsAt: Timestamp?
    /// The agent's task ("migrate tests").
    public var task: String?

    public init(percent: Int? = nil, step: UInt32? = nil, steps: UInt32? = nil,
                startsAt: Timestamp? = nil, endsAt: Timestamp? = nil, task: String? = nil) {
        self.percent = percent; self.step = step; self.steps = steps
        self.startsAt = startsAt; self.endsAt = endsAt; self.task = task
    }

    /// 0…1 when a percent or a step count says so.
    public var fraction: Double? {
        if let percent { return Double(min(max(percent, 0), 100)) / 100 }
        if let step, let steps, steps > 0 { return Double(min(step, steps)) / Double(steps) }
        return nil
    }

    /// Steps drawn as segments: an agent's plan, not a percent.
    public var segmented: Bool { percent == nil && step != nil && (steps ?? 0) > 0 && (steps ?? 0) <= 12 }

    /// A time span the bar can fill by itself.
    public var span: ClosedRange<Date>? {
        guard let startsAt, let endsAt, endsAt > startsAt else { return nil }
        return Date(timeIntervalSince1970: TimeInterval(startsAt) / 1000)...Date(timeIntervalSince1970: TimeInterval(endsAt) / 1000)
    }

    /// From what a Session reports: its percent, else its agent's steps and estimate.
    public static func make(percent: Int?, agent: AgentReportedState?) -> LiveProgress? {
        var progress = LiveProgress(percent: percent.map { min(max($0, 0), 100) })
        if let agent, agent.status == "WORKING" || agent.status == "BLOCKED" || agent.status == "WAITING" {
            progress.step = agent.step
            progress.steps = agent.steps
            progress.task = agent.task.flatMap { $0.isEmpty ? nil : $0 }
            if let left = agent.leftSecs, left > 0, agent.status == "WORKING" {
                progress.startsAt = agent.taskStartedAt ?? agent.reportedAt
                progress.endsAt = agent.reportedAt + Int64(left) * 1000
            }
        }
        let empty = progress.percent == nil && progress.step == nil && progress.span == nil && progress.task == nil
        return empty ? nil : progress
    }
}

public struct LiveCard: Codable, Hashable, Sendable, Identifiable {
    public let machineId: String
    public let sessionId: UInt64
    public let name: String
    public let machine: String
    /// The wire state: WAITING, STALLED or RUNNING.
    public let state: String
    public let startedAt: Timestamp
    /// How far it has got, when it says.
    public let progress: LiveProgress?

    public var id: String { "\(machineId)/\(sessionId)" }
    public var sessionState: SessionState { SessionState(wire: state) }

    /// `sentinal://session/<machine>/<id>`: opens this terminal's page.
    public var link: URL? { LiveSummary.link(machineId: machineId, sessionId: sessionId) }
}

/// The lock screen's layout, chosen in Settings: one terminal large, or the first three as a list.
public enum LiveLayout: String, Codable, Hashable, Sendable, CaseIterable {
    case focus, list
}

public struct LiveSummary: Codable, Hashable, Sendable {
    public let waiting: Int
    public let running: Int
    public let cards: [LiveCard]
    /// Carried in the content because the extension cannot read the app's settings.
    public var layout: LiveLayout = .focus
    /// The app's Appearance: "light" or "dark", or nil to follow iOS.
    public var appearance: String? = nil

    public static let shown = 3

    public init(waiting: Int, running: Int, cards: [LiveCard], layout: LiveLayout = .focus) {
        self.waiting = waiting; self.running = running; self.cards = cards; self.layout = layout
    }

    enum CodingKeys: String, CodingKey { case waiting, running, cards, layout, appearance }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        waiting = try c.decode(Int.self, forKey: .waiting)
        running = try c.decode(Int.self, forKey: .running)
        cards = try c.decode([LiveCard].self, forKey: .cards)
        layout = try c.decodeIfPresent(LiveLayout.self, forKey: .layout) ?? .focus
        appearance = try c.decodeIfPresent(String.self, forKey: .appearance)
    }

    /// What the Focus layout and the Dynamic Island show large: the first card (a question first).
    public var focus: LiveCard? { cards.first }

    /// nil when nothing waits or runs: then there is no activity.
    /// Failed terminals are left out: they stay failed until hidden, and would keep it up for ever.
    public init?(overview: OverviewModel, layout: LiveLayout = .focus, appearance: String? = nil) {
        let waiting = overview.needs.filter { $0.state == .waiting || $0.state == .stalled }
        let running = overview.lanes.flatMap(\.rows).filter { $0.state == .running }
            .sorted { $0.startedAt > $1.startedAt }
        guard !waiting.isEmpty || !running.isEmpty else { return nil }
        self.waiting = waiting.count
        self.running = running.count
        self.cards = (waiting + running).prefix(Self.shown).map { row in
            LiveCard(machineId: row.key.machineId, sessionId: row.key.sessionId, name: row.name, machine: row.machineName,
                     state: row.state.wire, startedAt: row.startedAt, progress: row.progress)
        }
        self.layout = layout
        self.appearance = appearance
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
