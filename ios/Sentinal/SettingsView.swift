// Settings: who this iPhone is signed in as, then one row per subject, each
// opening its own page. The main page stays short; the explanations live on
// the pages they explain.

import SwiftUI
import SentinalKit

struct SettingsView: View {
    @Environment(AppStore.self) private var store
    @Environment(PushNotifications.self) private var push
    @AppStorage("settings.appearance") private var appearance: Appearance = .system
    @AppStorage("settings.notifications") private var notifications = true
    @AppStorage("settings.autocomplete") private var autocomplete = true
    @State private var confirmingSignOut = false

    var body: some View {
        List {
            Section { account }
            Section {
                Picker(selection: $appearance) {
                    ForEach(Appearance.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                } label: {
                    SettingLabel("Appearance", icon: "circle.lefthalf.filled")
                }
                .pickerStyle(.menu)
                .ruled()
                NavigationLink { TerminalSettingsView() } label: {
                    SettingLabel("Terminal", icon: "apple.terminal", value: autocomplete ? "Suggestions on" : "Suggestions off")
                }
                .ruled()
                NavigationLink { NotificationSettingsView() } label: {
                    SettingLabel("Notifications", icon: "bell", value: notifications ? (store.mode == .live ? pushStatus : "On") : "Off")
                }
                .ruled()
            } header: {
                SectionHead(title: "This iPhone").sectionHeadInsets()
            }
            if store.mode == .live {
                Section {
                    NavigationLink { MachinesSettingsView() } label: {
                        SettingLabel("Machines", icon: "desktopcomputer", value: "\(store.snapshot.machines.count)")
                    }
                    .ruled()
                    NavigationLink { SignedInAppsView() } label: {
                        SettingLabel("Signed-in apps", icon: "iphone", value: store.devices.map { "\($0.count)" } ?? "")
                    }
                    .ruled()
                } header: {
                    SectionHead(title: "Control").sectionHeadInsets()
                }
            }
            Section {
                LabeledContent {
                    Text(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "—")
                } label: {
                    SettingLabel("Version", icon: "info.circle")
                }
                .ruled()
                if store.mode == .live {
                    Button(role: .destructive) { confirmingSignOut = true } label: {
                        SettingLabel("Sign out…", icon: "rectangle.portrait.and.arrow.right", tint: Theme.destructive)
                    }
                    .ruled()
                }
            } header: {
                SectionHead(title: "About").sectionHeadInsets()
            }
        }
        .settingsList()
        .navigationTitle("Settings")
        .confirmationDialog("Sign out of \(store.controlHost)?", isPresented: $confirmingSignOut, titleVisibility: .visible) {
            Button("Sign out", role: .destructive) { store.signOut() }
        } message: {
            Text("This iPhone will need the owner password again.")
        }
        .task { await store.loadDevices() }
        .refreshable { await store.loadDevices() }
    }

    /// The control and how long this iPhone stays signed in, or the demo.
    @ViewBuilder private var account: some View {
        if store.mode == .live, let credentials = store.credentials {
            HStack(spacing: 14) {
                Mark(size: 30)
                VStack(alignment: .leading, spacing: 3) {
                    Text(store.controlHost).font(.headline).lineLimit(1).truncationMode(.middle)
                    Text("Signed in until \(SettingsView.day(credentials.expiresAt))").font(.footnote).foregroundStyle(Theme.text3)
                }
            }
            .padding(.vertical, 14)
            .ruled()
        } else {
            HStack(spacing: 14) {
                Mark(size: 30)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Demo data").font(.headline)
                    Text("Nothing here reaches a real Machine.").font(.footnote).foregroundStyle(Theme.text3)
                }
                Spacer()
                Button("Connect") { store.leaveDemo() }.buttonStyle(.borderless).font(.subheadline.weight(.semibold))
            }
            .padding(.vertical, 14)
            .ruled()
        }
    }

    /// The short word for the main page; the Notifications page says it in full.
    var pushStatus: String {
        switch push.status {
        case .off: "Off"
        case .asking: "Connecting…"
        case .on: "On"
        case .denied: "Not allowed"
        case .notSetUp: "Not set up"
        case .failed: "Not working"
        }
    }
}

