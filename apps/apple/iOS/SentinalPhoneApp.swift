import SentinalKit
import SentinalUI
import SwiftUI

/// The iPhone and iPad app: the same store and views as the Mac, in a
/// navigation stack. Live Activities for runs come next (F11).
@main
struct SentinalPhoneApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup {
            PhoneRootView(model: model)
        }
    }
}

struct PhoneRootView: View {
    @Bindable var model: AppModel
    @State private var path: [SessionID] = []

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            NavigationStack(path: $path) {
                OverviewView(store: model.store) { path.append($0) }
                    .navigationTitle("Sentinal")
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
                                Button("Sign out", systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) {
                                    path = []
                                    model.signOut()
                                }
                            } label: {
                                Image(systemName: "person.crop.circle")
                            }
                        }
                    }
            }
        }
    }
}
