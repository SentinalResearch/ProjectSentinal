import SentinalKit
import SwiftUI

/// The dashboard, laid out like the web's quiet Glass dashboard
/// (`web/src/routes/app/dashboard/GlassDashboard.tsx`): on the left the
/// date, the Machine and a large "N need you."; on the right run cards, what
/// needs you, then the Machine's lane. One column on narrow screens.
public struct OverviewView: View {
    let store: SessionStore
    var topInset: CGFloat = 76
    let open: (SessionID) -> Void

    public init(store: SessionStore, topInset: CGFloat = 76, open: @escaping (SessionID) -> Void) {
        self.store = store
        self.topInset = topInset
        self.open = open
    }

    public var body: some View {
        GeometryReader { geometry in
            let wide = geometry.size.width >= 900
            ScrollView {
                Group {
                    if wide {
                        HStack(alignment: .top, spacing: 64) {
                            side(wide: true).frame(width: 320)
                            main
                        }
                    } else {
                        VStack(alignment: .leading, spacing: 32) {
                            side(wide: false)
                            main
                        }
                    }
                }
                .padding(.horizontal, wide ? 48 : 18)
                .padding(.top, topInset)
                .padding(.bottom, 40)
                .frame(maxWidth: 1280)
                .frame(maxWidth: .infinity)
            }
        }
        .sentinalGround()
    }

    // MARK: Left: the date, the Machine, the number

    private func side(wide: Bool) -> some View {
        VStack(alignment: .leading, spacing: 22) {
            VStack(spacing: 12) {
                HStack {
                    Text("Sentinal").font(Theme.ui(14))
                    Spacer()
                    Text(Date.now.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated).hour().minute()))
                        .font(Theme.ui(14)).foregroundStyle(Theme.text2)
                }
                .foregroundStyle(Theme.text1)
                Rectangle().fill(Theme.lineStrong.opacity(0.7)).frame(height: 1)
                HStack(spacing: 16) {
                    VStack(spacing: 4) {
                        Text("All").font(Theme.ui(13, .bold)).foregroundStyle(Theme.accentText)
                        Rectangle().fill(Theme.accentText).frame(height: 1.5)
                    }
                    .fixedSize()
                    if let machine = store.machine {
                        HStack(spacing: 6) {
                            Circle().fill(store.connection == .connected ? Theme.color(.running) : Theme.text3).frame(width: 6, height: 6)
                            Text(machine.name).font(Theme.ui(13)).foregroundStyle(Theme.text2)
                        }
                    }
                    Spacer()
                }
            }
            hero(wide: wide)
            Text(summaryLine).font(Theme.ui(14.5)).foregroundStyle(Theme.text2)
                .fixedSize(horizontal: false, vertical: true)
            ConnectionBanner(state: store.connection)
        }
    }

    @ViewBuilder private func hero(wide: Bool) -> some View {
        let count = store.attention.count
        if count > 0 {
            VStack(alignment: .leading, spacing: 0) {
                Text("\(count)")
                    .font(Theme.ui(wide ? 200 : 112))
                    .tracking(wide ? -12 : -6)
                    .foregroundStyle(Theme.text1)
                    .padding(.top, wide ? 18 : 8)
                    // The digits' own line height leaves a gap under them.
                    .padding(.bottom, wide ? -34 : -18)
                (Text(count == 1 ? "needs " : "need ") + Text("you.").foregroundStyle(Theme.accentText))
                    .font(Theme.ui(22))
                    .foregroundStyle(Theme.text1)
            }
        } else {
            Text("All quiet.").font(Theme.ui(wide ? 56 : 42)).tracking(-2).foregroundStyle(Theme.text1)
        }
    }

    private var summaryLine: String {
        let sessions = store.visible.count
        var line = "\(sessions) session\(sessions == 1 ? "" : "s") on 1 machine."
        if !store.attention.isEmpty { line += " The rest are fine." }
        if let left = store.summary.leftSecs { line += " Longest left: \(compactDuration(left))." }
        return line
    }

    // MARK: Right: runs, needs you, the lane, done

    /// "CPU 45 % · RAM 19.0 / 32.0 GB · GPU 86 %", as the web's lane head.
    private var resources: String {
        guard let metrics = store.metrics else { return "\(store.lane.count) running here" }
        var parts = ["CPU \(Int(metrics.cpuPercent.rounded())) %",
                     "RAM \(bytesText(metrics.ramUsedBytes)) / \(bytesText(metrics.ramTotalBytes))"]
        for gpu in metrics.gpus { parts.append("GPU \(Int(gpu.utilPercent.rounded())) %") }
        return parts.joined(separator: " · ")
    }

    private var main: some View {
        VStack(alignment: .leading, spacing: 34) {
            let runs = store.runs
            if !runs.isEmpty {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 300), spacing: 12, alignment: .top)], alignment: .leading, spacing: 12) {
                    ForEach(runs) { run in RunCardView(run: run, open: open) }
                }
            }

            VStack(alignment: .leading, spacing: 0) {
                SectionHead(title: "Needs you")
                let attention = store.attention
                if attention.isEmpty {
                    Text("Nothing needs you.").font(Theme.ui(14)).foregroundStyle(Theme.text3).padding(.vertical, 14)
                }
                ForEach(attention) { live in
                    NeedRow(live: live, machine: store.machine?.name, open: open)
                }
            }

            let lane = store.lane
            if !lane.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    SectionHead(title: store.machine?.name ?? "This Machine") {
                        Text(resources).font(Theme.mono(11.5)).foregroundStyle(Theme.text3)
                    }
                    ForEach(lane) { live in
                        Button { open(live.id) } label: { LaneRow(live: live).contentShape(Rectangle()) }
                            .buttonStyle(.plain)
                    }
                }
            }

            let done = store.done
            if !done.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    SectionHead(title: "Done") {
                        Text("\(done.count) finished").font(Theme.mono(11.5)).foregroundStyle(Theme.text3)
                    }
                    ForEach(done) { live in
                        Button { open(live.id) } label: {
                            DoneRow(live: live, command: store.commands[live.id]).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            if store.visible.isEmpty && store.connection == .connected {
                Text("Start one with sentinal watch -- <command>.")
                    .font(Theme.mono(13)).foregroundStyle(Theme.text2)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A row in "Needs you": the state icon, the name, why, and Open.
struct NeedRow: View {
    let live: LiveSession
    let machine: String?
    let open: (SessionID) -> Void

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 16) {
                StateIcon(state: live.state)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 8) {
                        Text(live.name).font(Theme.ui(15, .bold)).foregroundStyle(Theme.text1).lineLimit(1)
                        if let agent = live.session.codingAgent {
                            OutlineBadge(text: "\(agentName(agent.agent)) Code", color: Theme.accentText)
                        }
                    }
                    meta
                }
                Spacer(minLength: 12)
                Button("Open") { open(live.id) }.buttonStyle(PillButtonStyle(primary: true))
            }
            .padding(.vertical, 13)
            .contentShape(Rectangle())
            .onTapGesture { open(live.id) }
            RowRule()
        }
    }

    @ViewBuilder private var meta: some View {
        let place = [live.session.group, machine].compactMap { $0 }.joined(separator: " · ")
        if live.state == .waiting, let prompt = live.prompt {
            (Text(prompt).font(Theme.mono(12)) + Text(place.isEmpty ? "" : " · \(place)").font(Theme.ui(12)))
                .foregroundStyle(Theme.text3).lineLimit(1)
        } else {
            Text(compactUnits([place, reason].filter { !$0.isEmpty }.joined(separator: " · ")))
                .font(Theme.ui(12)).foregroundStyle(Theme.text3).lineLimit(1)
        }
    }

    private var reason: String {
        switch live.state {
        case .failed:
            return live.session.health?.evidence?.first ?? live.session.exitCode.map { "exit \($0)" } ?? "failed"
        case .stalled:
            return estimateText(live.session.estimate) ?? "no output for a while"
        case .waiting:
            return live.session.agentState?.task ?? "Waiting for input"
        default:
            return live.session.agentState?.detail ?? stateWord(live.state)
        }
    }
}

