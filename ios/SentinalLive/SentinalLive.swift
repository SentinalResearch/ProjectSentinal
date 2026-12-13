// The Live Activity on the lock screen and in the Dynamic Island (F11), in the
// app's own look: the Overview's thin number and "needs you.", a heavy rule,
// state rings, monospaced names. It follows the app's Appearance (light, dark
// or iOS). Bars appear only for real progress: a percent the Machine reports,
// an AI agent's steps, or its own estimate, which the lock screen fills by
// itself. Names and Machines only: never output, never the question's text.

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
            let summary = context.state
            LockScreen(summary: summary, control: context.attributes.control, stale: context.isStale)
                .activityBackgroundTint(Pal.ground(summary.appearance))
                .activitySystemActionForegroundColor(Pal.ink(summary.appearance))
        } dynamicIsland: { context in
            let summary = context.state
            let pal = Pal(dark: true)                       // the island is black in both appearances
            let card = summary.focus
            return DynamicIsland {
                DynamicIslandExpandedRegion(.leading) {
                    if let card {
                        HStack(spacing: 8) {
                            Ring(state: card.sessionState, pal: pal, size: 16)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(card.name).font(.system(size: 14, weight: .medium, design: .monospaced)).foregroundStyle(pal.ink).lineLimit(1)
                                Text(card.machine).font(.caption2).foregroundStyle(pal.quiet).lineLimit(1)
                            }
                        }
                        .padding(.leading, 4)
                    }
                }
                DynamicIslandExpandedRegion(.trailing) {
                    if let card { BigValue(card: card, pal: pal, size: 24).padding(.trailing, 4) }
                }
                DynamicIslandExpandedRegion(.bottom) {
                    VStack(spacing: 8) {
                        if let card, let progress = card.progress, card.sessionState == .running {
                            Bar(progress: progress, pal: pal, height: 5)
                        }
                        HStack {
                            if let card { Detail(card: card, pal: pal) }
                            Spacer()
                            Counts(summary: summary, pal: pal, others: false)
                        }
                        .font(.caption2)
                    }
                    .padding(.horizontal, 4)
                }
            } compactLeading: {
                HStack(spacing: 4) {
                    Ring(state: summary.waiting > 0 ? .waiting : .running, pal: pal, size: 14)
                    Text("\(summary.waiting > 0 ? summary.waiting : summary.running)")
                        .font(.system(size: 13, weight: .semibold)).monospacedDigit()
                        .foregroundStyle(summary.waiting > 0 ? pal.state(.waiting) : pal.ink)
                        .contentTransition(.numericText())
                }
            } compactTrailing: {
                if let card, let progress = card.progress, card.sessionState == .running {
                    ProgressRing(progress: progress, pal: pal)
                } else if let card, card.sessionState == .running {
                    Text(Self.date(card.startedAt), style: .timer)
                        .font(.caption2.monospacedDigit()).foregroundStyle(pal.grey).frame(maxWidth: 44)
                }
            } minimal: {
                if let card, let progress = card.progress, card.sessionState == .running {
                    ProgressRing(progress: progress, pal: pal)
                } else {
                    Ring(state: summary.waiting > 0 ? .waiting : .running, pal: pal, size: 14)
                }
            }
            .widgetURL(card?.link)
        }
    }

    static func date(_ ms: Int64) -> Date { Date(timeIntervalSince1970: TimeInterval(ms) / 1000) }
}

// MARK: - Palette

/// The app's colours (Theme.swift and web/src/styles/tokens.css), dark or light.
struct Pal {
    let dark: Bool
    var ground: Color { dark ? Self.rgb(0x0A0A0A) : Self.rgb(0xF7F6F2) }
    var ink: Color { dark ? Self.rgb(0xF2F2F0) : Self.rgb(0x0A0A0A) }
    var grey: Color { dark ? Self.rgb(0xA6A6A2) : Self.rgb(0x4A4A46) }
    var quiet: Color { dark ? Self.rgb(0x8A8A86) : Self.rgb(0x5E5E5A) }
    var hairline: Color { dark ? Self.rgb(0x2A2A2A) : Self.rgb(0xD9D8D2) }
    var accent: Color { dark ? Self.rgb(0x8C9EFF) : Self.rgb(0x2A44E0) }
    var blue: Color { dark ? Self.rgb(0x3D5AFE) : Self.rgb(0x2A44E0) }

    func state(_ state: SessionState) -> Color {
        switch state {
        case .waiting: dark ? Self.rgb(0xFFD000) : Self.rgb(0x7D5B00)
        case .stalled: dark ? Self.rgb(0xFF8A00) : Self.rgb(0x9A4B00)
        case .running: dark ? Self.rgb(0x29D35F) : Self.rgb(0x0A7030)
        default: quiet
        }
    }

