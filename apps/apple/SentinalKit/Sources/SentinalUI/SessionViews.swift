import SentinalKit
import SwiftUI

/// One Session in a list: name and state tag, then a mono meta line.
public struct SessionRowView: View {
    let live: LiveSession
    var compact = false

    public init(live: LiveSession, compact: Bool = false) {
        self.live = live
        self.compact = compact
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(live.name)
                    .font(Theme.ui(compact ? 13 : 15, .bold))
                    .foregroundStyle(Theme.text1)
                    .lineLimit(1)
                StateTag(state: live.state)
                Spacer(minLength: 8)
                if let percent = live.percent {
                    Text("\(percent) %").font(Theme.mono(compact ? 12 : 14, bold: true)).foregroundStyle(Theme.text1)
                }
            }
            if !meta.isEmpty {
                Text(meta).font(Theme.mono(compact ? 10.5 : 12)).foregroundStyle(Theme.text3).lineLimit(1)
            }
        }
        .padding(.vertical, compact ? 7 : 11)
    }

    private var meta: String {
        var parts: [String] = []
        if let prompt = live.prompt, live.state == .waiting { parts.append(prompt) }
        if let task = live.session.agentState?.task { parts.append(task) }
        if let left = estimateShort(live.session.estimate) { parts.append(left) }
        if let group = live.session.group { parts.append(group) }
        if parts.isEmpty { parts.append(live.session.cwd) }
        return compactUnits(parts.joined(separator: " · "))
    }
}

/// Everything known about one Session, read-only, in ruled sections.
public struct SessionDetailView: View {
    let live: LiveSession
    let machineName: String?

    public init(live: LiveSession, machineName: String? = nil) {
        self.live = live
        self.machineName = machineName
    }

    private var session: Session { live.session }

    public var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            ScrollView {
                VStack(alignment: .leading, spacing: 36) {
                    header(now: context.date)
                    progressSection
                    if let prompt = live.prompt, live.state == .waiting {
                        RuledSection(title: "Asks") {
                            Text(prompt).font(Theme.ui(17, .bold)).foregroundStyle(Theme.accentText)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    agentSection
                    healthSection
                    RuledSection(title: "Where") {
                        if let group = session.group { FactRow(key: "Run") { Text(group).font(Theme.mono(13)) } }
                        FactRow(key: "Folder") { Text(session.cwd).font(Theme.mono(13)) }
                        FactRow(key: "Machine") { Text(machineName ?? session.machineId) }
                        FactRow(key: "Session") { Text("#\(session.id)").font(Theme.mono(13)) }
                    }
                    Text("Read-only for now. Answering prompts and attaching a terminal come next.")
                        .font(Theme.mono(11))
                        .foregroundStyle(Theme.text3)
                }
                .padding(.horizontal, 32)
                .padding(.vertical, 28)
                .frame(maxWidth: 820, alignment: .leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .sentinalGround()
        .navigationTitle(live.name)
    }

    private func header(now: Date) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                StateTag(state: live.state)
                Overline(timeLine(now: now))
            }
            Text(live.name)
                .font(Theme.ui(36, .heavy))
                .tracking(-1.4)
                .foregroundStyle(Theme.text1)
                .fixedSize(horizontal: false, vertical: true)
            if let code = session.exitCode {
                Text("exit \(code)").font(Theme.mono(12)).foregroundStyle(code == 0 ? Theme.text2 : Theme.color(SessionState.failed))
            }
        }
    }

    private func timeLine(now: Date) -> String {
        let since = compactUnits(elapsedText(since: session.processStartedAt ?? session.createdAt, now: now))
        return live.state == .running ? "running for \(since)" : "started \(since) ago"
    }

    @ViewBuilder private var progressSection: some View {
        if live.percent != nil || session.estimate != nil || live.progress != nil {
            RuledSection(title: "Progress", detail: live.progress.flatMap { p in
                p.total.map { "\(Int(p.current)) / \(Int($0)) \(p.unit)" }
            }) {
                VStack(alignment: .leading, spacing: 12) {
                    HStack(alignment: .firstTextBaseline, spacing: 16) {
                        if let percent = live.percent {
                            (Text("\(percent)").font(Theme.mono(48, bold: true))
                                + Text("%").font(Theme.mono(22, bold: true)))
                                .foregroundStyle(Theme.text1)
                        }
                        if let text = estimateText(session.estimate) {
                            Text(compactUnits(text)).font(Theme.ui(20, .bold)).foregroundStyle(Theme.accentText)
                        }
                    }
                    if let percent = live.percent {
                        Bar(percent: percent, color: Theme.color(live.state), height: 4)
                    }
                    if let basis = estimateBasisText(session.estimate) {
                        Text(basis).font(Theme.mono(11)).foregroundStyle(Theme.text3)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
    }

    @ViewBuilder private var agentSection: some View {
        if let agent = session.agentState {
            RuledSection(title: session.codingAgent.map { agentName($0.agent) } ?? "Agent", detail: agent.status.rawValue.lowercased()) {
                if let task = agent.task { FactRow(key: "Task") { Text(task) } }
                if let step = agent.step, let steps = agent.steps {
                    FactRow(key: "Step") { Text("\(step) of \(steps)").font(Theme.mono(13)) }
                }
                if let detail = agent.detail { FactRow(key: "Says") { Text(detail) } }
            }
        }
    }

    @ViewBuilder private var healthSection: some View {
        if let health = session.health {
            RuledSection(title: "Health", detail: health.overall.rawValue.replacingOccurrences(of: "_", with: " ").lowercased()) {
                let evidence = health.evidence ?? []
                if evidence.isEmpty {
                    Text("No warnings or errors seen.").font(Theme.ui(14)).foregroundStyle(Theme.text2)
                } else {
                    ForEach(evidence, id: \.self) { line in
                        VStack(alignment: .leading, spacing: 0) {
                            Text(line).font(Theme.mono(12.5)).foregroundStyle(Theme.text1).padding(.vertical, 8)
                            RowRule()
                        }
                    }
                }
            }
        }
    }
}

/// A one-line note when the connection is not healthy.
public struct ConnectionBanner: View {
    let state: ConnectionState

    public init(state: ConnectionState) { self.state = state }

    public var body: some View {
        switch state {
        case .connected, .idle:
            EmptyView()
        case .connecting:
            Text("Connecting…").font(Theme.mono(12)).foregroundStyle(Theme.text2)
        case .reconnecting(let retryIn, let reason):
            Text("Lost the daemon: \(reason). Trying again in \(retryIn) s.")
                .font(Theme.mono(12)).foregroundStyle(Theme.color(.stalled))
        case .failed(let message):
            Text(message).font(Theme.mono(12)).foregroundStyle(Theme.color(SessionState.failed))
        }
    }
}
