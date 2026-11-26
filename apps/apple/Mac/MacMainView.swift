import SentinalKit
import SentinalUI
import SwiftUI

/// The main window, as the web's Glass shell: no sidebar, the live island
/// floating at the top, and either the dashboard or one Session under it.
struct MacMainView: View {
    @Bindable var model: AppModel
    @State private var selection: SessionID?
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    init(model: AppModel, selection: SessionID? = nil) {
        self.model = model
        _selection = State(initialValue: selection)
    }

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            ZStack(alignment: .top) {
                page
                island.padding(.top, 14)
            }
        }
    }

    @ViewBuilder private var page: some View {
        if let id = selection, let live = model.store.sessions[id] {
            SessionDetailView(live: live, machineName: model.store.machine?.name)
        } else {
            OverviewView(store: model.store) { selection = $0 }
        }
    }

    private var island: some View {
        let live = selection.flatMap { model.store.sessions[$0] }
        return Island(
            store: model.store,
            location: live?.name ?? "Overview",
            context: live == nil ? nil : model.store.machine?.name,
            onBack: live == nil ? nil : { selection = nil },
            open: { selection = $0 }
        ) {
            IslandButton {
                Text(model.sourceText)
                Picker("Appearance", selection: $appearance) {
                    ForEach(AppearanceChoice.allCases) { Text($0.title).tag($0.rawValue) }
                }
                Divider()
                Button(model.mode == .mock ? "Leave sample data" : "Sign out") {
                    selection = nil
                    model.signOut()
                }
            }
        }
    }
}
