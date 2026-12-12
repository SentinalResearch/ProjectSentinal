import SentinalKit
import SentinalUI
import SwiftUI

/// The Mac app: a main window and a menu bar extra, both reading one store.
@main
struct SentinalMacApp: App {
    @State private var model: AppModel
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    init() {
        Theme.registerFonts()
        let model = AppModel()
        _model = State(initialValue: model)
        Snapshot.runIfAsked(model: model)
    }

    var body: some Scene {
        Window("Sentinal", id: "main") {
            MacMainView(model: model)
                .frame(minWidth: 820, minHeight: 560)
                .ignoresSafeArea()
                .sentinalAppearance(appearance)
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1280, height: 820)

        MenuBarExtra {
            MenuBarContent(model: model)
                .sentinalAppearance(appearance)
        } label: {
            MenuBarLabel(model: model)
        }
        .menuBarExtraStyle(.window)
    }
}

/// The menu bar title: the Sentinal mark plus "2 running · 1 needs you · 4m left".
struct MenuBarLabel: View {
    let model: AppModel

    var body: some View {
        let summary = model.store.summary
        HStack(spacing: 4) {
            Image(nsImage: MenuBarMark.image)
            if model.mode != .signedOut && summary.text != "All quiet" {
                Text(compactUnits(summary.text)).monospacedDigit()
            }
        }
    }
}
