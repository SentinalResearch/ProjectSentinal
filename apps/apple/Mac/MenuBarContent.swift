import AppKit
import SentinalKit
import SentinalUI
import SwiftUI

/// The menu bar panel: the summary, compact run cards, what needs you,
/// and a way into the main window.
struct MenuBarContent: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(model.mode == .signedOut ? "Not signed in" : model.store.summary.text)
                    .font(.headline)
                Text(model.sourceText).font(.caption).foregroundStyle(.secondary)
                ConnectionBanner(state: model.store.connection)
            }

            if model.mode != .signedOut {
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(model.store.runs) { run in
                            RunCardView(run: run, compact: true) { _ in openMain() }
                        }
                        let waiting = model.store.needingOwner.filter { ($0.session.group ?? "").isEmpty }
                        if !waiting.isEmpty {
                            Text("NEEDS YOU").font(.caption2.weight(.semibold).monospaced()).foregroundStyle(.secondary)
                            ForEach(waiting) { live in
                                Button(action: openMain) { SessionRowView(live: live) }.buttonStyle(.plain)
                            }
                        }
                    }
                }
                .frame(maxHeight: 460)
            }

            Divider()
            HStack {
                Button("Open Sentinal", action: openMain)
                Spacer()
                Button("Quit") { NSApplication.shared.terminate(nil) }
            }
        }
        .padding(14)
        .frame(width: 360)
    }

    private func openMain() {
        openWindow(id: "main")
        NSApplication.shared.activate()
    }
}
