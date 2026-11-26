import SentinalKit
import SentinalUI
import SwiftUI

/// The iPhone and iPad app: the same store and views as the Mac, in a
/// navigation stack. Live Activities for runs come next (F11).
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
    @State private var path: [SessionID] = []
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            NavigationStack(path: $path) {
                OverviewView(store: model.store) { path.append($0) }
                    .navigationTitle("")
                    .toolbar {
                        ToolbarItem(placement: .topBarLeading) { SentinalLockup(size: 15) }
                    }
                    .navigationDestination(for: SessionID.self) { id in
                        if let live = model.store.sessions[id] {
                            SessionDetailView(live: live, machineName: model.store.machine?.name)
                        } else {
                            ContentUnavailableView("This Session is gone", systemImage: "terminal")
                        }
                    }
                    .toolbar {
                        ToolbarItem(placement: .topBarTrailing) {
                            Menu {
                                Text(model.sourceText)
                                Picker("Appearance", selection: $appearance) {
                                    ForEach(AppearanceChoice.allCases) { Text($0.title).tag($0.rawValue) }
                                }
                                Button("Sign out", systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) {
                                    path = []
                                    model.signOut()
                                }
                            } label: {
                                Image(systemName: "ellipsis")
                            }
                        }
                    }
            }
        }
    }
}
