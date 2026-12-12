import SentinalKit
import SwiftUI

/// One run (`sentinal watch --group`) as a glass card, as the web's
/// `RunCards` and a future Live Activity: the lead's progress, what each
/// live part is doing, time left, and which parts failed.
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
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                Circle().fill(Theme.toneColor(run.tone)).frame(width: 9, height: 9)
                Button {
                    if let lead = run.lead { open(lead.id) }
                } label: {
                    Text(run.name)
                        .font(Theme.ui(compact ? 15 : 17, .heavy))
                        .tracking(-0.2)
                        .foregroundStyle(Theme.text1)
                        .lineLimit(1)
                }
                .buttonStyle(.plain)
                .disabled(run.lead == nil)
                Spacer()
                if let percent = run.percent {
                    Text("\(percent) %").font(Theme.mono(compact ? 14 : 17, bold: true)).foregroundStyle(Theme.text1)
                }
            }
            if let percent = run.percent {
                Bar(percent: percent, height: 4)
            }
            Text(compactUnits(run.summaryText))
                .font(Theme.ui(compact ? 12 : 13))
                .foregroundStyle(Theme.text2)
            if !run.live.isEmpty {
                VStack(spacing: 0) {
                    ForEach(run.live) { member in
                        RowRule()
                        Button { open(member.id) } label: {
                            MemberRow(member: member, compact: compact).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            ForEach(run.failedParts) { member in
                Button { open(member.id) } label: {
                    HStack(spacing: 6) {
                        StateIcon(state: .failed, size: 14)
                        Text("Failed · \(member.label)")
                            .font(Theme.ui(compact ? 12 : 13, .bold))
                            .foregroundStyle(Theme.color(SessionState.failed))
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassPanel(radius: compact ? 14 : 18, padding: compact ? 12 : 16)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Run \(run.name), \(run.summaryText)")
    }
}

/// A live part of a run: its label, percent, time left and agent task.
private struct MemberRow: View {
    let member: RunMember
    let compact: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(member.label)
                    .font(Theme.ui(compact ? 12.5 : 14, .bold))
                    .foregroundStyle(Theme.text1)
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(facts)
                    .font(Theme.mono(compact ? 11 : 12))
                    .foregroundStyle(Theme.text2)
                    .lineLimit(1)
            }
            if let percent = member.live.percent {
                Bar(percent: percent, height: 2)
            }
        }
        .padding(.vertical, compact ? 6 : 8)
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
