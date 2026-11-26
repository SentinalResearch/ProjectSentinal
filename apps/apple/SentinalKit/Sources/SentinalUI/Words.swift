import Foundation
import SentinalKit

/// "35m ago", "2h10m ago", "just now".
func agoText(_ at: Timestamp, now: Date = .now) -> String {
    let secs = Int(now.timeIntervalSince1970 - Double(at) / 1000)
    if secs < 45 { return "just now" }
    return "\(compactDuration(secs)) ago"
}

/// "21.4 GB" (binary units, one decimal under 100).
func bytesText(_ bytes: Int64) -> String {
    let gb = Double(bytes) / Double(1 << 30)
    if gb >= 1 { return gb >= 100 ? String(format: "%.0f GB", gb) : String(format: "%.1f GB", gb) }
    return String(format: "%.0f MB", Double(bytes) / Double(1 << 20))
}

/// "14:05" for today, else "27 Nov 14:05".
func clockText(_ at: Timestamp) -> String {
    let date = Date(timeIntervalSince1970: Double(at) / 1000)
    return Calendar.current.isDateInToday(date)
        ? date.formatted(.dateTime.hour().minute())
        : date.formatted(.dateTime.day().month(.abbreviated).hour().minute())
}

/// A Command's outcome as a state, for its icon.
func commandState(_ command: Command) -> SessionState {
    guard command.finishedAt != nil else { return .running }
    return command.exitCode == 0 ? .completed : .failed
}

/// "exit 0 · 4m", "running 12m".
func commandFacts(_ command: Command, now: Date = .now) -> String {
    if let finished = command.finishedAt {
        let took = compactDuration(Int((finished - command.startedAt) / 1000))
        return [command.exitCode.map { "exit \($0)" }, took].compactMap { $0 }.joined(separator: " · ")
    }
    return "running \(compactDuration(Int(now.timeIntervalSince1970 - Double(command.startedAt) / 1000)))"
}

/// One Event as a label, a line of text and the state it looks like, as
/// the web's `EventsList`.
func eventLine(_ event: Event) -> (label: String, text: String, state: SessionState) {
    switch event.kind {
    case .commandStarted(let text): return ("started", text, .running)
    case .commandFinished(let exit): return ("finished", "exit \(exit)", exit == 0 ? .completed : .failed)
    case .progressUpdated(let progress):
        let count = progress.total.map { "\(Int(progress.current))/\(Int($0))" } ?? "\(Int(progress.current))"
        return ("progress", "\(progress.unit) \(count)", .running)
    case .waitingForInput(let prompt): return ("waiting", prompt ?? "for input", .waiting)
    case .errorDetected(let message): return ("error", message, .failed)
    case .warningDetected(let message): return ("warning", message, .stalled)
    case .checkpointCreated(let path): return ("checkpoint", path, .completed)
    case .possiblyStalled: return ("stalled?", "no output for a while", .stalled)
    case .other(let type): return (type.lowercased().replacingOccurrences(of: "_", with: " "), "", .idle)
    }
}
