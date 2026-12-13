// Wire types the app reads, written by hand from `crates/protocol`.
// They mirror the JSON exactly (snake_case fields, SCREAMING_SNAKE_CASE enums)
// and are checked against `crates/protocol/tests/fixtures` by ContractTests.
// Enums keep values this build does not know as `.unknown` instead of failing,
// so a newer control never breaks an older app.

import Foundation

/// Unix milliseconds, as on the wire.
public typealias Timestamp = Int64

/// A wire enum that decodes an unknown value as `unknown(raw)`.
public protocol WireEnum: Codable, Hashable, Sendable {
    init(wire: String)
    var wire: String { get }
}

extension WireEnum {
    public init(from decoder: Decoder) throws {
        self.init(wire: try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(wire)
    }
}

/// The lifecycle state of a Session.
public enum SessionState: WireEnum {
    case created, idle, running, waiting, stalled, completed, failed, interrupted, disconnected
    case unknown(String)

    public init(wire: String) {
        switch wire {
        case "CREATED": self = .created
        case "IDLE": self = .idle
        case "RUNNING": self = .running
        case "WAITING": self = .waiting
        case "STALLED": self = .stalled
        case "COMPLETED": self = .completed
        case "FAILED": self = .failed
        case "INTERRUPTED": self = .interrupted
        case "DISCONNECTED": self = .disconnected
        default: self = .unknown(wire)
        }
    }

    public var wire: String {
        switch self {
        case .created: "CREATED"
        case .idle: "IDLE"
        case .running: "RUNNING"
        case .waiting: "WAITING"
        case .stalled: "STALLED"
        case .completed: "COMPLETED"
        case .failed: "FAILED"
        case .interrupted: "INTERRUPTED"
        case .disconnected: "DISCONNECTED"
        case .unknown(let raw): raw
        }
    }
}

/// How much of a Session the daemon captures.
public enum CaptureLevel: WireEnum {
    case full, commands, processLog, process
    case unknown(String)

    public init(wire: String) {
        switch wire {
        case "FULL": self = .full
        case "COMMANDS": self = .commands
        case "PROCESS_LOG": self = .processLog
        case "PROCESS": self = .process
        default: self = .unknown(wire)
        }
    }

    public var wire: String {
        switch self {
        case .full: "FULL"
        case .commands: "COMMANDS"
        case .processLog: "PROCESS_LOG"
        case .process: "PROCESS"
        case .unknown(let raw): raw
        }
    }
}

/// The control's view of a Machine's registration.
public enum RegistryStatus: WireEnum {
    case online, offline, disconnected, revoked
    case unknown(String)

    public init(wire: String) {
        switch wire {
        case "ONLINE": self = .online
        case "OFFLINE": self = .offline
        case "DISCONNECTED": self = .disconnected
        case "REVOKED": self = .revoked
        default: self = .unknown(wire)
        }
    }

    public var wire: String {
        switch self {
        case .online: "ONLINE"
        case .offline: "OFFLINE"
        case .disconnected: "DISCONNECTED"
        case .revoked: "REVOKED"
        case .unknown(let raw): raw
        }
    }
}

/// How fresh the control's copy of a Machine's projection is.
public enum ProjectionFreshness: WireEnum {
    case live, stale, offline, disconnected, authExpired, revoked
    case unknown(String)

    public init(wire: String) {
        switch wire {
        case "LIVE": self = .live
        case "STALE": self = .stale
        case "OFFLINE": self = .offline
        case "DISCONNECTED": self = .disconnected
        case "AUTH_EXPIRED": self = .authExpired
        case "REVOKED": self = .revoked
        default: self = .unknown(wire)
        }
    }

