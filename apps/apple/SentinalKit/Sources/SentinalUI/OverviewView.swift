import SentinalKit
import SwiftUI

/// The home screen on both apps: the summary line, run cards, what needs
/// the owner, then every other Session.
public struct OverviewView: View {
    let store: SessionStore
    let open: (SessionID) -> Void

    public init(store: SessionStore, open: @escaping (SessionID) -> Void) {
        self.store = store
        self.open = open
    }

    public var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(store.summary.text).font(.title2.weight(.semibold))
                    if let machine = store.machine {
                        Text(machine.name).font(.subheadline).foregroundStyle(.secondary)
                    }
                    ConnectionBanner(state: store.connection)
                }

                let runs = store.runs
                if !runs.isEmpty {
                    section("Runs") {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 300), spacing: 14)], spacing: 14) {
                            ForEach(runs) { run in RunCardView(run: run, open: open) }
                        }
                    }
                }

                let waiting = store.needingOwner
                if !waiting.isEmpty {
                    section("Needs you") { rows(waiting) }
                }

                let others = store.ungrouped.filter { !$0.needsOwner }
                if !others.isEmpty {
                    section("Sessions") { rows(others) }
                }

                if store.visible.isEmpty && store.connection == .connected {
                    ContentUnavailableView(
                        "No Sessions yet", systemImage: "terminal",
                        description: Text("Start one with `sentinal watch -- <command>` on the Machine."))
                }
            }
            .padding(20)
            .frame(maxWidth: 1100, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
    }

    private func section<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title.uppercased())
                .font(.caption.weight(.semibold).monospaced())
                .foregroundStyle(.secondary)
            content()
        }
    }

    private func rows(_ sessions: [LiveSession]) -> some View {
        VStack(spacing: 0) {
            ForEach(Array(sessions.enumerated()), id: \.element.id) { index, live in
                if index > 0 { Divider() }
                Button { open(live.id) } label: {
                    SessionRowView(live: live).padding(.vertical, 6).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .cardStyle()
    }
}
