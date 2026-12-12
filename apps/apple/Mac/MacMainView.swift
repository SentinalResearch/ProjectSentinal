import SentinalKit
import SentinalUI
import SwiftUI

/// The main window, as the web's Glass shell: no sidebar, the live island
/// floating at the top (with the places menu), and the current page under it.
struct MacMainView: View {
    @Bindable var model: AppModel
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            MainShell(model: model) {
                Text(model.sourceText)
                Picker("Appearance", selection: $appearance) {
                    ForEach(AppearanceChoice.allCases) { Text($0.title).tag($0.rawValue) }
                }
                Divider()
                Button(model.mode == .mock ? "Leave sample data" : "Sign out") { model.signOut() }
            }
        }
    }
}
