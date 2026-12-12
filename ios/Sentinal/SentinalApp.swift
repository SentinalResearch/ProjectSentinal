// Sentinal for iPhone. This first slice runs on demo data (ROADMAP 4.N).

import SwiftUI
import SentinalKit

@main
struct SentinalApp: App {
    @State private var store = AppStore()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(store)
                .preferredColorScheme(.dark)
                .tint(Theme.text1)
        }
    }
}

enum AppTab: Hashable {
    case overview, terminals, inbox, settings, search
}

/// The frame: a Liquid Glass tab bar with Search as its own tab.
struct RootView: View {
    @Environment(AppStore.self) private var store
    @State private var tab: AppTab = .overview
    @State private var overviewPath = NavigationPath(RootView.launchPath())

    var body: some View {
        if store.mode == .signedOut {
            ConnectView()
                .overlay(alignment: .top) { Banner(text: store.banner) }
        } else {
            tabs
        }
    }

    private var tabs: some View {
        TabView(selection: $tab) {
            Tab("Overview", systemImage: "square.grid.2x2", value: .overview) {
                NavigationStack(path: $overviewPath) {
                    OverviewView(openInbox: { tab = .inbox }).sessionDestinations()
                }
            }
            Tab("Terminals", systemImage: "apple.terminal", value: .terminals) {
                NavigationStack { TerminalsView().sessionDestinations() }
            }
            Tab("Inbox", systemImage: "tray", value: .inbox) {
                NavigationStack { InboxView().sessionDestinations() }
            }
            .badge(store.overview.needs.count)
            Tab("Settings", systemImage: "gearshape", value: .settings) {
                NavigationStack { SettingsView() }
            }
            Tab(value: .search, role: .search) {
                NavigationStack { SearchView().sessionDestinations() }
            }
        }
        .overlay(alignment: .top) { Banner(text: store.banner) }
        .sensoryFeedback(.success, trigger: store.feedbackTick)
        .onChange(of: store.mode) { _, _ in overviewPath = NavigationPath() }
        .onChange(of: store.credentials?.base) { _, _ in overviewPath = NavigationPath() }
    }
}

extension RootView {
    /// Debug builds accept `--session machine/id` to open a Session at launch (screenshots, UI tests).
    static func launchPath() -> [SessionKey] {
        #if DEBUG
        let args = ProcessInfo.processInfo.arguments
        if let i = args.firstIndex(of: "--session"), i + 1 < args.count {
            let parts = args[i + 1].split(separator: "/")
            if parts.count == 2, let id = UInt64(parts[1]) { return [SessionKey(machineId: String(parts[0]), sessionId: id)] }
        }
        #endif
        return []
    }
}

extension View {
    /// Every list pushes the same Session screen.
    func sessionDestinations() -> some View {
        navigationDestination(for: SessionKey.self) { SessionView(key: $0) }
            .navigationDestination(for: TerminalRoute.self) { TerminalDestination(key: $0.key) }
            .navigationDestination(for: MachineRoute.self) { MachineView(id: $0.id) }
    }
}

/// "Sent y to npm install": a short glass confirmation at the top.
struct Banner: View {
    let text: String?

    var body: some View {
        if let text {
            Label(text, systemImage: "checkmark")
                .font(.subheadline.weight(.medium))
                .padding(.horizontal, 18).padding(.vertical, 12)
                .glassEffect(.regular, in: .capsule)
                .padding(.top, 6)
                .transition(.move(edge: .top).combined(with: .opacity))
                .accessibilityAddTraits(.updatesFrequently)
        }
    }
}
