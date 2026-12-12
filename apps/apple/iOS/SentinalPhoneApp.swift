import SentinalKit
import SentinalUI
import SwiftUI

/// The iPhone and iPad app: the same store, pages and island as the Mac,
/// laid out for the phone (no tab bar, no navigation bar). Live Activities
/// for runs come later (F11).
@main
struct SentinalPhoneApp: App {
    @State private var model: AppModel
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    init() {
        Theme.registerFonts()
        _model = State(initialValue: AppModel())
    }

    var body: some Scene {
        WindowGroup {
            PhoneRootView(model: model)
                .sentinalAppearance(appearance)
        }
    }
}

struct PhoneRootView: View {
    @Bindable var model: AppModel
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            MainShell(model: model, islandTop: 6, contentTop: 70) {
                Text(model.sourceText)
                Picker("Appearance", selection: $appearance) {
                    ForEach(AppearanceChoice.allCases) { Text($0.title).tag($0.rawValue) }
                }
                Button(model.mode == .mock ? "Leave sample data" : "Sign out", role: .destructive) { model.signOut() }
            }
            // Swiping from the left edge goes back, as the mobile spec asks.
            .gesture(DragGesture().onEnded { drag in
                if model.navigator.canGoBack, drag.startLocation.x < 24, drag.translation.width > 80 {
                    model.navigator.back()
                }
            })
        }
    }
}