    public var wire: String {
        switch self {
        case .live: "LIVE"
        case .stale: "STALE"
        case .offline: "OFFLINE"
        case .disconnected: "DISCONNECTED"
        case .authExpired: "AUTH_EXPIRED"
        case .revoked: "REVOKED"
        case .unknown(let raw): raw
        }
    }
}

/// What a capture level allows, as projected by the worker.
public struct ProjectedCaptureCapabilities: Codable, Hashable, Sendable {
    public var canAttach: Bool
    public var canSendInput: Bool
    public var canResize: Bool
    public var canKillDaemonPty: Bool
    public var exposesCommands: Bool
    public var exposesTerminalOutput: Bool
    public var exposesLogOutput: Bool
    public var exposesMetrics: Bool

    enum CodingKeys: String, CodingKey {
        case canAttach = "can_attach", canSendInput = "can_send_input", canResize = "can_resize"
        case canKillDaemonPty = "can_kill_daemon_pty", exposesCommands = "exposes_commands"
        case exposesTerminalOutput = "exposes_terminal_output", exposesLogOutput = "exposes_log_output"
        case exposesMetrics = "exposes_metrics"
    }

    public init(full: Bool) {
        canAttach = full; canSendInput = full; canResize = full; canKillDaemonPty = full
        exposesCommands = true; exposesTerminalOutput = full; exposesLogOutput = false; exposesMetrics = true
    }
}

/// A worker's derived health summary for a Session.
public struct ProjectedHealth: Codable, Hashable, Sendable {
    /// Progress in percent, when known.
    public var progress: Double?
    public var overall: String
    public var errors: UInt32

    public init(progress: Double?, overall: String = "HEALTHY", errors: UInt32 = 0) {
        self.progress = progress; self.overall = overall; self.errors = errors
    }
}

/// A privacy-minimized Session as the control's read model holds it.
public struct ProjectedSession: Codable, Hashable, Sendable, Identifiable {
    public var id: UInt64
    public var continuedFrom: UInt64?
    public var title: String?
    public var state: SessionState
    public var origin: String
    public var capture: CaptureLevel
    public var capabilities: ProjectedCaptureCapabilities
    public var health: ProjectedHealth?
    public var createdAt: Timestamp
    public var updatedAt: Timestamp
    public var finishedAt: Timestamp?
    public var exitCode: Int32?
    public var dismissedAt: Timestamp?
    public var group: String?
    public var currentCommandLabel: String?
    public var processStartedAt: Timestamp?
    /// The AI coding agent Sentinal recognised here (6.1): closed codes and numbers only.
    public var codingAgent: CodingAgentSummary?
    /// What an agent running here last reported about itself (6.4, 6.5).
    public var agentState: AgentReportedState?

    enum CodingKeys: String, CodingKey {
        case id, title, state, origin, capture, capabilities, health, group
        case continuedFrom = "continued_from", createdAt = "created_at", updatedAt = "updated_at"
        case finishedAt = "finished_at", exitCode = "exit_code", dismissedAt = "dismissed_at"
        case currentCommandLabel = "current_command_label", processStartedAt = "process_started_at"
        case codingAgent = "coding_agent", agentState = "agent_state"
    }

    public init(id: UInt64, title: String?, state: SessionState, capture: CaptureLevel = .full,
                health: ProjectedHealth? = nil, createdAt: Timestamp, updatedAt: Timestamp,
                exitCode: Int32? = nil, currentCommandLabel: String? = nil) {
        self.id = id; self.continuedFrom = nil; self.title = title; self.state = state; self.origin = "WATCH"
        self.capture = capture; self.capabilities = ProjectedCaptureCapabilities(full: capture == .full)
        self.health = health; self.createdAt = createdAt; self.updatedAt = updatedAt; self.finishedAt = nil
        self.exitCode = exitCode; self.dismissedAt = nil; self.group = nil
        self.currentCommandLabel = currentCommandLabel; self.processStartedAt = createdAt
        self.codingAgent = nil; self.agentState = nil
    }
}

/// What Sentinal knows about the agent in a Session (`CodingAgentSummary`).
public struct CodingAgentSummary: Codable, Hashable, Sendable {
    /// CLAUDE, CODEX, AIDER, GEMINI, VIBE, ANTIGRAVITY; kept as sent so a new one still shows.
    public var agent: String
    /// Working on a turn now.
    public var working: Bool
    public var toolUses: UInt32
    public var tokens: UInt64?
    public var costUsd: Double?

