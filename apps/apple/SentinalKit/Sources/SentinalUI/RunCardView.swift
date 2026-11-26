import SentinalKit
import SwiftUI

/// One run (`sentinal watch --group`) as a card, like the web's `RunCards`
/// and a future Live Activity: the lead's progress, what each live part is
/// doing, time left, and which parts failed.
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
        VStack(alignment: .leading, spacing: compact ? 6 : 10) {
            header
            if let percent = run.percent {
                Bar(percent: percent, color: Theme.color(run.tone), height: compact ? 4 : 6)
            }
            Text(run.summaryText)
                .font(compact ? .caption : .subheadline)
                .foregroundStyle(.secondary)
            if !run.live.isEmpty {
                VStack(alignment: .leading, spacing: compact ? 4 : 8) {
                    ForEach(run.live) { member in
                        MemberRow(member: member, compact: compact)
                            .contentShape(Rectangle())
                            .onTapGesture { open(member.id) }
                    }
                }
            }
            ForEach(run.failedParts) { member in
                Button { open(member.id) } label: {
                    Label("Failed · \(member.label)", systemImage: "xmark.octagon.fill")
                        .font(compact ? .caption : .subheadline)
                        .foregroundStyle(.red)
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardStyle()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Run \(run.name), \(run.summaryText)")
    }

    private var header: some View {
        HStack(spacing: 8) {
            StateDot(color: Theme.color(run.tone))
            Button {
                if let lead = run.lead { open(lead.id) }
            } label: {
                Text(run.name).font(compact ? .subheadline.weight(.semibold) : .headline)
            }
            .buttonStyle(.plain)
            .disabled(run.lead == nil)
            Spacer()
            if let percent = run.percent {
                Text("\(percent)%")
                    .font(compact ? .subheadline.weight(.semibold) : .headline)
                    .monospacedDigit()
            }
        }
    }
}

/// A live part of a run: its label, percent, time left and agent task.
private struct MemberRow: View {
    let member: RunMember
    let compact: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                StateDot(color: Theme.color(member.live.state))
                Text(member.label)
                    .font(compact ? .caption : .callout)
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(facts)
                    .font(compact ? .caption2 : .caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                    .lineLimit(1)
            }
            if !compact, let percent = member.live.percent {
                Bar(percent: percent, color: Theme.color(member.live.state), height: 3)
            }
        }
    }

    private var facts: String {
        let task = member.live.session.agentState?.task
        return [
            member.live.percent.map { "\($0)%" },
            member.live.state == .waiting ? "needs you" : nil,
            estimateShort(member.live.session.estimate),
            task == member.label ? nil : task,
        ]
        .compactMap { $0 }
        .joined(separator: " · ")
    }
}
