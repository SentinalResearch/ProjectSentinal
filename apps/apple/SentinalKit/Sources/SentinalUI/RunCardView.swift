import SentinalKit
import SwiftUI

/// One run (`sentinal watch --group`) as a block, like the web's `RunCards`
/// and a future Live Activity: the lead's progress, what each live part is
/// doing, time left, and which parts failed. Swiss: a heavy rule on top,
/// no box.
public struct RunCardView: View {
    let run: RunGroup
    var compact = false
    let open: (SessionID) -> Void

    public init(run: RunGroup, compact: Bool = false, open: @escaping (SessionID) -> Void) {
        self.run = run
        self.compact = compact
        self.open = open
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Rectangle().fill(Theme.color(run.tone)).frame(height: 2)
            header.padding(.top, compact ? 8 : 12)
            if let percent = run.percent {
                Bar(percent: percent, color: Theme.color(run.tone), height: compact ? 3 : 4)
                    .padding(.top, compact ? 8 : 12)
            }
            Text(compactUnits(run.summaryText))
                .font(Theme.mono(compact ? 11 : 12))
                .foregroundStyle(Theme.text2)
                .padding(.top, compact ? 6 : 10)
                .padding(.bottom, compact ? 6 : 10)
            ForEach(run.live) { member in
                RowRule()
                Button { open(member.id) } label: {
                    MemberRow(member: member, compact: compact).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            ForEach(run.failedParts) { member in
                RowRule()
                Button { open(member.id) } label: {
                    HStack(spacing: 8) {
                        StateTag(state: .failed)
                        Text(member.label).font(Theme.ui(compact ? 12 : 14)).foregroundStyle(Theme.color(SessionState.failed))
                        Spacer()
                    }
                    .padding(.vertical, compact ? 6 : 9)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Run \(run.name), \(run.summaryText)")
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Button {
                if let lead = run.lead { open(lead.id) }
            } label: {
                Text(run.name)
                    .font(Theme.ui(compact ? 15 : 22, .heavy))
                    .tracking(compact ? -0.2 : -0.6)
                    .foregroundStyle(Theme.text1)
                    .lineLimit(1)
            }
            .buttonStyle(.plain)
            .disabled(run.lead == nil)
            StateTag(state: Theme.state(run.tone), text: toneWord)
            Spacer()
            if let percent = run.percent {
                Text("\(percent)%")
                    .font(Theme.mono(compact ? 15 : 24, bold: true))
                    .foregroundStyle(Theme.text1)
            }
        }
    }

    private var toneWord: String {
        switch run.tone {
        case .failed: return "\(run.failed) failed"
        case .waiting: return "needs you"
        case .running: return "running"
        case .done: return "done"
        }
    }
}

/// A live part of a run: its label, percent, time left and agent task.
private struct MemberRow: View {
    let member: RunMember
    let compact: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                StateDot(color: Theme.color(member.live.state), size: compact ? 6 : 7)
                Text(member.label)
                    .font(Theme.ui(compact ? 12 : 14, .bold))
                    .foregroundStyle(Theme.text1)
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(facts)
                    .font(Theme.mono(compact ? 11 : 12))
                    .foregroundStyle(Theme.text2)
                    .lineLimit(1)
            }
            if !compact, let percent = member.live.percent {
                Bar(percent: percent, color: Theme.color(member.live.state), height: 2)
            }
        }
        .padding(.vertical, compact ? 6 : 9)
    }

    private var facts: String {
        let task = member.live.session.agentState?.task
        return compactUnits([
            member.live.percent.map { "\($0) %" },
            member.live.state == .waiting ? "needs you" : nil,
            estimateShort(member.live.session.estimate),
            task == member.label ? nil : task,
        ]
        .compactMap { $0 }
        .joined(separator: " · "))

    }
}