    enum CodingKeys: String, CodingKey { case agent, working, tokens; case toolUses = "tool_uses", costUsd = "cost_usd" }

    public init(agent: String, working: Bool, toolUses: UInt32 = 0, tokens: UInt64? = nil, costUsd: Double? = nil) {
        self.agent = agent; self.working = working; self.toolUses = toolUses; self.tokens = tokens; self.costUsd = costUsd
    }
}

/// The latest state an agent reported for its own Session (`AgentReportedState`).
public struct AgentReportedState: Codable, Hashable, Sendable {
    /// WORKING, BLOCKED, WAITING or DONE.
    public var status: String
    public var detail: String?
    public var task: String?
    public var step: UInt32?
    public var steps: UInt32?
    public var etaSecs: UInt64?
    public var taskStartedAt: Timestamp?
    public var estimatedLeftSecs: UInt64?
    public var reportedAt: Timestamp

    enum CodingKeys: String, CodingKey {
        case status, detail, task, step, steps
        case etaSecs = "eta_secs", taskStartedAt = "task_started_at", estimatedLeftSecs = "estimated_left_secs", reportedAt = "reported_at"
    }

    public init(status: String, detail: String? = nil, task: String? = nil, step: UInt32? = nil, steps: UInt32? = nil,
                etaSecs: UInt64? = nil, taskStartedAt: Timestamp? = nil, estimatedLeftSecs: UInt64? = nil, reportedAt: Timestamp) {
        self.status = status; self.detail = detail; self.task = task; self.step = step; self.steps = steps
        self.etaSecs = etaSecs; self.taskStartedAt = taskStartedAt; self.estimatedLeftSecs = estimatedLeftSecs; self.reportedAt = reportedAt
    }

    /// Seconds left at `reportedAt`: Sentinal's estimate from the pace of steps, else the agent's own guess.
    public var leftSecs: UInt64? { estimatedLeftSecs ?? etaSecs }
}

/// The closed, output-free facts of a projected Event, tagged by `category`.
public enum ProjectedEventFacts: Codable, Hashable, Sendable {
    case commandFinished(exitCode: Int32, durationMs: UInt64)
    case progress(current: UInt64, total: UInt64?, unit: String)
    case waiting
    case stalled(silentForMs: UInt64)
    case error
    case checkpoint
    case other(category: String)

    enum CodingKeys: String, CodingKey {
        case category, current, total, unit
        case exitCode = "exit_code", durationMs = "duration_ms", silentForMs = "silent_for_ms"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let category = try c.decode(String.self, forKey: .category)
        switch category {
        case "COMMAND_FINISHED":
            self = .commandFinished(exitCode: try c.decode(Int32.self, forKey: .exitCode),
                                    durationMs: try c.decode(UInt64.self, forKey: .durationMs))
        case "PROGRESS":
            self = .progress(current: try c.decode(UInt64.self, forKey: .current),
                             total: try c.decodeIfPresent(UInt64.self, forKey: .total),
                             unit: try c.decode(String.self, forKey: .unit))
        case "WAITING": self = .waiting
        case "STALLED": self = .stalled(silentForMs: try c.decode(UInt64.self, forKey: .silentForMs))
        case "ERROR": self = .error
        case "CHECKPOINT": self = .checkpoint
        default: self = .other(category: category)
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .commandFinished(exitCode, durationMs):
            try c.encode("COMMAND_FINISHED", forKey: .category)
            try c.encode(exitCode, forKey: .exitCode); try c.encode(durationMs, forKey: .durationMs)
        case let .progress(current, total, unit):
            try c.encode("PROGRESS", forKey: .category)
            try c.encode(current, forKey: .current); try c.encode(total, forKey: .total); try c.encode(unit, forKey: .unit)
        case .waiting: try c.encode("WAITING", forKey: .category)
        case let .stalled(silentForMs):
            try c.encode("STALLED", forKey: .category); try c.encode(silentForMs, forKey: .silentForMs)
        case .error: try c.encode("ERROR", forKey: .category)
        case .checkpoint: try c.encode("CHECKPOINT", forKey: .category)
        case let .other(category): try c.encode(category, forKey: .category)
        }
    }
}

/// One projected Event: never output, only closed facts.
public struct ProjectedEventSummary: Codable, Hashable, Sendable, Identifiable {
    public var id: UInt64
    public var sessionId: UInt64
    public var at: Timestamp
    public var facts: ProjectedEventFacts

