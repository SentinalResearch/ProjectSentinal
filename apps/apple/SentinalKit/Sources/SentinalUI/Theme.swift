import SentinalKit
import SwiftUI

/// Colours for states, the same meaning as the web app's dots.
public enum Theme {
    public static func color(_ state: SessionState) -> Color {
        switch state {
        case .running, .created: return .blue
        case .waiting: return .orange
        case .stalled: return .yellow
        case .failed: return .red
        case .completed, .idle: return .green
        case .interrupted, .disconnected, .unknown: return .gray
        }
    }

    public static func color(_ tone: RunGroup.Tone) -> Color {
        switch tone {
        case .failed: return .red
        case .waiting: return .orange
        case .running: return .blue
        case .done: return .green
        }
    }

    /// The card ground, quiet in both light and dark mode.
    public static let card = Color.primary.opacity(0.05)
    public static let cardStroke = Color.primary.opacity(0.08)
}

/// A small filled circle in a state's colour.
struct StateDot: View {
    let color: Color
    var body: some View {
        Circle().fill(color).frame(width: 8, height: 8).accessibilityHidden(true)
    }
}

/// A thin progress bar that never animates out of range.
struct Bar: View {
    let percent: Int
    let color: Color
    var height: CGFloat = 4

    var body: some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.primary.opacity(0.08))
                Capsule().fill(color)
                    .frame(width: geometry.size.width * CGFloat(min(max(percent, 0), 100)) / 100)
            }
        }
        .frame(height: height)
        .accessibilityLabel("\(percent) percent")
    }
}

/// "1 h 4 m" since a Unix-millisecond timestamp.
func elapsedText(since start: Timestamp, now: Date) -> String {
    let secs = Int(now.timeIntervalSince1970 - Double(start) / 1000)
    return shortDuration(max(0, secs))
}

extension View {
    /// The rounded card every run and section sits on.
    func cardStyle() -> some View {
        padding(14)
            .background(Theme.card, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(Theme.cardStroke))
    }
}