// MARK: - Pages

/// Terminal: suggestions on the compose line.
struct TerminalSettingsView: View {
    @AppStorage("settings.autocomplete") private var autocomplete = true
    @AppStorage("settings.completeFailed") private var completeFailed = false

    var body: some View {
        List {
            Section {
                Toggle("Suggest commands", isOn: $autocomplete).ruled()
                if autocomplete {
                    Toggle("Include ones that failed", isOn: $completeFailed).ruled()
                }
            } header: {
                SectionHead(title: "Compose line").sectionHeadInsets()
            } footer: {
                SettingsFootnote("While you type a command, the Machine suggests lines you ran before there, best first: often, lately, in this folder, and ones that worked. A tap puts the line in the field; nothing runs until you send it.")
            }
        }
        .settingsList()
        .navigationTitle("Terminal")
        .animation(.default, value: autocomplete)
    }
}

/// Notifications, lock-screen answers and the Live Activity.
struct NotificationSettingsView: View {
    @Environment(AppStore.self) private var store
    @Environment(PushNotifications.self) private var push
    @AppStorage("settings.notifications") private var notifications = true
    @AppStorage("settings.liveActivities") private var liveActivities = true
    @AppStorage("settings.liveLayout") private var liveLayout: LiveLayout = .focus
    @AppStorage("settings.lockScreenAnswers") private var lockScreenAnswers = false

    var body: some View {
        List {
            Section {
                Toggle("Notifications", isOn: $notifications).ruled()
                    .onChange(of: notifications) { _, _ in push.sync() }
                if store.mode == .live && notifications {
                    LabeledContent("Status", value: SettingsView.pushStatus(push.status)).ruled()
                }
                Toggle("Answer from the lock screen", isOn: $lockScreenAnswers).ruled()
                    .onChange(of: lockScreenAnswers) { _, _ in push.installCategories() }
            } header: {
                SectionHead(title: "Notifications").sectionHeadInsets()
            } footer: {
                SettingsFootnote("Notifications come from your control through Apple. They name the Machine, the terminal and what happened, never its output. A lock-screen answer needs Face ID, answers only the question it was asked for, and goes in the audit log.")
            }
            Section {
                Toggle("Live Activity", isOn: $liveActivities).ruled()
                    .onChange(of: liveActivities) { _, _ in
                        LiveActivities.shared.show(LiveActivities.summary(store, layout: liveLayout, appearance: LiveActivities.savedAppearance),
                                                   control: store.controlHost)
                    }
                if liveActivities {
                    Picker("Lock screen", selection: $liveLayout) {
                        Text("One terminal").tag(LiveLayout.focus)
                        Text("List of three").tag(LiveLayout.list)
                    }
                    .pickerStyle(.menu)
                    .ruled()
                }
            } header: {
                SectionHead(title: "Lock screen").sectionHeadInsets()
            } footer: {
                SettingsFootnote("While terminals wait for you or run, the lock screen and the Dynamic Island show how many, and one terminal large or the first three, by name, never their output. A bar shows only when a terminal reports how far it has got: a percent, or an AI agent's steps. It follows Appearance. Sentinal updates it while the app is open; after 15 minutes away it says it is not current, and the running times keep counting.")
            }
        }
        .settingsList()
        .navigationTitle("Notifications")
    }
}

/// How each Machine's terminals reach this iPhone.
struct MachinesSettingsView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        List {
            Section {
                ForEach(store.snapshot.machines) { machine in
                    LabeledContent(machine.displayName, value: Self.coverage(machine)).ruled()
                }
            } header: {
                SectionHead(title: "Machines", value: "\(store.snapshot.machines.count)").sectionHeadInsets()
            } footer: {
                SettingsFootnote("\"Asked directly\" means its worker sends no summary to the control, so the app asks the Machine itself every 10 s.")
            }
        }
        .settingsList()
        .navigationTitle("Machines")
    }

    /// "3 terminals · live", "5 terminals · asked directly", "offline".
    static func coverage(_ machine: ControlProjectedMachine) -> String {
        let count = machine.sessions.count
        let terminals = "\(count) terminal\(count == 1 ? "" : "s")"
        if machine.registryStatus != .online { return "\(terminals) · \(machine.registryStatus.wire.lowercased())" }
        if !machine.projectionAvailable { return "\(terminals) · asked directly" }
        if machine.omittedSessions > 0 { return "\(terminals) · \(machine.omittedSessions) more asked directly" }
        return "\(terminals) · \(machine.freshness.wire.lowercased())"
    }
}