    enum CodingKeys: String, CodingKey {
        case id, at, facts
        case sessionId = "session_id"
    }

    public init(id: UInt64, sessionId: UInt64, at: Timestamp, facts: ProjectedEventFacts) {
        self.id = id; self.sessionId = sessionId; self.at = at; self.facts = facts
    }
}

/// One Metrics sample for a Machine or a Session.
public struct ProjectedMetrics: Codable, Hashable, Sendable {
    public var scope: String
    public var sessionId: UInt64?
    public var at: Timestamp
    public var cpuPercent: Double
    public var ramUsedBytes: UInt64?
    public var ramTotalBytes: UInt64?
    public var gpuPercent: Double?
    public var vramUsedBytes: UInt64?
    public var vramTotalBytes: UInt64?

    enum CodingKeys: String, CodingKey {
        case scope, at
        case sessionId = "session_id", cpuPercent = "cpu_percent", gpuPercent = "gpu_percent"
        case ramUsedBytes = "ram_used_bytes", ramTotalBytes = "ram_total_bytes"
        case vramUsedBytes = "vram_used_bytes", vramTotalBytes = "vram_total_bytes"
    }

    public init(scope: String = "MACHINE", sessionId: UInt64? = nil, at: Timestamp, cpuPercent: Double, gpuPercent: Double? = nil,
                ramUsedBytes: UInt64? = nil, ramTotalBytes: UInt64? = nil, vramUsedBytes: UInt64? = nil, vramTotalBytes: UInt64? = nil) {
        self.scope = scope; self.sessionId = sessionId; self.at = at; self.cpuPercent = cpuPercent; self.gpuPercent = gpuPercent
        self.ramUsedBytes = ramUsedBytes; self.ramTotalBytes = ramTotalBytes; self.vramUsedBytes = vramUsedBytes; self.vramTotalBytes = vramTotalBytes
    }
}

/// A Machine in the control's read model, with its last-known Sessions.
public struct ControlProjectedMachine: Codable, Hashable, Sendable, Identifiable {
    public var machineId: String
    public var displayName: String
    public var registryStatus: RegistryStatus
    public var freshness: ProjectionFreshness
    public var lastSeen: Timestamp?
    public var sessions: [ProjectedSession]
    public var events: [ProjectedEventSummary]
    public var metrics: [ProjectedMetrics]
    /// False for a Machine whose worker does not upload a projection (an older one, or the read
    /// model is off): its Sessions must be asked for directly (LIST_SESSIONS), as the PWA does.
    public var projectionAvailable: Bool
    /// Sessions the bounded snapshot left out.
    public var omittedSessions: UInt32

    public var id: String { machineId }

    /// The Session list here is not the whole story: ask the Machine itself.
    public var needsDirectSessionList: Bool { !projectionAvailable || omittedSessions > 0 }

