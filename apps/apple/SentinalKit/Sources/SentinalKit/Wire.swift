import Foundation

// The daemon's wire types, by hand, from `crates/protocol/src/` (generated
// TypeScript in `web/src/protocol/` is the easiest place to read them).
// Only the fields the apps use are here; unknown fields are ignored and
// unknown enum values decode as `.unknown`, so a newer daemon never breaks
// an older app. Field names arrive snake_case and are converted by
// `Wire.decoder`.

/// A Session's ID, unique on its Machine.
public typealias SessionID = Int
/// Unix milliseconds.
public typealias Timestamp = Int64

/// A versioned wrapper around every WebSocket frame and REST reply.
public struct Envelope<Payload: Sendable>: Sendable {
    public var version: Int
    public var payload: Payload

    public init(_ payload: Payload, version: Int = Wire.protocolVersion) {
        self.version = version
        self.payload = payload
    }
}

extension Envelope: Decodable where Payload: Decodable {}
extension Envelope: Encodable where Payload: Encodable {}

/// Encoders and decoders set up for the daemon's JSON.
public enum Wire {
    /// The protocol version this app speaks.
    public static let protocolVersion = 1

    public static var decoder: JSONDecoder {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }

    public static var encoder: JSONEncoder {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = [.sortedKeys]
        return encoder
    }
}

/// A Session's lifecycle state.
public enum SessionState: String, Codable, Sendable, CaseIterable {
    case created = "CREATED", idle = "IDLE", running = "RUNNING", waiting = "WAITING"
    case stalled = "STALLED", completed = "COMPLETED", failed = "FAILED"
    case interrupted = "INTERRUPTED", disconnected = "DISCONNECTED", unknown

    public init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        self = SessionState(rawValue: raw) ?? .unknown
    }

    /// The Session's Command has ended for good.
    public var isFinished: Bool { [.completed, .failed, .interrupted].contains(self) }
}

/// The overall result of a Session's deterministic Health.
public enum HealthOverall: String, Codable, Sendable {
    case healthy = "HEALTHY", warning = "WARNING", possiblyStalled = "POSSIBLY_STALLED"
    case failed = "FAILED", unknown

    public init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        self = HealthOverall(rawValue: raw) ?? .unknown
    }
}

/// The watcher's rule-based Health for one Session.
public struct Health: Codable, Sendable, Hashable {
    /// 0–100 when the output shows a percentage.
    public var progress: Double?
    public var errors: Int?
    public var overall: HealthOverall
    public var evidence: [String]?
}

/// What an agent last reported about itself (`sentinal agent report`).
public struct AgentReportedState: Codable, Sendable, Hashable {
    public enum Status: String, Codable, Sendable {
        case working = "WORKING", blocked = "BLOCKED", waiting = "WAITING", done = "DONE", unknown

        public init(from decoder: Decoder) throws {
            let raw = try decoder.singleValueContainer().decode(String.self)
            self = Status(rawValue: raw) ?? .unknown
        }
    }

    public var status: Status
    public var detail: String?
    public var task: String?
    public var step: Int?
    public var steps: Int?
    public var etaSecs: Int?
    public var estimatedLeftSecs: Int?
    public var reportedAt: Timestamp?
}

/// The AI coding agent a Session's Command started, if any.
public struct CodingAgentSummary: Codable, Sendable, Hashable {
    /// `CLAUDE`, `CODEX`, `AIDER`, …
    public var agent: String
    public var working: Bool?
}

/// The time left for a running Command, and what it rests on (B1).
public struct ProgressEstimate: Codable, Sendable, Hashable {
    public enum Basis: String, Codable, Sendable {
        case counts = "COUNTS", history = "HISTORY", unknown

        public init(from decoder: Decoder) throws {
            let raw = try decoder.singleValueContainer().decode(String.self)
            self = Basis(rawValue: raw) ?? .unknown
        }
    }

    public enum Confidence: String, Codable, Sendable {
        case low = "LOW", medium = "MEDIUM", high = "HIGH", unknown

        public init(from decoder: Decoder) throws {
            let raw = try decoder.singleValueContainer().decode(String.self)
            self = Confidence(rawValue: raw) ?? .unknown
        }
    }

    public var basis: Basis
    public var confidence: Confidence
    public var leftSecs: Int?
    public var perMinute: Double?
    public var lastProgressAt: Timestamp?
    /// Set when the counts have not moved for far longer than usual.
    public var stalledSecs: Int?
    public var typicalSecs: Int?
    public var runs: Int?
    public var longerThanUsual: Bool?

    public init(
        basis: Basis, confidence: Confidence, leftSecs: Int? = nil, perMinute: Double? = nil,
        stalledSecs: Int? = nil, typicalSecs: Int? = nil, runs: Int? = nil, longerThanUsual: Bool? = nil
    ) {
        self.basis = basis
        self.confidence = confidence
        self.leftSecs = leftSecs
        self.perMinute = perMinute
        self.stalledSecs = stalledSecs
        self.typicalSecs = typicalSecs
        self.runs = runs
        self.longerThanUsual = longerThanUsual
    }
}

