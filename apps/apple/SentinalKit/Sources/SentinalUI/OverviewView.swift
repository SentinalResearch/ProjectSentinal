import SentinalKit
import SwiftUI

/// The home screen on both apps, laid out like sentinalresearch.com: a mono
/// overline, a large Archivo headline with one blue phrase, then ruled
/// sections for runs, what needs the owner, and every other Session.
public struct OverviewView: View {
    let store: SessionStore
    let open: (SessionID) -> Void

    public init(store: SessionStore, open: @escaping (SessionID) -> Void) {
        self.store = store
        self.open = open
    }

    public var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 40) {
                VStack(alignment: .leading, spacing: 14) {
                    Overline([store.machine?.name, connectionWord].compactMap { $0 }.joined(separator: " · "))
                    Headline(summary: store.summary, size: 44)
                    ConnectionBanner(state: store.connection)
                }

                let runs = store.runs
                if !runs.isEmpty {
                    RuledSection(title: "Runs", detail: "\(runs.count)") {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 340), spacing: 36, alignment: .top)],
                                  alignment: .leading, spacing: 36) {
                            ForEach(runs) { run in RunCardView(run: run, open: open) }
                        }
                    }
                }

                let waiting = store.needingOwner
                if !waiting.isEmpty {
                    RuledSection(title: "Needs you", detail: "\(waiting.count)") { rows(waiting) }
                }

                let others = store.ungrouped.filter { !$0.needsOwner }
                if !others.isEmpty {
                    RuledSection(title: "Sessions", detail: "\(others.count)") { rows(others) }
                }

                if store.visible.isEmpty && store.connection == .connected {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("No Sessions yet.").font(Theme.ui(18, .bold)).foregroundStyle(Theme.text1)
                        Text("sentinal watch -- <command>").font(Theme.mono(13)).foregroundStyle(Theme.text2)
                    }
                }
            }
            .padding(.horizontal, 32)
            .padding(.vertical, 28)
            .frame(maxWidth: 1120, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .sentinalGround()
    }

    private var connectionWord: String {
        switch store.connection {
        case .connected: return "live"
        case .connecting: return "connecting"
        case .reconnecting: return "reconnecting"
        case .failed: return "offline"
        case .idle: return "idle"
        }
    }

    private func rows(_ sessions: [LiveSession]) -> some View {
        VStack(spacing: 0) {
            ForEach(sessions) { live in
                Button { open(live.id) } label: {
                    SessionRowView(live: live).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                RowRule()
            }
        }
    }
}

/// The summary as a headline: Archivo 800, tight, with one phrase in blue
/// (what needs the owner, else what failed, else the time left).
public struct Headline: View {
    let summary: Summary
    var size: CGFloat = 44

    public init(summary: Summary, size: CGFloat = 44) {
        self.summary = summary
        self.size = size
    }

    public var body: some View {
        phrases.enumerated().reduce(Text("")) { text, item in
            let (index, phrase) = item
            let piece = Text(phrase + (index == phrases.count - 1 ? "." : ", "))
                .foregroundStyle(index == accentIndex ? Theme.accentText : Theme.text1)
            return text + piece
        }
        .font(Theme.ui(size, .heavy))
        .tracking(-0.045 * size)
        .lineSpacing(-size * 0.08)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var phrases: [String] {
        var list: [String] = []
        if summary.running > 0 { list.append("\(summary.running) running") }
        if summary.needsOwner > 0 { list.append("\(summary.needsOwner) needs you") }
        if summary.failed > 0 { list.append("\(summary.failed) failed") }
        if let left = summary.leftSecs { list.append("\(compactDuration(left)) left") }
        return list.isEmpty ? ["All quiet"] : list
    }

    private var accentIndex: Int? {
        if let index = phrases.firstIndex(where: { $0.hasSuffix("needs you") }) { return index }
        if let index = phrases.firstIndex(where: { $0.hasSuffix("failed") }) { return index }
        return phrases.firstIndex(where: { $0.hasSuffix("left") })
    }
}
