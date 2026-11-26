import SentinalKit
import SwiftUI

/// One Session in a list: name, state, and the most useful fact about it.
public struct SessionRowView: View {
    let live: LiveSession

    public init(live: LiveSession) { self.live = live }

    public var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            StateDot(color: Theme.color(live.state))
            VStack(alignment: .leading, spacing: 2) {
                HStack {
                    Text(live.name).font(.body.weight(.medium)).lineLimit(1)
                    Spacer(minLength: 8)
                    if let percent = live.percent {
                        Text("\(percent)%").font(.callout).monospacedDigit().foregroundStyle(.secondary)
                    }
                }
                Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
        }
        .padding(.vertical, 2)
    }

    private var detail: String {
        var parts = [stateWord(live.state)]
        if let prompt = live.prompt, live.state == .waiting { parts.append(prompt) }
        if let task = live.session.agentState?.task { parts.append(task) }
        if let left = estimateShort(live.session.estimate) { parts.append(left) }
        if let group = live.session.group { parts.append(group) }
        return parts.joined(separator: " · ")
    }
}

/// Everything known about one Session, read-only.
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
            Form {
                Section("Status") {
                    LabeledContent("State") {
                        HStack(spacing: 6) {
                            StateDot(color: Theme.color(live.state))
                            Text(stateWord(live.state))
                        }
                    }
                    LabeledContent(
                        live.state == .running ? "Running for" : "Started",
                        value: elapsedText(since: session.processStartedAt ?? session.createdAt, now: context.date)
                            + (live.state == .running ? "" : " ago"))
                    if let code = session.exitCode { LabeledContent("Exit code", value: "\(code)") }
                    if let prompt = live.prompt, live.state == .waiting {
                        LabeledContent("Asks", value: prompt)
                    }
                }
                progressSection
                agentSection
                if let health = session.health {
                    Section("Health") {
                        LabeledContent("Overall", value: health.overall.rawValue.replacingOccurrences(of: "_", with: " ").lowercased())
                        ForEach(health.evidence ?? [], id: \.self) { line in
                            Text(line).font(.callout)
                        }
                    }
                }
                Section("Where") {
                    if let group = session.group { LabeledContent("Run", value: group) }
                    LabeledContent("Folder", value: session.cwd)
                    LabeledContent("Machine", value: machineName ?? session.machineId)
                    LabeledContent("Session", value: "\(session.id)")
                }
                Section {
                    Text("Read-only for now: answering prompts and attaching a terminal come next.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
            .formStyle(.grouped)
        }
        .navigationTitle(live.name)
    }

    @ViewBuilder private var progressSection: some View {
        if live.percent != nil || session.estimate != nil || live.progress != nil {
            Section("Progress") {
                if let percent = live.percent {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("\(percent)%").font(.title3.weight(.semibold)).monospacedDigit()
                            Spacer()
                            if let progress = live.progress, let total = progress.total {
                                Text("\(Int(progress.current)) / \(Int(total)) \(progress.unit)")
                                    .monospacedDigit()
                                    .foregroundStyle(.secondary)
                            }
                        }
                        Bar(percent: percent, color: Theme.color(live.state), height: 6)
                    }
                    .padding(.vertical, 4)
                }
                if let text = estimateText(session.estimate) {
                    LabeledContent("Time left", value: text)
                        .help(estimateBasisText(session.estimate) ?? "")
                }
                if let basis = estimateBasisText(session.estimate) {
                    Text(basis).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
    }

    @ViewBuilder private var agentSection: some View {
        if let agent = session.agentState {
            Section(session.codingAgent.map { agentName($0.agent) } ?? "Agent") {
                LabeledContent("Says", value: agent.status.rawValue.lowercased())
                if let task = agent.task { LabeledContent("Task", value: task) }
                if let step = agent.step, let steps = agent.steps { LabeledContent("Step", value: "\(step) of \(steps)") }
                if let detail = agent.detail { Text(detail).font(.callout) }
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
            Label("Connecting…", systemImage: "antenna.radiowaves.left.and.right")
                .font(.callout).foregroundStyle(.secondary)
        case .reconnecting(let retryIn, let reason):
            Label("Lost the daemon: \(reason). Trying again in \(retryIn) s.", systemImage: "exclamationmark.triangle")
                .font(.callout).foregroundStyle(.orange)
        case .failed(let message):
            Label(message, systemImage: "xmark.octagon").font(.callout).foregroundStyle(.red)
        }
    }
}