    static func rgb(_ v: UInt32) -> Color {
        Color(red: Double((v >> 16) & 0xFF) / 255, green: Double((v >> 8) & 0xFF) / 255, blue: Double(v & 0xFF) / 255)
    }

    /// The activity's background: the app's ground, fixed when the app chose an appearance, else following iOS.
    static func ground(_ appearance: String?) -> Color {
        switch appearance {
        case "light": rgb(0xF7F6F2)
        case "dark": rgb(0x0A0A0A)
        default: Color(UIColor { $0.userInterfaceStyle == .light ? UIColor(rgb: 0xF7F6F2) : UIColor(rgb: 0x0A0A0A) })
        }
    }

    static func ink(_ appearance: String?) -> Color {
        switch appearance {
        case "light": rgb(0x0A0A0A)
        case "dark": rgb(0xF2F2F0)
        default: Color(UIColor { $0.userInterfaceStyle == .light ? UIColor(rgb: 0x0A0A0A) : UIColor(rgb: 0xF2F2F0) })
        }
    }

    static func word(_ state: SessionState) -> String {
        switch state {
        case .waiting: "Waiting"
        case .stalled: "Stalled"
        default: "Running"
        }
    }
}

extension UIColor {
    convenience init(rgb: UInt32) {
        self.init(red: CGFloat((rgb >> 16) & 0xFF) / 255, green: CGFloat((rgb >> 8) & 0xFF) / 255, blue: CGFloat(rgb & 0xFF) / 255, alpha: 1)
    }
}

// MARK: - Lock screen

private struct LockScreen: View {
    let summary: LiveSummary
    let control: String
    let stale: Bool
    @Environment(\.colorScheme) private var system

    var body: some View {
        let pal = Pal(dark: summary.appearance.map { $0 == "dark" } ?? (system == .dark))
        Group {
            switch summary.layout {
            case .focus: Focus(summary: summary, control: control, stale: stale, pal: pal)
            case .list: Overview(summary: summary, control: control, stale: stale, pal: pal)
            }
        }
        .padding(.horizontal, 18).padding(.vertical, summary.layout == .list ? 11 : 15)
        .environment(\.colorScheme, pal.dark ? .dark : .light)
    }
}

/// A: the Overview in small. "1 needs you." over a heavy rule, then up to three rows.
private struct Overview: View {
    let summary: LiveSummary
    let control: String
    let stale: Bool
    let pal: Pal

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .lastTextBaseline, spacing: 6) {
                Text("\(summary.waiting > 0 ? summary.waiting : summary.running)")
                    .font(.system(size: 28, weight: .ultraLight)).monospacedDigit()
                    .contentTransition(.numericText())
                if summary.waiting > 0 {
                    Text("needs \(Text("you.").foregroundStyle(pal.accent))").font(.system(size: 15, weight: .light))
                } else {
                    Text("running.").font(.system(size: 15, weight: .light))
                }
                Spacer(minLength: 6)
                Text(summary.waiting > 0 && summary.running > 0 ? "\(summary.running) running" : (stale ? "Not current" : control))
                    .font(.system(size: 10, weight: .bold)).tracking(0.9).textCase(.uppercase)
                    .foregroundStyle(pal.quiet).lineLimit(1)
            }
            .foregroundStyle(pal.ink)
            Rectangle().fill(pal.ink).frame(height: 1.5).padding(.top, 3)
            ForEach(Array(summary.cards.enumerated()), id: \.element.id) { index, card in
                if index > 0 { Rectangle().fill(pal.hairline).frame(height: 0.5) }
                Link(destination: card.link ?? URL(string: "sentinal://")!) { Row(card: card, pal: pal) }
            }
            if stale {
                Text("Not current · open Sentinal to refresh").font(.caption2).foregroundStyle(pal.quiet).padding(.top, 6)
            }
        }
    }
}

/// B: one terminal large — a question first, else the newest that runs.
private struct Focus: View {
    let summary: LiveSummary
    let control: String
    let stale: Bool
    let pal: Pal

