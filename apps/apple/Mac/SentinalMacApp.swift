import SentinalKit
import SentinalUI
import SwiftUI

/// The Mac app: a main window and a menu bar extra, both reading one store.
@main
struct SentinalMacApp: App {
    @State private var model: AppModel

    init() {
        let model = AppModel()
        _model = State(initialValue: model)
        Snapshot.runIfAsked(model: model)
    }

    var body: some Scene {
        Window("Sentinal", id: "main") {
            MacMainView(model: model)
                .frame(minWidth: 760, minHeight: 520)
        }
        .defaultSize(width: 1080, height: 720)

        MenuBarExtra {
            MenuBarContent(model: model)
        } label: {
            MenuBarLabel(model: model)
        }
        .menuBarExtraStyle(.window)
    }
}

/// The menu bar title: an icon plus "2 running · 1 needs you · 4 m left".
struct MenuBarLabel: View {
    let model: AppModel

    var body: some View {
        let summary = model.store.summary
        HStack(spacing: 4) {
            Image(systemName: summary.needsOwner > 0 ? "exclamationmark.circle.fill" : "dot.radiowaves.left.and.right")
            if model.mode != .signedOut && summary.text != "All quiet" {
                Text(summary.text).monospacedDigit()
            }
        }
    }
}