/// The owner's signed-in apps: this iPhone marked, any of them signed out.
struct SignedInAppsView: View {
    @Environment(AppStore.self) private var store
    @State private var leaving: DeviceSignIn?

    var body: some View {
        List {
            Section {
                if let devices = store.devices {
                    ForEach(devices) { device in
                        HStack(alignment: .firstTextBaseline) {
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(spacing: 8) {
                                    Text(device.name)
                                    if device.id == store.credentials?.deviceId {
                                        Text("This iPhone").font(.caption.weight(.semibold)).foregroundStyle(Theme.accentText)
                                    }
                                }
                                Text("Last used \(SettingsView.day(device.lastActiveAt)) · until \(SettingsView.day(device.expiresAt))")
                                    .font(.footnote).foregroundStyle(Theme.text3)
                            }
                            Spacer()
                            Button("Sign out", role: .destructive) { leaving = device }
                                .buttonStyle(.borderless).font(.subheadline)
                        }
                        .padding(.vertical, 6)
                        .ruled()
                    }
                } else {
                    Text("Your control doesn't list signed-in apps yet.").font(.subheadline).foregroundStyle(Theme.text3).ruled()
                }
            } header: {
                SectionHead(title: "Signed-in apps", value: store.devices.map { "\($0.count)" } ?? "").sectionHeadInsets()
            } footer: {
                SettingsFootnote("Apps signed in to this control. Each stays signed in 30 days from its last use. Browsers aren't listed here.")
            }
        }
        .settingsList()
        .navigationTitle("Signed-in apps")
        .task { await store.loadDevices() }
        .refreshable { await store.loadDevices() }
        .confirmationDialog("Sign out \(leaving?.name ?? "")?", isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }),
                            titleVisibility: .visible, presenting: leaving) { device in
            Button("Sign out", role: .destructive) { Task { await store.signOutDevice(device) } }
        } message: { device in
            Text(device.id == store.credentials?.deviceId
                 ? "This iPhone will need the owner password again."
                 : "That app will need the owner password again.")
        }
    }
}

// MARK: - Pieces

extension SettingsView {
    static func day(_ ms: Int64) -> String {
        Date(timeIntervalSince1970: TimeInterval(ms) / 1000).formatted(date: .abbreviated, time: .omitted)
    }

    static func pushStatus(_ status: PushNotifications.Status) -> String {
        switch status {
        case .off: "Off"
        case .asking: "Connecting…"
        case .on: "On"
        case .denied: "Allow them in iOS Settings"
        case .notSetUp: "Not set up on the control"
        case let .failed(reason): reason
        }
    }
}

/// A settings row: a quiet glyph, the name, and its current value on the right.
struct SettingLabel: View {
    let title: String
    let icon: String
    var value: String = ""
    var tint: Color = Theme.text1

    init(_ title: String, icon: String, value: String = "", tint: Color = Theme.text1) {
        self.title = title; self.icon = icon; self.value = value; self.tint = tint
    }

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: icon).font(.body).foregroundStyle(tint == Theme.text1 ? Theme.text2 : tint).frame(width: 24)
            Text(title).foregroundStyle(tint)
            Spacer(minLength: 8)
            if !value.isEmpty {
                Text(value).font(.subheadline).foregroundStyle(Theme.text3).lineLimit(1)
            }
        }
        .padding(.vertical, 4)
    }
}

struct SettingsFootnote: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.footnote).foregroundStyle(Theme.text3).padding(.horizontal, Theme.margin).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.ground)
            .listRowInsets(EdgeInsets())
    }
}

extension View {
    /// Every settings page: plain rows on the ground, blue switches.
    func settingsList() -> some View {
        listStyle(.plain)
            .listSectionSpacing(32)
            .tint(Theme.accent)
            .scrollContentBackground(.hidden)
            .background(Theme.ground)
    }
}