    var body: some View {
        if let card = summary.focus {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 7) {
                    Ring(state: card.sessionState, pal: pal, size: 13)
                    Text("\(Pal.word(card.sessionState)) · \(card.machine)")
                        .font(.system(size: 10, weight: .bold)).tracking(0.9).textCase(.uppercase)
                        .foregroundStyle(pal.grey).lineLimit(1)
                    Spacer()
                    MiniMark(pal: pal)
                }
                Text(card.name).font(.system(size: 17, weight: .semibold, design: .monospaced))
                    .foregroundStyle(pal.ink).lineLimit(1)
                    .padding(.top, 8)
                if card.sessionState == .running {
                    if let progress = card.progress, progress.fraction != nil || progress.span != nil {
                        Bar(progress: progress, pal: pal, height: 6).padding(.top, 12)
                    }
                    HStack(alignment: .lastTextBaseline) {
                        BigValue(card: card, pal: pal, size: 36)
                        Spacer()
                        Detail(card: card, pal: pal).font(.caption).multilineTextAlignment(.trailing)
                    }
                    .padding(.top, 8)
                } else {
                    Text("Needs \(Text("you.").foregroundStyle(pal.accent))")
                        .font(.system(size: 30, weight: .ultraLight)).foregroundStyle(pal.ink)
                        .padding(.top, 6)
                    Text("Open Sentinal to answer").font(.caption).foregroundStyle(pal.quiet)
                }
                Rectangle().fill(pal.hairline).frame(height: 0.5).padding(.vertical, 9)
                HStack {
                    Counts(summary: summary, pal: pal, others: true)
                    Spacer()
                    Text(stale ? "Not current" : control).foregroundStyle(pal.quiet).lineLimit(1)
                }
                .font(.caption2)
            }
            .widgetURL(card.link)
        }
    }
}

/// One terminal in the list, on one line: ring, name, Machine, how far it has got; a slim bar under it.
/// The lock screen gives an activity about 160 points, so three rows must fit with the header.
private struct Row: View {
    let card: LiveCard
    let pal: Pal

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Ring(state: card.sessionState, pal: pal, size: 13).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 2 }
                Text(card.name).font(.system(size: 13, weight: .medium, design: .monospaced)).foregroundStyle(pal.ink)
                    .lineLimit(1).layoutPriority(1)
                Text(card.machine).font(.caption2).foregroundStyle(pal.quiet).lineLimit(1)
                Spacer(minLength: 4)
                if card.sessionState == .running {
                    SmallValue(card: card, pal: pal)
                } else {
                    Text("Waiting for you").font(.caption.weight(.semibold)).foregroundStyle(pal.state(card.sessionState))
                }
            }
            if card.sessionState == .running, let progress = card.progress, progress.fraction != nil || progress.span != nil {
                Bar(progress: progress, pal: pal, height: 2.5).padding(.leading, 21)
            }
        }
        .padding(.vertical, 6)
    }
}

// MARK: - Pieces

extension LiveCard {
    /// The agent's task, unless it only repeats the terminal's name.
    var task: String? {
        guard let task = progress?.task, task.caseInsensitiveCompare(name) != .orderedSame else { return nil }
        return task
    }
}

/// The percent, steps, time left, or time running, as large thin digits.
private struct BigValue: View {
    let card: LiveCard
    let pal: Pal
    let size: CGFloat

    var body: some View {
        Group {
            if let percent = card.progress?.percent {
                HStack(alignment: .lastTextBaseline, spacing: 1) {
                    Text("\(percent)").contentTransition(.numericText(value: Double(percent)))
                    Text("%").font(.system(size: size * 0.42, weight: .light))
                }
            } else if let step = card.progress?.step, let steps = card.progress?.steps {
                HStack(alignment: .lastTextBaseline, spacing: 1) {
                    Text("\(step)").contentTransition(.numericText(value: Double(step)))
                    Text("/\(steps)").font(.system(size: size * 0.42, weight: .light)).foregroundStyle(pal.quiet)
                }
            } else if let span = card.progress?.span, span.upperBound > Date() {
                Text(timerInterval: Date()...span.upperBound, countsDown: true)
            } else {
                Text(SentinalLiveActivity.date(card.startedAt), style: .timer)
            }
        }
        .font(.system(size: size, weight: .ultraLight).monospacedDigit())
        .foregroundStyle(pal.ink)
        .lineLimit(1)
    }
}

private struct SmallValue: View {
    let card: LiveCard
    let pal: Pal

    var body: some View {
        Group {
            if let percent = card.progress?.percent {
                Text("\(percent)%").contentTransition(.numericText(value: Double(percent)))
            } else if let step = card.progress?.step, let steps = card.progress?.steps {
                Text("step \(step) of \(steps)")
            } else if let span = card.progress?.span, span.upperBound > Date() {
                Text(timerInterval: Date()...span.upperBound, countsDown: true)
            } else {
                Text(SentinalLiveActivity.date(card.startedAt), style: .timer)
            }
        }
        .font(.caption.monospacedDigit())
        .foregroundStyle(pal.grey)
        .multilineTextAlignment(.trailing)
        .frame(maxWidth: 84, alignment: .trailing)
    }
}

/// "about 12 m left", "migrate tests", "running".
private struct Detail: View {
    let card: LiveCard
    let pal: Pal

