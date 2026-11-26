import SentinalKit
import SentinalUI
import SwiftUI

/// The iPhone and iPad app: the same store and views as the Mac, under the
/// mobile Glass island (no tab bar, no navigation bar). Live Activities for
/// runs come next (F11).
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
    @State private var selection: SessionID?
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            ZStack(alignment: .top) {
                page
                island.padding(.horizontal, 16).padding(.top, 6)
            }
            // Swiping from the left edge goes back, as the mobile spec asks.
            .gesture(DragGesture().onEnded { drag in
                if selection != nil, drag.startLocation.x < 24, drag.translation.width > 80 { selection = nil }
            })
        }
    }

    @ViewBuilder private var page: some View {
        if let id = selection, let live = model.store.sessions[id] {
            SessionDetailView(live: live, machineName: model.store.machine?.name, topInset: 70)
        } else {
            OverviewView(store: model.store, topInset: 70) { selection = $0 }
        }
    }

    private var island: some View {
        let live = selection.flatMap { model.store.sessions[$0] }
        return Island(
            store: model.store,
            location: live?.name ?? "Overview",
            onBack: live == nil ? nil : { selection = nil },
            open: { selection = $0 }
        ) {
            IslandButton {
                Text(model.sourceText)
                Picker("Appearance", selection: $appearance) {
                    ForEach(AppearanceChoice.allCases) { Text($0.title).tag($0.rawValue) }
                }
                Button(model.mode == .mock ? "Leave sample data" : "Sign out", role: .destructive) {
                    selection = nil
                    model.signOut()
                }
            }
        }
    }
}
