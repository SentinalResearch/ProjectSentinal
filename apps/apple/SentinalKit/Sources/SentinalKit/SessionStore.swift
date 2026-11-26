import Foundation
import Observation

/// Where the live data comes from right now.
public enum ConnectionState: Sendable, Equatable {
    case idle
    case connecting
    case connected
    /// Lost; trying again in `retryIn` seconds.
    case reconnecting(retryIn: Int, reason: String)
    case failed(String)
}

/// Every Session the daemon told us about, kept live from `DaemonMessage`s.
/// Both feeds (live and mock) only call `apply`, so the UI cannot tell them apart.
@MainActor
@Observable
public final class SessionStore {
    public private(set) var sessions: [SessionID: LiveSession] = [:]
    public private(set) var machine: Machine?
    /// The latest pushed reading of the Machine's resources.
    public private(set) var metrics: MachineMetrics?
    /// Each Session's latest Command (`COMMAND_UPDATED`).
    public private(set) var commands: [SessionID: Command] = [:]
    /// Each Session's recent Events, oldest first, at most `eventLimit`.
    public private(set) var events: [SessionID: [Event]] = [:]
    static let eventLimit = 200
    public var connection: ConnectionState = .idle
    /// The latest `ERROR` message from the daemon.
    public private(set) var lastError: String?
    /// When anything last changed, for "updated 3 s ago".
    public private(set) var updatedAt: Date?

    public init() {}

    /// Folds one daemon message into the store.
    public func apply(_ message: DaemonMessage) {
        switch message {
        case .machine(let machine):
            self.machine = machine
        case .sessions(let list):
            var next: [SessionID: LiveSession] = [:]
            for session in list {
                var live = sessions[session.id] ?? LiveSession(session: session)
                live.session = session
                next[session.id] = live
            }
            sessions = next
        case .sessionUpdated(let session):
            var live = sessions[session.id] ?? LiveSession(session: session)
            if live.session.currentCommand != session.currentCommand { live.progress = nil }
            if session.state != .waiting { live.prompt = nil }
            live.session = session
            sessions[session.id] = live
        case .sessionsDeleted(let ids):
            for id in ids { sessions[id] = nil }
        case .event(let event):
            applyEvent(event)
        case .events(let events):
            for event in events.sorted(by: { $0.id < $1.id }) { applyEvent(event) }
        case .commandUpdated(let command):
            if let current = commands[command.sessionId], current.id > command.id { break }
            commands[command.sessionId] = command
        case .machineMetrics(let metrics):
            self.metrics = metrics
        case .error(let message):
            lastError = message
        case .history, .recipes, .chat, .machineDetails, .other:
            // Replies to one screen's request; the screen keeps them.
            return
        }
        updatedAt = Date()
    }

    /// Forgets everything, e.g. on sign out.
    public func reset() {
        sessions = [:]
        machine = nil
        metrics = nil
        commands = [:]
        events = [:]
        lastError = nil
        updatedAt = nil
        connection = .idle
    }

    private func applyEvent(_ event: Event) {
        var list = events[event.sessionId] ?? []
        if !list.contains(where: { $0.id == event.id }) {
            list.append(event)
            if list.count > Self.eventLimit { list.removeFirst(list.count - Self.eventLimit) }
            events[event.sessionId] = list
        }
        guard var live = sessions[event.sessionId] else { return }
        switch event.kind {
        case .progressUpdated(let progress): live.progress = progress
        case .commandStarted: live.progress = nil
        case .waitingForInput(let prompt): live.prompt = prompt
        default: return
        }
        sessions[event.sessionId] = live
    }

    // MARK: - What the views show

    /// Sessions the owner has not hidden, busiest and newest first.
    public var visible: [LiveSession] {
        sessions.values
            .filter { $0.session.dismissedAt == nil }
            .sorted { a, b in
                let ra = rank(a.state), rb = rank(b.state)
                return ra != rb ? ra < rb : a.session.updatedAt > b.session.updatedAt
            }
    }

    /// Hidden (dismissed) Sessions, newest first, as the web's Hidden page.
    public var hidden: [LiveSession] {
        sessions.values.filter { $0.session.dismissedAt != nil }
            .sorted { ($0.session.dismissedAt ?? 0) > ($1.session.dismissedAt ?? 0) }
    }

    /// Ungrouped Sessions whose Command finished, for the dashboard's Done list.
    public var done: [LiveSession] {
        ungrouped.filter { $0.state == .completed || $0.state == .interrupted }
    }

    /// Visible Sessions that are not part of a run.
    public var ungrouped: [LiveSession] { visible.filter { ($0.session.group ?? "").isEmpty } }

    /// Visible Sessions waiting on the owner.
    public var needingOwner: [LiveSession] { visible.filter(\.needsOwner) }

    /// What the dashboard's "N need you." counts, as the web's
    /// `needsAttention`: FAILED, WAITING or STALLED (and agents that say they
    /// are blocked or waiting), grouped or not.
    public var attention: [LiveSession] { visible.filter(\.needsAttention) }

    /// A machine lane's rows: ungrouped live work that does not need you.
    /// Finished Sessions leave the lane, as on the web (`onLane`).
    public var lane: [LiveSession] {
        ungrouped.filter { !$0.needsAttention && $0.state != .completed && $0.state != .interrupted }
    }

    /// Grouped Sessions as run cards.
    public var runs: [RunGroup] { runGroups(Array(sessions.values)) }

    public var summary: Summary { Summary(visible) }

    private func rank(_ state: SessionState) -> Int {
        switch state {
        case .waiting: return 0
        case .running, .stalled, .created: return 1
        case .failed: return 2
        case .idle: return 3
        default: return 4
        }
    }
}

/// The one-line status for the menu bar and a future Live Activity.
public struct Summary: Sendable, Equatable {
    public var running: Int
    public var needsOwner: Int
    public var failed: Int
    /// The longest time left among running Sessions.
    public var leftSecs: Int?

    public init(_ sessions: [LiveSession]) {
        let active = sessions.filter { $0.state == .running || $0.state == .stalled }
        running = active.count
        // The same rule as the dashboard's "N need you." (`needsAttention`).
        needsOwner = sessions.filter(\.needsAttention).count
        failed = sessions.filter { $0.state == .failed }.count
        leftSecs = active.compactMap(\.leftSecs).max()
    }

    /// "2 running · 1 needs you · 4 m left", or "All quiet".
    public var text: String {
        let parts = [
            running > 0 ? "\(running) running" : nil,
            needsOwner > 0 ? "\(needsOwner) \(needsOwner == 1 ? "needs" : "need") you" : nil,
            leftSecs.map { "\(shortDuration($0)) left" },
        ].compactMap { $0 }
        return parts.isEmpty ? "All quiet" : parts.joined(separator: " · ")
    }

    /// The shortest form, for a crowded menu bar: "2 · 1!".
    public var compact: String {
        if running == 0 && needsOwner == 0 { return "" }
        return needsOwner > 0 ? "\(running) · \(needsOwner)!" : "\(running)"
    }
}