    var body: some View {
        VStack(alignment: .trailing, spacing: 1) {
            if let span = card.progress?.span, span.upperBound <= Date() {
                Text("past its estimate").foregroundStyle(pal.grey)
            } else if let span = card.progress?.span, card.progress?.percent != nil || card.progress?.step != nil {
                Text("\(Text(timerInterval: Date()...span.upperBound, countsDown: true)) left").monospacedDigit()
                    .foregroundStyle(pal.grey)
            } else if card.progress?.span != nil {
                Text("left").foregroundStyle(pal.grey)
            } else if card.progress == nil {
                Text("running").foregroundStyle(pal.grey)
            }
            if let task = card.task {
                Text(task).foregroundStyle(pal.quiet).lineLimit(1)
            } else if let step = card.progress?.step, let steps = card.progress?.steps, card.progress?.percent != nil {
                Text("step \(step) of \(steps)").foregroundStyle(pal.quiet)
            }
        }
    }
}

/// The bar: a percent fills it, steps split it, an estimate fills it on its own over time.
private struct Bar: View {
    let progress: LiveProgress
    let pal: Pal
    let height: CGFloat

    var body: some View {
        Group {
            if progress.segmented, let step = progress.step, let steps = progress.steps {
                HStack(spacing: 3) {
                    ForEach(1...Int(steps), id: \.self) { i in
                        Capsule().fill(i < Int(step) ? pal.ink : i == Int(step) ? pal.state(.running) : pal.hairline)
                    }
                }
            } else if let fraction = progress.fraction {
                GeometryReader { geo in
                    ZStack(alignment: .leading) {
                        Capsule().fill(pal.hairline)
                        Capsule().fill(pal.ink).frame(width: max(height, geo.size.width * fraction))
                    }
                }
                .animation(.smooth(duration: 0.6), value: fraction)
            } else if let span = progress.span {
                ProgressView(timerInterval: span, countsDown: false) { EmptyView() } currentValueLabel: { EmptyView() }
                    .progressViewStyle(.linear)
                    .tint(pal.ink)
            }
        }
        .frame(height: height)
    }
}

/// The compact island's ring: how far, as a circle.
private struct ProgressRing: View {
    let progress: LiveProgress
    let pal: Pal

    var body: some View {
        Group {
            if let fraction = progress.fraction {
                ZStack {
                    Circle().stroke(pal.hairline, lineWidth: 2.5)
                    Circle().trim(from: 0, to: fraction).stroke(pal.ink, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                        .animation(.smooth(duration: 0.6), value: fraction)
                }
            } else if let span = progress.span {
                ProgressView(timerInterval: span, countsDown: false) { EmptyView() } currentValueLabel: { EmptyView() }
                    .progressViewStyle(.circular)
                    .tint(pal.ink)
            }
        }
        .frame(width: 18, height: 18)
    }
}

/// "● 1 needs you  ● 2 more running".
private struct Counts: View {
    let summary: LiveSummary
    let pal: Pal
    /// Count the ones besides the focus terminal.
    let others: Bool

    var body: some View {
        let focusRuns = summary.focus?.sessionState == .running
        let waiting = others && !focusRuns ? summary.waiting - 1 : summary.waiting
        let running = others && focusRuns ? summary.running - 1 : summary.running
        HStack(spacing: 12) {
            if waiting > 0 {
                HStack(spacing: 4) {
                    Circle().fill(pal.state(.waiting)).frame(width: 6, height: 6)
                    Text(others ? "\(waiting) more \(waiting == 1 ? "needs" : "need") you" : "\(waiting) waiting")
                }
            }
            if running > 0 {
                HStack(spacing: 4) {
                    Circle().fill(pal.state(.running)).frame(width: 6, height: 6)
                    Text(others ? "\(running) more running" : "\(running) running")
                }
            }
        }
        .foregroundStyle(pal.grey)
        .contentTransition(.numericText())
    }
}

/// A state as a ring with its own glyph inside, as the app draws it: never colour alone.
private struct Ring: View {
    let state: SessionState
    let pal: Pal
    let size: CGFloat

    var body: some View {
        let color = pal.state(state)
        ZStack {
            Circle().strokeBorder(color, lineWidth: size * 0.075)
            switch state {
            case .running:
                Circle().fill(color).padding(size * 0.32)
            case .stalled:
                HStack(spacing: size * 0.14) {
                    Capsule().fill(color).frame(width: size * 0.08)
                    Capsule().fill(color).frame(width: size * 0.08)
                }
                .padding(size * 0.3)
            default:
                Text("?").font(.system(size: size * 0.58, weight: .bold, design: .rounded)).foregroundStyle(color)
            }
        }
        .frame(width: size, height: size)
        .accessibilityLabel(Pal.word(state))
    }
}

/// The `/.` in small.
private struct MiniMark: View {
    let pal: Pal

    var body: some View {
        HStack(spacing: 0.5) {
            Text("/").font(.system(size: 14, weight: .heavy)).foregroundStyle(pal.ink)
            Text(".").font(.system(size: 14, weight: .heavy)).foregroundStyle(pal.blue)
        }
        .accessibilityHidden(true)
    }
}