    enum CodingKeys: String, CodingKey {
        case sessions, events, metrics, freshness
        case machineId = "machine_id", displayName = "display_name"
        case registryStatus = "registry_status", lastSeen = "last_seen"
        case projectionAvailable = "projection_available", omittedSessions = "omitted_sessions"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        machineId = try c.decode(String.self, forKey: .machineId)
        displayName = try c.decode(String.self, forKey: .displayName)
        registryStatus = try c.decode(RegistryStatus.self, forKey: .registryStatus)
        freshness = try c.decode(ProjectionFreshness.self, forKey: .freshness)
        lastSeen = try c.decodeIfPresent(Timestamp.self, forKey: .lastSeen)
        sessions = try c.decode([ProjectedSession].self, forKey: .sessions)
        events = try c.decode([ProjectedEventSummary].self, forKey: .events)
        metrics = try c.decode([ProjectedMetrics].self, forKey: .metrics)
        projectionAvailable = try c.decodeIfPresent(Bool.self, forKey: .projectionAvailable) ?? true
        omittedSessions = try c.decodeIfPresent(UInt32.self, forKey: .omittedSessions) ?? 0
    }

    public init(machineId: String, displayName: String, registryStatus: RegistryStatus, freshness: ProjectionFreshness,
                lastSeen: Timestamp?, sessions: [ProjectedSession], events: [ProjectedEventSummary], metrics: [ProjectedMetrics]) {
        self.machineId = machineId; self.displayName = displayName; self.registryStatus = registryStatus
        self.freshness = freshness; self.lastSeen = lastSeen; self.sessions = sessions; self.events = events; self.metrics = metrics
        self.projectionAvailable = true; self.omittedSessions = 0
    }
}

/// The control's bounded dashboard snapshot (`GET /api/v1/control/snapshot`).
public struct ControlProjectionSnapshot: Codable, Hashable, Sendable {
    public var schemaVersion: UInt16
    /// The control's own Machine, whose Sessions use `/api/v1/ws`.
    public var controlMachineId: String?
    public var viewRevision: UInt64
    public var generatedAt: Timestamp
    public var machines: [ControlProjectedMachine]
    public var truncated: Bool

    enum CodingKeys: String, CodingKey {
        case machines, truncated
        case schemaVersion = "schema_version", viewRevision = "view_revision", generatedAt = "generated_at"
        case controlMachineId = "control_machine_id"
    }

    public init(schemaVersion: UInt16 = 1, controlMachineId: String? = nil, viewRevision: UInt64, generatedAt: Timestamp,
                machines: [ControlProjectedMachine], truncated: Bool = false) {
        self.schemaVersion = schemaVersion; self.controlMachineId = controlMachineId; self.viewRevision = viewRevision; self.generatedAt = generatedAt
        self.machines = machines; self.truncated = truncated
    }
}

/// A Session as its owning Machine reports it (`LIST_SESSIONS`, `SESSION_UPDATED`).
public struct MachineSession: Decodable, Sendable, Equatable {
    public let id: UInt64
    public let machineId: String
    public let title: String?
    public let cwd: String?
    public let state: SessionState
    public let origin: String
    public let capture: CaptureLevel
    public let exitCode: Int32?
    public let processStartedAt: Timestamp?
    public let createdAt: Timestamp
    public let updatedAt: Timestamp
    public var dismissedAt: Timestamp? = nil
    public var codingAgent: CodingAgentSummary? = nil
    public var agentState: AgentReportedState? = nil

    enum CodingKeys: String, CodingKey {
        case id, title, cwd, state, origin, capture
        case machineId = "machine_id", exitCode = "exit_code", processStartedAt = "process_started_at"
        case createdAt = "created_at", updatedAt = "updated_at", dismissedAt = "dismissed_at"
        case codingAgent = "coding_agent", agentState = "agent_state"
    }

    /// The same Session in the shape the dashboard uses; capabilities follow its capture level.
    public var projected: ProjectedSession {
        var session = ProjectedSession(id: id, title: title, state: state, capture: capture, createdAt: createdAt,
                                       updatedAt: updatedAt, exitCode: exitCode)
        session.origin = origin
        session.processStartedAt = processStartedAt
        session.dismissedAt = dismissedAt
        session.codingAgent = codingAgent
        session.agentState = agentState
        return session
    }
}
