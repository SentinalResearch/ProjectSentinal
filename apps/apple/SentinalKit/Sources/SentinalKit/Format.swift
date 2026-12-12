import Foundation

// Words the apps show, kept the same as the web app's
// (`web/src/data/estimate.ts`, `agentState.ts`, `format.ts`).

/// "45 s", "4 m", "1 h 20 m".
public func shortDuration(_ secs: Int) -> String {
    if secs < 60 { return "\(max(0, secs)) s" }
    let minutes = Int((Double(secs) / 60).rounded())
    if minutes < 60 { return "\(minutes) m" }
    let hours = minutes / 60
    let rest = minutes % 60
    return rest == 0 ? "\(hours) h" : "\(hours) h \(rest) m"
}

/// The time left, said honestly: "about 4 m left", "usually 6 m · about 2 m
/// left", "no progress for 3 m", "taking longer than usual (usually 6 m)".
public func estimateText(_ estimate: ProgressEstimate?) -> String? {
    guard let estimate else { return nil }
    if let stalled = estimate.stalledSecs { return "no progress for \(shortDuration(stalled))" }
    let usually = estimate.typicalSecs.map { "usually \(shortDuration($0))" }
    if estimate.longerThanUsual == true {
        return "taking longer than usual" + (usually.map { " (\($0))" } ?? "")
    }
    let rough = estimate.confidence == .low ? "roughly " : "about "
    let left: String? = estimate.leftSecs.map { $0 == 0 ? "almost done" : "\(rough)\(shortDuration($0)) left" }
    if estimate.basis == .history {
        let parts = [usually, left].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
    return left
}

/// "4 m left" for a compact row; nil when there is no countdown.
public func estimateShort(_ estimate: ProgressEstimate?) -> String? {
    guard let estimate else { return nil }
    if estimate.stalledSecs != nil { return "stalled?" }
    if estimate.longerThanUsual == true { return "longer than usual" }
    guard let left = estimate.leftSecs else { return nil }
    return left == 0 ? "almost done" : "\(shortDuration(left)) left"
}

/// What the estimate rests on, for a tooltip.
public func estimateBasisText(_ estimate: ProgressEstimate?) -> String? {
    guard let estimate else { return nil }
    let sure: String
    switch estimate.confidence {
    case .low: sure = "a rough guess"
    case .medium: sure = "a fair guess"
    case .high: sure = "a steady pace"
    case .unknown: sure = "a guess"
    }
    if estimate.basis == .counts {
        return "From the program's own counts, \(sure). Sentinal's estimate, not the program's."
    }
    return "From \(estimate.runs.map(String.init) ?? "earlier") earlier successful runs of this command here, \(sure)."
}

/// The name the web shows: the title, else "Claude · folder", else "Session 12".
public func displayName(_ session: Session) -> String {
    if let title = session.title, !title.isEmpty { return title }
    if let agent = session.codingAgent {
        let folder = session.cwd.split(separator: "/").last.map(String.init) ?? "Session \(session.id)"
        return "\(agentName(agent.agent)) · \(folder)"
    }
    return "Session \(session.id)"
}

/// "CLAUDE" → "Claude".
public func agentName(_ raw: String) -> String {
    switch raw {
    case "CLAUDE": return "Claude"
    case "CODEX": return "Codex"
    case "AIDER": return "Aider"
    case "GEMINI": return "Gemini"
    case "VIBE": return "Vibe"
    case "ANTIGRAVITY": return "Antigravity"
    default: return raw.capitalized
    }
}

/// One word for a state, as the web shows it.
public func stateWord(_ state: SessionState) -> String {
    switch state {
    case .created: return "starting"
    case .idle: return "idle"
    case .running: return "running"
    case .waiting: return "needs you"
    case .stalled: return "stalled"
    case .completed: return "done"
    case .failed: return "failed"
    case .interrupted: return "stopped"
    case .disconnected: return "offline"
    case .unknown: return "unknown"
    }
}
