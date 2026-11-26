import SentinalKit
import SwiftUI

/// One Session in a compact list (the menu bar): icon, name, and why.
public struct SessionRowView: View {
    let live: LiveSession
    var compact = false

    public init(live: LiveSession, compact: Bool = false) {
        self.live = live
        self.compact = compact
    }

    public var body: some View {
        HStack(spacing: 10) {
            StateIcon(state: live.state, size: compact ? 18 : 22)
            VStack(alignment: .leading, spacing: 3) {
                Text(live.name).font(Theme.ui(compact ? 13 : 15, .bold)).foregroundStyle(Theme.text1).lineLimit(1)
                if !meta.isEmpty {
                    Text(meta).font(Theme.mono(compact ? 11 : 12)).foregroundStyle(Theme.text3).lineLimit(1)
                }
            }
            Spacer(minLength: 8)
            if let percent = live.percent {
                Text("\(percent) %").font(Theme.mono(compact ? 12 : 13)).foregroundStyle(Theme.text2)
            }
        }
        .padding(.vertical, compact ? 7 : 11)
    }

    private var meta: String {
        var parts: [String] = []
        if let prompt = live.prompt, live.state == .waiting { parts.append(prompt) }
        if let task = live.session.agentState?.task { parts.append(task) }
        if let left = estimateShort(live.session.estimate) { parts.append(left) }
        if parts.isEmpty { parts.append(stateWord(live.state)) }
        return compactUnits(parts.joined(separator: " · "))
    }
}

/// One Session, read-only, as the web's Session page (right half): the
/// breadcrumb, title, state, the large progress number, metric tiles, then
/// Health and where it runs.
public struct SessionDetailView: View {
    let model: AppModel
    let live: LiveSession
    var topInset: CGFloat = 76

    public init(model: AppModel, live: LiveSession, topInset: CGFloat = 76) {
        self.model = model
        self.live = live
        self.topInset = topInset
    }

    private var session: Session { live.session }
    private var machine: String { model.store.machine?.name ?? session.machineId }

    public var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            ScrollView {
                VStack(alignment: .leading, spacing: 26) {
                    header(now: context.date)
                    progress(now: context.date)
                    tiles
                    if let prompt = live.prompt, live.state == .waiting { asks(prompt) }
                    agent
                    if session.codingAgent != nil { ChatSection(model: model, sessionId: session.id) }
                    CommandsSection(model: model, sessionId: session.id)
                    health
                    EventsSection(model: model, sessionId: session.id)
                    VStack(alignment: .leading, spacing: 0) {
                        Overline("Where").padding(.bottom, 4)
                        if let group = session.group { FactRow(key: "Run") { Text(group).font(Theme.mono(12.5)) } }
                        FactRow(key: "Folder") { Text(session.cwd).font(Theme.mono(12.5)) }
                        FactRow(key: "Machine") { Text(machine) }
                        FactRow(key: "Session") { Text("#\(session.id)").font(Theme.mono(12.5)) }
                    }
                    Text("Read-only for now. Answering prompts and attaching a terminal come next.")
                        .font(Theme.ui(12)).foregroundStyle(Theme.text3)
                }
                .padding(.horizontal, 32)
                .padding(.top, topInset)
                .padding(.bottom, 40)
                .frame(maxWidth: 760, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
        }
        .sentinalGround()
    }

