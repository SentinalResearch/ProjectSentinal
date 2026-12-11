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

    enum CodingKeys: String, CodingKey {
        case id, title, state, origin, capture, capabilities, health, group
        case continuedFrom = "continued_from", createdAt = "created_at", updatedAt = "updated_at"
        case finishedAt = "finished_at", exitCode = "exit_code", dismissedAt = "dismissed_at"
        case currentCommandLabel = "current_command_label", processStartedAt = "process_started_at"
    }

    public init(id: UInt64, title: String?, state: SessionState, capture: CaptureLevel = .full,
                health: ProjectedHealth? = nil, createdAt: Timestamp, updatedAt: Timestamp,
                exitCode: Int32? = nil, currentCommandLabel: String? = nil) {
        self.id = id; self.continuedFrom = nil; self.title = title; self.state = state; self.origin = "WATCH"
        self.capture = capture; self.capabilities = ProjectedCaptureCapabilities(full: capture == .full)
        self.health = health; self.createdAt = createdAt; self.updatedAt = updatedAt; self.finishedAt = nil
        self.exitCode = exitCode; self.dismissedAt = nil; self.group = nil
        self.currentCommandLabel = currentCommandLabel; self.processStartedAt = createdAt
    }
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
    public var gpuPercent: Double?

    enum CodingKeys: String, CodingKey {
        case scope, at
        case sessionId = "session_id", cpuPercent = "cpu_percent", gpuPercent = "gpu_percent"
    }

    public init(scope: String = "MACHINE", sessionId: UInt64? = nil, at: Timestamp, cpuPercent: Double, gpuPercent: Double? = nil) {
        self.scope = scope; self.sessionId = sessionId; self.at = at; self.cpuPercent = cpuPercent; self.gpuPercent = gpuPercent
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

    public var id: String { machineId }

    enum CodingKeys: String, CodingKey {
        case sessions, events, metrics, freshness
        case machineId = "machine_id", displayName = "display_name"
        case registryStatus = "registry_status", lastSeen = "last_seen"
    }

    public init(machineId: String, displayName: String, registryStatus: RegistryStatus, freshness: ProjectionFreshness,
                lastSeen: Timestamp?, sessions: [ProjectedSession], events: [ProjectedEventSummary], metrics: [ProjectedMetrics]) {
        self.machineId = machineId; self.displayName = displayName; self.registryStatus = registryStatus
        self.freshness = freshness; self.lastSeen = lastSeen; self.sessions = sessions; self.events = events; self.metrics = metrics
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
