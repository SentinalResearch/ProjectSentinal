// The Live Activity on the lock screen and in the Dynamic Island (F11).
// Black ink in both appearances, like the web app's island: monochrome, with
// colour only on a state's glyph. Rows name the terminal and its Machine,
// never its output. A row opens that terminal's page in the app.

import ActivityKit
import SentinalKit
import SwiftUI
import WidgetKit

@main
struct SentinalLiveBundle: WidgetBundle {
    var body: some Widget { SentinalLiveActivity() }
}

struct SentinalLiveActivity: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: SentinalActivity.self) { context in
            LockScreen(summary: context.state, control: context.attributes.control, stale: context.isStale)
                .activityBackgroundTint(Ink.ground)
                .activitySystemActionForegroundColor(Ink.text1)
        } dynamicIsland: { context in
            let summary = context.state
            return DynamicIsland {
                DynamicIslandExpandedRegion(.leading) {
                    Counts(summary: summary).padding(.leading, 4)
                }
                DynamicIslandExpandedRegion(.trailing) {
                    Text(context.isStale ? "Not current" : "Live")
                        .font(.caption2.weight(.semibold)).foregroundStyle(Ink.text3).padding(.trailing, 4)
                }
                DynamicIslandExpandedRegion(.bottom) {
                    VStack(spacing: 6) {
                        ForEach(summary.cards.prefix(2)) { CardRow(card: $0, compact: true) }
                    }
                    .padding(.horizontal, 4)
                }
            } compactLeading: {
                Dot(state: summary.waiting > 0 ? .waiting : .running)
            } compactTrailing: {
                Text("\(summary.waiting > 0 ? summary.waiting : summary.running)")
                    .font(.system(.body, design: .rounded).weight(.semibold)).monospacedDigit()
                    .foregroundStyle(Ink.state(summary.waiting > 0 ? .waiting : .running))
            } minimal: {
                Dot(state: summary.waiting > 0 ? .waiting : .running)
            }
            .widgetURL(summary.cards.first?.link)
        }
    }
}

/// The island's colours (web/src/styles/global.css `.island-ink`).
enum Ink {
    static let ground = Color(red: 0.039, green: 0.039, blue: 0.039)
    static let text1 = Color(red: 0.949, green: 0.949, blue: 0.941)
    static let text2 = Color(red: 0.651, green: 0.651, blue: 0.635)
    static let text3 = Color(red: 0.541, green: 0.541, blue: 0.525)
    static let accent = Color(red: 0.239, green: 0.353, blue: 0.996)

    static func state(_ state: SessionState) -> Color {
        switch state {
        case .waiting: Color(red: 1.0, green: 0.816, blue: 0.0)
        case .stalled: Color(red: 1.0, green: 0.541, blue: 0.0)
        case .running: Color(red: 0.161, green: 0.827, blue: 0.373)
        default: text3
        }
    }

    static func word(_ state: SessionState) -> String {
        switch state {
        case .waiting: "Waiting for you"
        case .stalled: "Stalled"
        default: "Running"
        }
    }
}

private struct LockScreen: View {
    let summary: LiveSummary
    let control: String
    let stale: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                HStack(spacing: 1) {
                    Text("/").font(.system(size: 17, weight: .heavy)).foregroundStyle(Ink.text1)
                    Text(".").font(.system(size: 17, weight: .heavy)).foregroundStyle(Ink.accent)
                }
                Counts(summary: summary)
                Spacer()
                Text(stale ? "Open Sentinal to refresh" : control)
                    .font(.caption2).foregroundStyle(Ink.text3).lineLimit(1)
            }
            Rectangle().fill(Ink.text1).frame(height: 1)
            ForEach(summary.cards) { card in
                Link(destination: card.link ?? URL(string: "sentinal://")!) { CardRow(card: card, compact: false) }
            }
        }
        .padding(16)
        .opacity(stale ? 0.7 : 1)
    }
}

/// "2 waiting · 3 running", with the waiting count in its state colour.
private struct Counts: View {
    let summary: LiveSummary

    var body: some View {
        HStack(spacing: 6) {
            if summary.waiting > 0 {
                Text("\(summary.waiting) waiting").foregroundStyle(Ink.state(.waiting))
            }
            if summary.waiting > 0 && summary.running > 0 { Text("·").foregroundStyle(Ink.text3) }
            if summary.running > 0 {
                Text("\(summary.running) running").foregroundStyle(Ink.text1)
            }
        }
        .font(.subheadline.weight(.semibold))
        .lineLimit(1)
    }
}

private struct CardRow: View {
    let card: LiveCard
    let compact: Bool

    var body: some View {
        HStack(spacing: 10) {
            Dot(state: card.sessionState)
            VStack(alignment: .leading, spacing: 1) {
                Text(card.name).font(.system(size: compact ? 13 : 14, weight: .medium, design: .monospaced))
                    .foregroundStyle(Ink.text1).lineLimit(1)
                Text(card.machine).font(.caption2).foregroundStyle(Ink.text3).lineLimit(1)
            }
            Spacer(minLength: 6)
            if card.sessionState == .running {
                VStack(alignment: .trailing, spacing: 1) {
                    // Counts on the lock screen with no update from the app.
                    Text(Date(timeIntervalSince1970: TimeInterval(card.startedAt) / 1000), style: .timer)
                        .font(.caption.monospacedDigit()).foregroundStyle(Ink.text2)
                        .multilineTextAlignment(.trailing).frame(maxWidth: 70, alignment: .trailing)
                    if let progress = card.progress {
                        Text(progress).font(.caption2.monospacedDigit()).foregroundStyle(Ink.text3)
                    }
                }
            } else {
                Text(Ink.word(card.sessionState)).font(.caption.weight(.semibold)).foregroundStyle(Ink.state(card.sessionState))
            }
        }
    }
}

/// A state as a ring with a dot or a question mark, never colour alone.
private struct Dot: View {
    let state: SessionState

    var body: some View {
        ZStack {
            Circle().strokeBorder(Ink.state(state), lineWidth: 1.5)
            if state == .running {
                Circle().fill(Ink.state(state)).padding(4.5)
            } else {
                Text(state == .stalled ? "‖" : "?").font(.system(size: 9, weight: .heavy)).foregroundStyle(Ink.state(state))
            }
        }
        .frame(width: 16, height: 16)
        .accessibilityLabel(Ink.word(state))
    }
}
