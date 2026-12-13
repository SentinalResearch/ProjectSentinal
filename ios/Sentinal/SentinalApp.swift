// Sentinal for iPhone (ROADMAP 4.N): demo data, or the owner's control over Tailscale.

import SwiftUI
import SentinalKit

@main
struct SentinalApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(delegate.store)
                .environment(delegate.push)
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
    @Environment(PushNotifications.self) private var push
    @Environment(\.scenePhase) private var scenePhase
    @State private var tab: AppTab = .overview
    @State private var overviewPath = NavigationPath(RootView.launchPath())
    @AppStorage("settings.appearance") private var appearance: Appearance = .system
    @AppStorage("settings.liveLayout") private var liveLayout: LiveLayout = .focus

    var body: some View {
        Group {
            if store.mode == .signedOut {
                ConnectView()
                    .overlay(alignment: .top) { Banner(text: store.banner) }
            } else {
                tabs
            }
        }
        .onChange(of: appearance, initial: true) { _, choice in Self.apply(choice) }
        .onChange(of: liveSummary, initial: true) { _, summary in LiveActivities.shared.show(summary, control: store.controlHost) }
        .onChange(of: scenePhase) { _, phase in if phase == .background { LiveActivities.shared.refreshStaleDate() } }
        // `sentinal://session/<machine>/<id>`, from the Live Activity: opens that terminal's page, nothing more.
        .onOpenURL { url in
            if let key = LiveSummary.session(from: url), store.mode != .signedOut { store.openRequest = key }
        }
    }

    /// What the Live Activity shows; only for a real control, never the demo.
    private var liveSummary: LiveSummary? {
        LiveActivities.summary(store, layout: liveLayout, appearance: appearance)
    }

    /// Set on the windows, not with `preferredColorScheme`, so going back to System follows iOS again.
    static func apply(_ choice: Appearance) {
        let style: UIUserInterfaceStyle = switch choice {
        case .system: .unspecified
        case .light: .light
        case .dark: .dark
        }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows { window.overrideUserInterfaceStyle = style }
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
        .onChange(of: store.mode) { _, _ in overviewPath = NavigationPath(); push.sync() }
        .onChange(of: store.credentials?.base) { _, _ in overviewPath = NavigationPath(); push.sync() }
        .onAppear { push.sync() }
        .onChange(of: scenePhase) { _, phase in if phase == .active { push.sync() } }
        .onChange(of: store.openRequest, initial: true) { _, key in
            guard let key else { return }
            tab = .overview
            overviewPath = NavigationPath([key])
            store.openRequest = nil
        }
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