/// A finished Session: its Command and how it ended, as the web's Done list.
struct DoneRow: View {
    let live: LiveSession
    let command: Command?

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 14) {
                StateIcon(state: live.session.exitCode.map { $0 == 0 ? .completed : .failed } ?? live.state, size: 20)
                Text(live.name).font(Theme.ui(14.5)).foregroundStyle(Theme.text1).lineLimit(1)
                    .frame(minWidth: 120, alignment: .leading)
                Text(command?.text ?? live.session.cwd).font(Theme.mono(12)).foregroundStyle(Theme.text3).lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text([command.map { commandFacts($0) }, command?.finishedAt.map { agoText($0) }].compactMap { $0 }.joined(separator: " · "))
                    .font(Theme.ui(12)).foregroundStyle(Theme.text3)
            }
            .padding(.vertical, 12)
            RowRule()
        }
    }
}

/// A row in a Machine's lane: icon, name, where, progress, percent.
struct LaneRow: View {
    let live: LiveSession

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 14) {
                StateIcon(state: live.state, size: 20)
                Text(live.name).font(Theme.ui(14.5)).foregroundStyle(Theme.text1).lineLimit(1)
                    .frame(minWidth: 120, alignment: .leading)
                Text(detail).font(Theme.mono(12)).foregroundStyle(Theme.text3).lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if let percent = live.percent {
                    Bar(percent: percent, height: 3).frame(width: 110)
                }
                Text(live.percent.map { "\($0) %" } ?? "").font(Theme.mono(12)).foregroundStyle(Theme.text2)
                    .frame(width: 48, alignment: .trailing)
            }
            .padding(.vertical, 12)
            RowRule()
        }
    }

    private var detail: String {
        compactUnits([estimateShort(live.session.estimate), live.session.agentState?.task ?? live.session.cwd]
            .compactMap { $0 }.joined(separator: " · "))
    }
}
