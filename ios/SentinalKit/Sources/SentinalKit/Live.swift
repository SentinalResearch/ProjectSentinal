// The control's live stream (`/api/v1/control/live?after=N`) and how one
// message updates the snapshot, as the PWA's projection-view.ts does it.
// A message that does not follow the current revision asks for a new snapshot.

import Foundation

/// One ordered change inside a projection delta.
public enum ProjectionChange: Decodable, Sendable, Equatable {
    case sessionUpsert(ProjectedSession)
    case sessionTombstone(sessionId: UInt64)
    case eventAppend(ProjectedEventSummary)
    case metricsReplace(ProjectedMetrics)
    case other(String)

    enum CodingKeys: String, CodingKey {
        case type, session, event, metrics
        case sessionId = "session_id"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .type) {
        case "SESSION_UPSERT": self = .sessionUpsert(try c.decode(ProjectedSession.self, forKey: .session))
        case "SESSION_TOMBSTONE": self = .sessionTombstone(sessionId: try c.decode(UInt64.self, forKey: .sessionId))
        case "EVENT_APPEND": self = .eventAppend(try c.decode(ProjectedEventSummary.self, forKey: .event))
        case "METRICS_REPLACE": self = .metricsReplace(try c.decode(ProjectedMetrics.self, forKey: .metrics))
        case let other: self = .other(other)
        }
    }
}

/// A message on the control's live stream.
public enum ControlProjectionMessage: Decodable, Sendable, Equatable {
    case delta(machineId: String?, fromRevision: UInt64, toRevision: UInt64, changes: [ProjectionChange])
    case snapshotRequired(currentRevision: UInt64?)
    case other(String)

    enum CodingKeys: String, CodingKey {
        case type, changes
        case machineId = "machine_id", fromRevision = "from_revision", toRevision = "to_revision"
        case currentRevision = "current_revision"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .type) {
        case "PROJECTION_DELTA":
            self = .delta(machineId: try c.decodeIfPresent(String.self, forKey: .machineId),
                          fromRevision: try c.decode(UInt64.self, forKey: .fromRevision),
                          toRevision: try c.decode(UInt64.self, forKey: .toRevision),
                          changes: try c.decode([ProjectionChange].self, forKey: .changes))
        case "SNAPSHOT_REQUIRED":
            self = .snapshotRequired(currentRevision: try c.decodeIfPresent(UInt64.self, forKey: .currentRevision))
        case let other: self = .other(other)
        }
    }
}

/// How the app treats one live message.
public enum ApplyResult: Equatable, Sendable {
    /// Applied, or already included.
    case applied
    /// Out of order or unknown: load a new snapshot.
    case needsSnapshot
}

extension ControlProjectionSnapshot {
    /// The most Events kept per Machine on the phone.
    public static let eventLimit = 64

    /// Applies one live message in place.
    public mutating func apply(_ message: ControlProjectionMessage) -> ApplyResult {
        switch message {
        case .snapshotRequired: return .needsSnapshot
        case .other: return .applied
        case let .delta(machineId, from, to, changes):
            if to <= viewRevision { return .applied }
            guard let machineId, from == viewRevision,
                  let m = machines.firstIndex(where: { $0.machineId == machineId }) else { return .needsSnapshot }
            for change in changes { machines[m].apply(change) }
            viewRevision = to
            return .applied
        }
    }
}

extension ControlProjectedMachine {
    mutating func apply(_ change: ProjectionChange) {
        switch change {
        case let .sessionUpsert(session):
            if let i = sessions.firstIndex(where: { $0.id == session.id }) { sessions[i] = session } else { sessions.append(session) }
        case let .sessionTombstone(sessionId):
            sessions.removeAll { $0.id == sessionId }
        case let .eventAppend(event):
            events.append(event)
            if events.count > ControlProjectionSnapshot.eventLimit { events.removeFirst(events.count - ControlProjectionSnapshot.eventLimit) }
        case let .metricsReplace(sample):
            metrics.removeAll { $0.scope == sample.scope && $0.sessionId == sample.sessionId }
            metrics.append(sample)
        case .other:
            break
        }
    }
}

/// The open questions: for each WAITING Session, the id of its latest WAITING Event.
/// The control never stores the words; the app asks the owning Machine for that Event.
public enum OpenQuestions {
    public static func events(in snapshot: ControlProjectionSnapshot) -> [SessionKey: UInt64] {
        var result: [SessionKey: UInt64] = [:]
        for machine in snapshot.machines {
            let waiting = Set(machine.sessions.filter { $0.state == .waiting }.map(\.id))
            for event in machine.events where waiting.contains(event.sessionId) {
                guard case .waiting = event.facts else { continue }
                let key = SessionKey(machineId: machine.machineId, sessionId: event.sessionId)
                if let existing = result[key] {
                    if event.id > existing { result[key] = event.id }
                } else {
                    result[key] = event.id
                }
            }
        }
        return result
    }
}
