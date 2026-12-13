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
    /// One line about the AI agent running here ("Claude · step 3 of 8 · migrate tests"), when there is one.
    public var agent: String? = nil
    /// The agent says it is blocked, or waits on the owner.
    public var agentNeedsYou = false
    /// How far it has got, when it says (the Live Activity's bars).
    public var progress: LiveProgress? = nil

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
                   startedAt: session.processStartedAt ?? session.createdAt, command: session.currentCommandLabel,
                   agent: AgentLine.text(session), agentNeedsYou: AgentLine.needsYou(session),
                   progress: LiveProgress.make(percent: percent(session, events: machine.events), agent: session.agentState))
    }

    static func load(_ machine: ControlProjectedMachine, online: Bool) -> String {
        guard online else { return "offline" }
        guard let sample = machine.metrics.filter({ $0.scope == "MACHINE" }).max(by: { $0.at < $1.at }) else { return "" }
        if let gpu = sample.gpuPercent, let rounded = clampedPercent(gpu) { return "GPU \(rounded) %" }
        if let cpu = clampedPercent(sample.cpuPercent) { return "CPU \(cpu) %" }
        return ""
    }
}

/// How the app says what an AI agent is doing, after the web app's `agentState.ts`.
public enum AgentLine {
    /// "Claude", "Codex"…, from the closed code.
    public static func name(_ code: String) -> String {
        switch code {
        case "CLAUDE": "Claude"
        case "CODEX": "Codex"
        case "AIDER": "Aider"
        case "GEMINI": "Gemini"
        case "VIBE": "Vibe"
        case "ANTIGRAVITY": "Antigravity"
        default: code.capitalized
        }
    }

    /// "Claude · blocked · needs approval for cargo test", "Agent · step 3 of 8 · migrate tests", or nil without an agent.
    public static func text(_ session: ProjectedSession) -> String? {
        let who = session.codingAgent.map { name($0.agent) } ?? "Agent"
        if let state = session.agentState {
            var parts = [who, state.status.lowercased()]
            if let step = state.step { parts.append(state.steps.map { "step \(step) of \($0)" } ?? "step \(step)") }
            if let task = state.task, !task.isEmpty { parts.append(task) }
            if state.status == "BLOCKED" || state.status == "WAITING", let detail = state.detail, !detail.isEmpty { parts.append(detail) }
            if let left = state.leftSecs, state.status == "WORKING" { parts.append("about \(duration(left)) left") }
            return parts.joined(separator: " · ")
        }
        guard let agent = session.codingAgent else { return nil }
        var parts = [who, agent.working ? "working" : "idle"]
        if agent.toolUses > 0 { parts.append("\(agent.toolUses) tool \(agent.toolUses == 1 ? "call" : "calls")") }
        return parts.joined(separator: " · ")
    }

    /// The agent reported itself blocked or waiting.
    public static func needsYou(_ session: ProjectedSession) -> Bool {
        ["BLOCKED", "WAITING"].contains(session.agentState?.status ?? "")
    }

    /// "45 s", "12 m", "2 h 5 m".
    public static func duration(_ secs: UInt64) -> String {
        if secs < 60 { return "\(secs) s" }
        let minutes = Int((Double(secs) / 60).rounded())
        if minutes < 60 { return "\(minutes) m" }
        return minutes % 60 == 0 ? "\(minutes / 60) h" : "\(minutes / 60) h \(minutes % 60) m"
    }
}