/// A persistent terminal on one Machine.
public struct Session: Codable, Sendable, Hashable, Identifiable {
    public var id: SessionID
    public var machineId: String
    public var title: String?
    public var cwd: String
    public var state: SessionState
    public var currentCommand: Int?
    public var processStartedAt: Timestamp?
    public var exitCode: Int?
    public var health: Health?
    public var codingAgent: CodingAgentSummary?
    public var agentState: AgentReportedState?
    public var estimate: ProgressEstimate?
    /// A path like `layout-tests/gemma/job-12`; Sessions sharing the first
    /// part form one run.
    public var group: String?
    public var dismissedAt: Timestamp?
    public var sandbox: Bool?
    public var createdAt: Timestamp
    public var updatedAt: Timestamp
}

/// Counted progress, from a `PROGRESS_UPDATED` Event.
public struct Progress: Codable, Sendable, Hashable {
    public var current: Double
    public var total: Double?
    public var unit: String

    public init(current: Double, total: Double?, unit: String) {
        self.current = current
        self.total = total
        self.unit = unit
    }

    /// 0–100 when there is a total.
    public var percent: Int? {
        guard let total, total > 0 else { return nil }
        return Int((min(current, total) / total * 100).rounded())
    }
}

/// Something the watcher noticed in a Session.
public struct Event: Codable, Sendable, Hashable, Identifiable {
    public enum Kind: Codable, Sendable, Hashable {
        case commandStarted(text: String)
        case commandFinished(exitCode: Int)
        case progressUpdated(Progress)
        case waitingForInput(prompt: String?)
        case errorDetected(message: String)
        case warningDetected(message: String)
        case checkpointCreated(path: String)
        case possiblyStalled
        case other(String)

        private enum Keys: String, CodingKey {
            case type, text, exitCode, current, total, unit, prompt, message, path
        }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: Keys.self)
            let type = try c.decode(String.self, forKey: .type)
            switch type {
            case "COMMAND_STARTED": self = .commandStarted(text: try c.decode(String.self, forKey: .text))
            case "COMMAND_FINISHED": self = .commandFinished(exitCode: try c.decode(Int.self, forKey: .exitCode))
            case "PROGRESS_UPDATED":
                self = .progressUpdated(Progress(
                    current: try c.decode(Double.self, forKey: .current),
                    total: try c.decodeIfPresent(Double.self, forKey: .total),
                    unit: try c.decode(String.self, forKey: .unit)))
            case "WAITING_FOR_INPUT": self = .waitingForInput(prompt: try c.decodeIfPresent(String.self, forKey: .prompt))
            case "ERROR_DETECTED": self = .errorDetected(message: try c.decode(String.self, forKey: .message))
            case "WARNING_DETECTED": self = .warningDetected(message: try c.decode(String.self, forKey: .message))
            case "CHECKPOINT_CREATED": self = .checkpointCreated(path: try c.decode(String.self, forKey: .path))
            case "POSSIBLY_STALLED": self = .possiblyStalled
            default: self = .other(type)
            }
        }

        public func encode(to encoder: Encoder) throws {
            var c = encoder.container(keyedBy: Keys.self)
            switch self {
            case .commandStarted(let text):
                try c.encode("COMMAND_STARTED", forKey: .type)
                try c.encode(text, forKey: .text)
            case .commandFinished(let exitCode):
                try c.encode("COMMAND_FINISHED", forKey: .type)
                try c.encode(exitCode, forKey: .exitCode)
            case .progressUpdated(let progress):
                try c.encode("PROGRESS_UPDATED", forKey: .type)
                try c.encode(progress.current, forKey: .current)
                try c.encode(progress.total, forKey: .total)
                try c.encode(progress.unit, forKey: .unit)
            case .waitingForInput(let prompt):
                try c.encode("WAITING_FOR_INPUT", forKey: .type)
                try c.encode(prompt, forKey: .prompt)
            case .errorDetected(let message):
                try c.encode("ERROR_DETECTED", forKey: .type)
                try c.encode(message, forKey: .message)
            case .warningDetected(let message):
                try c.encode("WARNING_DETECTED", forKey: .type)
                try c.encode(message, forKey: .message)
            case .checkpointCreated(let path):
                try c.encode("CHECKPOINT_CREATED", forKey: .type)
                try c.encode(path, forKey: .path)
            case .possiblyStalled:
                try c.encode("POSSIBLY_STALLED", forKey: .type)
            case .other(let type):
                try c.encode(type, forKey: .type)
            }
        }
    }

    public var id: Int
    public var sessionId: SessionID
    public var at: Timestamp
    public var kind: Kind
}