    private func header(now: Date) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                Text(machine)
                if let group = session.group?.split(separator: "/").first {
                    Text("/")
                    Text(String(group))
                }
                Text("/")
                Text(live.name).foregroundStyle(Theme.text2)
            }
            .font(Theme.ui(12.5)).foregroundStyle(Theme.text3)
            Text(live.name)
                .font(Theme.ui(40))
                .tracking(-1.2)
                .foregroundStyle(Theme.text1)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 10) {
                StateLabel(state: live.state)
                if let agent = session.codingAgent {
                    OutlineBadge(text: "\(agentName(agent.agent)) Code", color: Theme.accentText)
                }
                if let health = session.health {
                    Text(healthWord(health.overall)).font(Theme.ui(12.5)).foregroundStyle(healthColor(health.overall))
                }
                if let code = session.exitCode {
                    Text("exit \(code)").font(Theme.mono(12)).foregroundStyle(code == 0 ? Theme.text2 : Theme.color(SessionState.failed))
                }
            }
            if let command = model.store.commands[session.id] {
                Text(command.text).font(Theme.mono(13)).foregroundStyle(Theme.text2).lineLimit(2)
            }
            Text(compactUnits([session.cwd, machine, elapsedText(since: session.processStartedAt ?? session.createdAt, now: now)]
                .joined(separator: " · ")))
                .font(Theme.mono(12)).foregroundStyle(Theme.text3)
        }
    }

    @ViewBuilder private func progress(now: Date) -> some View {
        if let percent = live.percent {
            VStack(alignment: .leading, spacing: 14) {
                Rectangle().fill(Theme.text1.opacity(0.85)).frame(height: 1.5)
                HStack(alignment: .lastTextBaseline, spacing: 18) {
                    Text("\(percent) %").font(Theme.ui(96)).tracking(-4).foregroundStyle(Theme.text1)
                    VStack(alignment: .leading, spacing: 3) {
                        if let counted = live.progress, let total = counted.total {
                            Text("\(counted.unit) \(Int(counted.current))/\(Int(total))")
                        }
                        Text(compactUnits(live.state == .running
                            ? "running \(elapsedText(since: session.processStartedAt ?? session.createdAt, now: now))"
                            : stateWord(live.state)))
                    }
                    .font(Theme.mono(12.5)).foregroundStyle(Theme.text2)
                    .padding(.bottom, 14)
                }
                Bar(percent: percent, height: 3)
            }
        }
    }

    @ViewBuilder private var tiles: some View {
        if let estimate = session.estimate {
            HStack(alignment: .top, spacing: 14) {
                Tile(label: "Time left",
                     value: estimate.stalledSecs != nil ? "stalled" : estimate.leftSecs.map(compactDuration) ?? "–",
                     note: compactUnits(estimateText(estimate) ?? ""), accent: true)
                Tile(label: "Pace", value: estimate.perMinute.map { paceValue($0) } ?? "–",
                     note: live.progress.map { "\($0.unit) per minute" } ?? "from the counts")
                Tile(label: "Usually", value: estimate.typicalSecs.map(compactDuration) ?? "–",
                     note: estimate.runs.map { "from \($0) earlier runs" } ?? "no earlier runs yet")
            }
            Text(estimateBasisText(estimate) ?? "").font(Theme.ui(12)).foregroundStyle(Theme.text3)
        }
    }

    private func asks(_ prompt: String) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Overline("Asks", color: Theme.color(.waiting))
            Text(prompt).font(Theme.mono(14)).foregroundStyle(Theme.text1)
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 10).fill(Theme.well))
        }
        .tinted(Theme.color(.waiting))
    }

    @ViewBuilder private var agent: some View {
        if let agent = session.agentState {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Overline(session.codingAgent.map { agentName($0.agent) } ?? "Agent")
                    Spacer()
                    Text(agent.status.rawValue.lowercased()).font(Theme.ui(12.5)).foregroundStyle(Theme.text2)
                }
                if let task = agent.task { Text(task).font(Theme.ui(15, .bold)).foregroundStyle(Theme.text1) }
                if let step = agent.step, let steps = agent.steps {
                    Text("step \(step) of \(steps)").font(Theme.mono(12)).foregroundStyle(Theme.text2)
                }
                if let detail = agent.detail { Text(detail).font(Theme.ui(13)).foregroundStyle(Theme.text2) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassPanel(radius: 12, padding: 14)
        }
    }

    @ViewBuilder private var health: some View {
        if let health = session.health {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    Text("HEALTH").font(Theme.ui(12, .bold)).tracking(0.6).foregroundStyle(Theme.text1)
                    Spacer()
                    Text(healthWord(health.overall)).font(Theme.ui(12.5)).foregroundStyle(healthColor(health.overall))
                }
                .padding(.bottom, 6)
                RowRule()
                if let percent = live.percent { FactRow(key: "Progress") { Text("\(percent) %").font(Theme.mono(12.5)) } }
                FactRow(key: "Errors") { Text(health.errors.map { $0 == 0 ? "none" : "\($0)" } ?? "none") }
                FactRow(key: "Overall") { Text(healthWord(health.overall)).foregroundStyle(healthColor(health.overall)) }
                ForEach(health.evidence ?? [], id: \.self) { line in
                    Text(line).font(Theme.mono(12)).foregroundStyle(Theme.text2).padding(.top, 8)
                }
            }
        }
    }

    private func paceValue(_ perMinute: Double) -> String {
        perMinute >= 1 ? String(format: "%.0f/m", perMinute) : String(format: "%.1f/h", perMinute * 60)
    }

    private func healthWord(_ overall: HealthOverall) -> String {
        switch overall {
        case .healthy: return "healthy"
        case .warning: return "warning"
        case .possiblyStalled: return "possibly stalled"
        case .failed: return "failed"
        case .unknown: return "unknown"
        }
    }

    private func healthColor(_ overall: HealthOverall) -> Color {
        switch overall {
        case .healthy: return Theme.color(.running)
        case .warning, .possiblyStalled: return Theme.color(.stalled)
        case .failed: return Theme.color(SessionState.failed)
        case .unknown: return Theme.text3
        }
    }
}

/// A metric tile, as the web's LOSS / GPU / VRAM row: a mono label, a value,
/// a note, and a line under it.
private struct Tile: View {
    let label: String
    let value: String
    let note: String
    var accent = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Overline(label)
            Text(value).font(Theme.ui(22)).foregroundStyle(accent ? Theme.accentText : Theme.text1).lineLimit(1)
            Text(note).font(Theme.ui(11.5)).foregroundStyle(Theme.text3).lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
            Rectangle().fill(Theme.line).frame(height: 1).padding(.top, 2)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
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
