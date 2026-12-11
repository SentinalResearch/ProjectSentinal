import Foundation

// Machines, Commands, Recipes and agent chat on the wire (see Wire.swift
// for the rules: optional fields, unknown values tolerated).

/// One Machine running a daemon.
public struct Machine: Codable, Sendable, Hashable {
    public var id: String
    public var name: String
    /// `MACOS`, `LINUX`, …
    public var os: String?
    public var cpu: String?
    public var cpuCores: Int?
    public var ramBytes: Int64?
    public var gpus: [Gpu]?

    public init(id: String, name: String, os: String? = nil, cpu: String? = nil, cpuCores: Int? = nil,
                ramBytes: Int64? = nil, gpus: [Gpu]? = nil) {
        self.id = id
        self.name = name
        self.os = os
        self.cpu = cpu
        self.cpuCores = cpuCores
        self.ramBytes = ramBytes
        self.gpus = gpus
    }
}

/// A GPU a Machine has.
public struct Gpu: Codable, Sendable, Hashable {
    public var name: String
    public var vramBytes: Int64?
}

/// One reading of a Machine's resources (pushed by the daemon).
public struct MachineMetrics: Codable, Sendable, Hashable {
    public var at: Timestamp
    public var cpuPercent: Double
    public var ramUsedBytes: Int64
    public var ramTotalBytes: Int64
    public var gpus: [GpuMetrics]
}

/// One GPU's reading.
public struct GpuMetrics: Codable, Sendable, Hashable {
    public var index: Int
    public var utilPercent: Double
    public var vramUsedBytes: Int64
    public var vramTotalBytes: Int64
    public var tempC: Double?
}

/// What the daemon says about its own Machine (`GET_MACHINE_DETAILS`).
public struct MachineDetails: Codable, Sendable, Hashable {
    public var hostname: String
    public var osVersion: String?
    public var kernelVersion: String?
    public var daemonVersion: String
    public var startedAt: Timestamp
    public var bind: String
}

/// One command line a Session ran.
public struct Command: Codable, Sendable, Hashable, Identifiable {
    public var id: Int
    public var sessionId: SessionID
    public var machineId: String
    public var text: String
    public var cwd: String
    public var startedAt: Timestamp
    public var finishedAt: Timestamp?
    public var exitCode: Int?
    /// `ML_TRAINING`, `TEST`, `BUILD`, `SERVER`, …
    public var `class`: String?
}

/// A saved command with parameters (`LIST_RECIPES`).
public struct Recipe: Codable, Sendable, Hashable, Identifiable {
    public struct Param: Codable, Sendable, Hashable {
        public var name: String
        public var `default`: String?
        public var description: String?
    }

    public var id: String
    public var name: String
    public var category: String?
    public var project: String?
    public var machineId: String?
    public var command: String
    public var params: [Param]
}

/// One line of an agent Session's conversation (`CHAT`).
public struct ChatEntry: Codable, Sendable, Hashable {
    public enum Item: Codable, Sendable, Hashable {
        case user(String)
        case agent(String)
        case tool(tool: String, summary: String)
        case toolResult(ok: Bool, preview: String)
        case turnFinished(toolUses: Int)
        case other(String)

        private enum Keys: String, CodingKey { case kind, text, tool, summary, ok, preview, toolUses }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: Keys.self)
            switch try c.decode(String.self, forKey: .kind) {
            case "USER": self = .user(try c.decode(String.self, forKey: .text))
            case "AGENT": self = .agent(try c.decode(String.self, forKey: .text))
            case "TOOL": self = .tool(tool: try c.decode(String.self, forKey: .tool), summary: try c.decode(String.self, forKey: .summary))
            case "TOOL_RESULT": self = .toolResult(ok: try c.decode(Bool.self, forKey: .ok), preview: try c.decode(String.self, forKey: .preview))
            case "TURN_FINISHED": self = .turnFinished(toolUses: try c.decode(Int.self, forKey: .toolUses))
            case let kind: self = .other(kind)
            }
        }

        public func encode(to encoder: Encoder) throws {
            var c = encoder.container(keyedBy: Keys.self)
            switch self {
            case .user(let text): try c.encode("USER", forKey: .kind); try c.encode(text, forKey: .text)
            case .agent(let text): try c.encode("AGENT", forKey: .kind); try c.encode(text, forKey: .text)
            case .tool(let tool, let summary):
                try c.encode("TOOL", forKey: .kind); try c.encode(tool, forKey: .tool); try c.encode(summary, forKey: .summary)
            case .toolResult(let ok, let preview):
                try c.encode("TOOL_RESULT", forKey: .kind); try c.encode(ok, forKey: .ok); try c.encode(preview, forKey: .preview)
            case .turnFinished(let uses): try c.encode("TURN_FINISHED", forKey: .kind); try c.encode(uses, forKey: .toolUses)
            case .other(let kind): try c.encode(kind, forKey: .kind)
            }
        }
    }

    public var at: Timestamp
    public var item: Item
}
