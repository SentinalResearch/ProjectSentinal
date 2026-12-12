import Foundation

/// A Session plus what the apps learned about it from Events.
public struct LiveSession: Sendable, Hashable, Identifiable {
    public var session: Session
    /// The latest counted progress of the running Command.
    public var progress: Progress?
    /// The prompt of the latest `WAITING_FOR_INPUT`, while it waits.
    public var prompt: String?

    public init(session: Session, progress: Progress? = nil, prompt: String? = nil) {
        self.session = session
        self.progress = progress
        self.prompt = prompt
    }

    public var id: SessionID { session.id }
    public var name: String { displayName(session) }
    public var state: SessionState { session.state }

    /// 0–100: counted progress, else the Health's percentage, else the agent's steps.
    public var percent: Int? {
        if let percent = progress?.percent { return percent }
        if let health = session.health?.progress { return Int(health.rounded()) }
        if let agent = session.agentState, let step = agent.step, let steps = agent.steps, steps > 0 {
            return Int((Double(min(step, steps)) / Double(steps) * 100).rounded())
        }
        return nil
    }

    /// Seconds left, unless the estimate thinks the run is stuck.
    public var leftSecs: Int? {
        guard let estimate = session.estimate, estimate.stalledSecs == nil else {
            return session.agentState?.estimatedLeftSecs
        }
        return estimate.leftSecs
    }

    /// On the dashboard's "need you" list: FAILED, WAITING or STALLED, or an
    /// agent that says it is blocked or waiting.
    public var needsAttention: Bool {
        needsOwner || state == .failed || state == .stalled
    }

    /// The owner is needed: a prompt waits, or an agent says it is blocked.
    public var needsOwner: Bool {
        state == .waiting || session.agentState?.status == .blocked || session.agentState?.status == .waiting
    }
}

/// One Session in a run: its place under the group and what it shows.
public struct RunMember: Sendable, Hashable, Identifiable {
    public var live: LiveSession
    /// The path under the group ("gemma / job-12"), else the Session's name.
    public var label: String

    public var id: SessionID { live.id }
}

/// Sessions sharing a group's first part: one card, like a Live Activity.
public struct RunGroup: Sendable, Hashable, Identifiable {
    public var name: String
    /// The group's own Session (path exactly the name), e.g. a queue.
    public var lead: RunMember?
    public var live: [RunMember]
    public var finished: [RunMember]
    public var running: Int
    public var waiting: Int
    public var failed: Int
    /// The lead's progress; members are not summed by count.
    public var percent: Int?
    /// The longest time left among live members.
    public var leftSecs: Int?

    public var id: String { name }

    /// Failed parts, by label.
    public var failedParts: [RunMember] { finished.filter { partFailed($0.live.session) } }

    /// One word for the card's colour.
    public var tone: Tone {
        if failed > 0 { return .failed }
        if waiting > 0 { return .waiting }
        if running > 0 { return .running }
        return .done
    }

    public enum Tone: String, Sendable { case failed, waiting, running, done }

    /// "2 running · 1 failed · 3 done".
    public var countsText: String {
        let parts = [
            running > 0 ? "\(running) running" : nil,
            waiting > 0 ? "\(waiting) waiting" : nil,
            failed > 0 ? "\(failed) failed" : nil,
            finished.isEmpty ? nil : "\(finished.count) done",
        ].compactMap { $0 }
        return parts.isEmpty ? "done" : parts.joined(separator: " · ")
    }

    /// The counts plus the time left, as the card's second line.
    public var summaryText: String {
        var parts = [countsText]
        if let lead, let text = estimateShort(lead.live.session.estimate) {
            parts.append(text)
        } else if lead == nil, let leftSecs {
            parts.append("longest \(shortDuration(leftSecs)) left")
        }
        return parts.joined(separator: " · ")
    }
}

/// A part of a run is over when its Command is: `sentinal watch` keeps the
/// shell open afterwards, so an IDLE part has finished too.
public func partOver(_ session: Session) -> Bool {
    session.state.isFinished || session.state == .idle
}

/// The part's Command failed: FAILED, or over with a FAILED Health.
public func partFailed(_ session: Session) -> Bool {
    session.state == .failed || (partOver(session) && session.health?.overall == .failed)
}

private func member(_ live: LiveSession) -> RunMember {
    let rest = (live.session.group ?? "").split(separator: "/").dropFirst().joined(separator: " / ")
    return RunMember(live: live, label: rest.isEmpty ? live.name : rest)
}

/// Grouped Sessions as runs, busiest first. Ungrouped and hidden Sessions are left out.
public func runGroups(_ sessions: [LiveSession]) -> [RunGroup] {
    var byRoot: [String: [LiveSession]] = [:]
    var order: [String] = []
    for live in sessions {
        guard let group = live.session.group, !group.isEmpty, live.session.dismissedAt == nil else { continue }
        let root = String(group.split(separator: "/").first ?? Substring(group))
        if byRoot[root] == nil { order.append(root) }
        byRoot[root, default: []].append(live)
    }
    let groups = order.map { name -> RunGroup in
        let members = byRoot[name] ?? []
        let leadLive = members.first { $0.session.group == name }
        let lead = leadLive.map(member)
        let live = members.filter { !partOver($0.session) }
        let finished = members.filter { partOver($0.session) }
        let liveMembers = live.filter { $0.id != leadLive?.id }.map(member).sorted { $0.label < $1.label }
        let lefts = ([lead].compactMap { $0 } + liveMembers)
            .filter { !partOver($0.live.session) }
            .compactMap { $0.live.leftSecs }
        return RunGroup(
            name: name,
            lead: lead,
            live: liveMembers,
            finished: finished.map(member).sorted { $0.label < $1.label },
            running: live.filter { $0.state == .running || $0.state == .stalled }.count,
            waiting: live.filter { $0.state == .waiting }.count,
            failed: members.filter { $0.id != leadLive?.id && partFailed($0.session) }.count,
            percent: lead?.live.percent,
            leftSecs: lefts.max()
        )
    }
    return groups.sorted {
        let a = $0.live.count + $0.running
        let b = $1.live.count + $1.running
        return a != b ? a > b : $0.name < $1.name
    }
}
