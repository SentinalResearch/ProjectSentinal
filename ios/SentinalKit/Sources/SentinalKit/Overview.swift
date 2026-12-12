// The Overview's rules, as plain values: what needs the owner, what runs on
// each Machine, and whether a waiting prompt can be answered with y / n.
// They follow the PWA (`web/src/data/actions.ts`, `PhoneOverview.tsx`).

import Foundation

/// A Session's address across Machines.
public struct SessionKey: Hashable, Sendable, CustomStringConvertible {
    public let machineId: String
    public let sessionId: UInt64

    public init(machineId: String, sessionId: UInt64) {
        self.machineId = machineId
        self.sessionId = sessionId
    }

    public var description: String { "\(machineId)/\(sessionId)" }
}

/// One Session as a row on the Overview or a Session screen.
public struct SessionRow: Hashable, Sendable, Identifiable {
    public let key: SessionKey
    public let name: String
    public let machineName: String
    public let state: SessionState
    public let capture: CaptureLevel
    public let canSendInput: Bool
    /// The question on screen, when the worker reported one (never in a push).
    public let prompt: String?
    /// Progress in whole percent, when known.
    public let percent: Int?
    public let exitCode: Int32?
    public let startedAt: Timestamp
    public let command: String?

    public var id: SessionKey { key }

    /// y and n are offered only for a yes-or-no question on a Session that takes input.
    public var canAnswerYesNo: Bool {
        state == .waiting && canSendInput && Answers.isYesNo(prompt)
    }
}

/// The rules for one-tap answers.
public enum Answers {
    /// `[y/N]`, `(Y/n)`, `[yes/no]`: a key and Enter answers it. A bare `(yes/no)` wants the word typed.
    public static func isYesNo(_ prompt: String?) -> Bool {
        guard let prompt else { return false }
        return prompt.range(of: #"\[\s*y(es)?\s*/\s*n(o)?\s*\]|\(\s*y\s*/\s*n\s*\)"#,
                            options: [.regularExpression, .caseInsensitive]) != nil
    }

    /// The bytes an answer sends: the key, then Enter.
    public static func bytes(for key: Character) -> String { "\(key)\r" }
}

/// A Machine's section on the Overview.
public struct MachineLane: Hashable, Sendable, Identifiable {
    public let machineId: String
    public let name: String
    public let online: Bool
    public let load: String
    public let rows: [SessionRow]

    public var id: String { machineId }
}

/// Everything the Overview shows, derived from one control snapshot.
public struct OverviewModel: Sendable {
    public let needs: [SessionRow]
    public let lanes: [MachineLane]
    public let sessionCount: Int
    public let onlineMachines: Int
    public let machines: [(id: String, name: String, online: Bool)]

    /// Builds the Overview. `prompts` are the questions the workers reported; `hidden` are rows the owner hid.
    public init(snapshot: ControlProjectionSnapshot, prompts: [SessionKey: String] = [:],
                hidden: Set<SessionKey> = [], machineFilter: String? = nil) {
        var needs: [SessionRow] = []
        var lanes: [MachineLane] = []
        var count = 0
        for machine in snapshot.machines {
            let online = machine.registryStatus == .online && machine.freshness != .offline
            let rows = machine.sessions.map { Self.row($0, machine: machine, prompt: prompts[SessionKey(machineId: machine.machineId, sessionId: $0.id)]) }
            let visible = zip(machine.sessions, rows).filter { session, row in session.dismissedAt == nil && !hidden.contains(row.key) }
            count += visible.count                                // what the lists show, not hidden or dismissed ones
            guard machineFilter == nil || machineFilter == machine.machineId else { continue }
            needs += visible.map(\.1).filter { Self.needsOwner($0.state) }
            let running = visible.map(\.1).filter { [.running, .idle, .created].contains($0.state) }
            lanes.append(MachineLane(machineId: machine.machineId, name: machine.displayName, online: online,
                                     load: Self.load(machine, online: online), rows: running))
        }
        self.needs = needs.sorted { a, b in
            let ra = Self.rank(a.state), rb = Self.rank(b.state)
            return ra != rb ? ra < rb : a.startedAt > b.startedAt
        }
        self.lanes = lanes
        self.sessionCount = count
        self.onlineMachines = snapshot.machines.filter { $0.registryStatus == .online && $0.freshness != .offline }.count
        self.machines = snapshot.machines.map { ($0.machineId, $0.displayName, $0.registryStatus == .online && $0.freshness != .offline) }
    }

    /// "5 need you." or "All quiet."
    public var headline: (count: Int?, words: String) {
        needs.isEmpty ? (nil, "All quiet.") : (needs.count, needs.count == 1 ? "needs you." : "need you.")
    }

    /// "13 sessions · 2 machines"
    public var summary: String {
        "\(sessionCount) session\(sessionCount == 1 ? "" : "s") · \(onlineMachines) machine\(onlineMachines == 1 ? "" : "s")"
    }

    /// FAILED > WAITING > STALLED, as the island's ticker orders them.
    static func rank(_ state: SessionState) -> Int {
        switch state {
        case .failed: 0
        case .waiting: 1
        case .stalled: 2
        default: 3
        }
    }

    static func needsOwner(_ state: SessionState) -> Bool {
        state == .failed || state == .waiting || state == .stalled
    }

    /// A Session's name: its title, else its running Command, else "Session N".
    public static func name(_ session: ProjectedSession) -> String {
        if let title = session.title?.trimmingCharacters(in: .whitespaces), !title.isEmpty { return title }
        if let label = session.currentCommandLabel, !label.isEmpty { return label }
        return "Session \(session.id)"
    }

    /// Progress from the worker's health, else from the latest PROGRESS Event with a total.
    public static func percent(_ session: ProjectedSession, events: [ProjectedEventSummary]) -> Int? {
        if let progress = session.health?.progress, let rounded = Self.clampedPercent(progress) { return rounded }
        let latest = events.filter { event in
            guard event.sessionId == session.id, case let .progress(_, total?, _) = event.facts else { return false }
            return total > 0
        }.max { $0.at < $1.at }
        if case let .progress(current, total?, _) = latest?.facts, total > 0 {
            return Self.clampedPercent(Double(current) / Double(total) * 100)
        }
        return nil
    }

    /// Safely converts a finite wire percentage to `Int` without trapping on NaN, infinity, or huge doubles.
    public static func clampedPercent(_ value: Double) -> Int? {
        guard value.isFinite else { return nil }
        return Int(min(max(value, 0), 1000).rounded())
    }

    /// One Session as a row, whatever its state.
    public static func row(_ session: ProjectedSession, machine: ControlProjectedMachine, prompt: String?) -> SessionRow {
        SessionRow(key: SessionKey(machineId: machine.machineId, sessionId: session.id), name: name(session),
                   machineName: machine.displayName, state: session.state, capture: session.capture,
                   canSendInput: session.capabilities.canSendInput, prompt: prompt,
                   percent: percent(session, events: machine.events), exitCode: session.exitCode,
                   startedAt: session.processStartedAt ?? session.createdAt, command: session.currentCommandLabel)
    }

    static func load(_ machine: ControlProjectedMachine, online: Bool) -> String {
        guard online else { return "offline" }
        guard let sample = machine.metrics.filter({ $0.scope == "MACHINE" }).max(by: { $0.at < $1.at }) else { return "" }
        if let gpu = sample.gpuPercent, let rounded = clampedPercent(gpu) { return "GPU \(rounded) %" }
        if let cpu = clampedPercent(sample.cpuPercent) { return "CPU \(cpu) %" }
        return ""
    }
}
