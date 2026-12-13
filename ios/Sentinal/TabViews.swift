// Terminals, Inbox, Settings and History: plain ruled lists on the same rows.

import SwiftUI
import SentinalKit

/// One Session in a ruled list: glyph, name, Machine and state.
struct PlainSessionRow: View {
    let row: SessionRow

    var body: some View {
        NavigationLink(value: row.key) {
            HStack(spacing: 16) {
                StateGlyph(state: row.state, size: 20)
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.name).font(.body.weight(.medium))
                    Text("\(row.machineName) · \(Theme.word(row.state).lowercased())").font(.footnote).foregroundStyle(Theme.text3)
                }
            }
            .frame(minHeight: 60)
        }
    }
}

/// Every terminal in one flat list: search by name, Machine or command; narrow
/// to one Machine from the menu; finished ones folded away. Tap opens the
/// terminal; swipe or long-press for Details and End terminal….
struct TerminalsView: View {
    @Environment(AppStore.self) private var store
    @State private var creating = false
    @State private var pendingTerminal: SessionKey?
    @State private var openTerminal: TerminalRoute?
    @State private var detailRoute: SessionKey?
    @State private var machineRoute: MachineRoute?
    @State private var ending: SessionRow?
    @State private var query = ""
    @State private var machine: String?
    @State private var showFinished = false
    @State private var agentsOnly = false

    var body: some View {
        let machines = OverviewView.ordered(store.snapshot.machines)
        let rows = store.allRows
            .filter { machine == nil || $0.key.machineId == machine }
            .filter { !agentsOnly || $0.agent != nil }
            .filter { matches($0) }
            .sorted { a, b in
                let oa = Self.order(a.state), ob = Self.order(b.state)
                return oa != ob ? oa < ob : a.startedAt > b.startedAt
            }
        let live = rows.filter { Self.live($0.state) }
        let finished = rows.filter { !Self.live($0.state) }
        List {
            Section {
                if live.isEmpty {
                    Text(query.isEmpty && !agentsOnly ? "No terminals running. Tap + to start one."
                         : agentsOnly && query.isEmpty ? "No AI agent is running." : "No running terminal matches.")
                        .font(.subheadline).foregroundStyle(Theme.text3).ruled()
                }
                ForEach(live) { row in item(row) }
            } header: {
                SectionHead(title: (machine.flatMap { id in machines.first { $0.machineId == id }?.displayName } ?? "All Machines")
                                + (agentsOnly ? " · Agents" : ""),
                            value: "\(live.count)").sectionHeadInsets()
            }
            if !finished.isEmpty {
                Section {
                    FinishedToggle(count: finished.count, open: $showFinished).ruled()
                    if showFinished || !query.isEmpty {
                        ForEach(finished) { row in item(row) }
                    }
                }
            }
            let hiddenCount = store.hiddenRows.count
            if hiddenCount > 0 && query.isEmpty {
                Section {
                    NavigationLink(value: HiddenRoute()) {
                        Text("Hidden · \(hiddenCount)").font(.subheadline).foregroundStyle(Theme.text3)
                    }
                    .ruled()
                }
            }
            Color.clear.frame(height: 40).listRowBackground(Theme.ground).listRowSeparator(.hidden)
        }
        .listStyle(.plain)
        .listSectionSpacing(24)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Terminals")
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .automatic), prompt: "Name, Machine or command")
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    Picker("Machine", selection: $machine) {
                        Text("All Machines").tag(String?.none)
                        ForEach(machines) { m in
                            Text(OverviewView.online(m) ? m.displayName : "\(m.displayName) (offline)").tag(Optional(m.machineId))
                        }
                    }
                    Toggle("AI agents only", systemImage: "sparkles", isOn: $agentsOnly)
                    if let machine {
                        Divider()
                        NavigationLink(value: MachineRoute(id: machine)) { Label("Machine details", systemImage: "desktopcomputer") }
                    }
                } label: {
                    Image(systemName: machine == nil && !agentsOnly ? "line.3.horizontal.decrease" : "line.3.horizontal.decrease.circle.fill")
                }
                .accessibilityLabel("Filter")
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button { creating = true } label: { Image(systemName: "plus") }
                    .accessibilityLabel("New terminal")
            }
        }
        .sheet(isPresented: $creating, onDismiss: {
            if let key = pendingTerminal {
                pendingTerminal = nil
                openTerminal = TerminalRoute(key: key)
            }
        }) {
            NewTerminalSheet(machineId: machine) { key in
                pendingTerminal = key
                creating = false
            }
            .presentationDetents([.medium])
            .presentationDragIndicator(.visible)
        }
        .navigationDestination(item: $openTerminal) { route in TerminalDestination(key: route.key) }
        .navigationDestination(item: $detailRoute) { key in SessionView(key: key) }
        .navigationDestination(item: $machineRoute) { route in MachineView(id: route.id) }
        .navigationDestination(for: HiddenRoute.self) { _ in HiddenView() }
        .confirmationDialog("End \(ending?.name ?? "this terminal")?", isPresented: Binding(get: { ending != nil }, set: { if !$0 { ending = nil } }),
                            titleVisibility: .visible) {
            Button("End terminal", role: .destructive) { if let ending { store.endTerminal(ending.key) } }
        } message: {
            Text("Ends the shell and everything running in it on \(ending?.machineName ?? "its Machine"). This cannot be undone.")
        }
    }

    private func item(_ row: SessionRow) -> some View {
        TerminalRow(row: row, showMachine: machine == nil)
            .ruled()
            .swipeActions(edge: .trailing) {
                if row.canSendInput && Self.live(row.state) {
                    Button("End…", systemImage: "xmark.circle", role: .destructive) { ending = row }
                        .tint(Theme.destructive)
                }
            }
            .swipeActions(edge: .trailing) {
                if !Self.live(row.state) {
                    Button("Hide", systemImage: "eye.slash") { store.hide(row.key) }.tint(.gray)
                }
            }
            .swipeActions(edge: .leading) {
                Button("Details", systemImage: "info.circle") { detailRoute = row.key }.tint(.gray)
            }
            .contextMenu {
                Button("Details", systemImage: "info.circle") { detailRoute = row.key }
                Button(row.machineName, systemImage: "desktopcomputer") { machineRoute = MachineRoute(id: row.key.machineId) }
                if row.canSendInput && Self.live(row.state) {
                    Button("End terminal…", systemImage: "xmark.circle", role: .destructive) { ending = row }
                }
            }
    }

    private func matches(_ row: SessionRow) -> Bool {
        let term = query.trimmingCharacters(in: .whitespaces)
        guard !term.isEmpty else { return true }
        return [row.name, row.machineName, row.command ?? "", row.agent ?? ""].contains { $0.localizedCaseInsensitiveContains(term) }
    }

    /// What needs you first, then running, then idle; finished last.
    static func order(_ state: SessionState) -> Int {
        switch state {
        case .waiting, .failed, .stalled: 0
        case .running: 1
        case .idle, .created: 2
        default: 3
        }
    }

    static func live(_ state: SessionState) -> Bool {
        [.running, .waiting, .stalled, .idle, .created].contains(state)
    }
}

/// A terminal to open: its own route, so the Session page and the terminal can both be pushed.
struct TerminalRoute: Hashable, Identifiable {
    let key: SessionKey
    var id: SessionKey { key }
}

/// Builds the terminal screen without reallocating its session on parent re-renders.
struct TerminalDestination: View {
    let key: SessionKey

    var body: some View { TerminalScreen(key: key) }
}

/// CPU, memory, GPU and video memory as thin numbers, live from the Machine.
struct MetricsStrip: View {
    let sample: ProjectedMetrics

    var body: some View {
        let cpuText = OverviewModel.clampedPercent(sample.cpuPercent).map(String.init) ?? "—"
        let cells: [(String, String, String)] = [
            ("CPU", cpuText, "%"),
            ("RAM", Self.gigabytes(sample.ramUsedBytes), sample.ramTotalBytes.map { "/ \(Self.gigabytes($0)) GB" } ?? "GB"),
        ] + (sample.gpuPercent.flatMap(OverviewModel.clampedPercent).map { [("GPU", "\($0)", "%")] } ?? [])
          + (sample.vramUsedBytes.map { [("VRAM", Self.gigabytes($0), sample.vramTotalBytes.map { "/ \(Self.gigabytes($0)) GB" } ?? "GB")] } ?? [])
        HStack(alignment: .top, spacing: 0) {
            ForEach(cells.filter { $0.1 != "—" }, id: \.0) { label, value, unit in
                VStack(alignment: .leading, spacing: 2) {
                    Text(label).font(.overline).tracking(0.9).foregroundStyle(Theme.text3)
                    HStack(alignment: .firstTextBaseline, spacing: 3) {
                        Text(value).font(.thin(24)).monospacedDigit()
                        Text(unit).font(.caption).foregroundStyle(Theme.text3)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
            }
        }
    }

    static func gigabytes(_ bytes: UInt64?) -> String {
        guard let bytes else { return "—" }
        let gb = Double(bytes) / 1_073_741_824
        return gb >= 10 ? "\(Int(gb.rounded()))" : String(format: "%.1f", gb)
    }
}

/// One terminal: state, name, and where it runs; tap opens it.
struct TerminalRow: View {
    let row: SessionRow
    var showMachine = true

    var body: some View {
        // Full-capture terminals open their screen: live and typeable, or ended and read only
        // (what it printed). Watch-only Sessions have no screen: open their details.
        if row.capture == .full && (row.canSendInput || !TerminalsView.live(row.state)) {
            NavigationLink(value: TerminalRoute(key: row.key)) { label }
        } else {
            NavigationLink(value: row.key) { label }
        }
    }

    private var label: some View {
        HStack(spacing: 14) {
            StateGlyph(state: row.state, size: 20)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.name).font(.body.weight(.medium)).lineLimit(1)
                Text(meta).font(.footnote).foregroundStyle(Theme.text3).lineLimit(1)
                if let agent = row.agent {
                    Text(agent).font(.footnote)
                        .foregroundStyle(row.agentNeedsYou ? Theme.color(.waiting) : Theme.accentText).lineLimit(2)
                }
            }
            Spacer(minLength: 0)
        }
        .frame(minHeight: 58)
        .opacity(TerminalsView.live(row.state) ? 1 : 0.55)
    }

    private var meta: String {
        var parts: [String] = []
        if showMachine { parts.append(row.machineName) }
        parts.append(Theme.word(row.state).lowercased())
        if let command = row.command { parts.append(command) }
        if row.capture != .full { parts.append("watch only") }
        if let code = row.exitCode, !TerminalsView.live(row.state) { parts.append("exit \(code)") }
        return parts.joined(separator: " · ")
    }
}

/// Start a terminal: which Machine, optionally a folder and a name.
struct NewTerminalSheet: View {
    @Environment(AppStore.self) private var store
    @State private var machineId: String?
    let opened: (SessionKey) -> Void

    /// `machineId` preselects the Machine whose + was tapped.
    init(machineId: String?, opened: @escaping (SessionKey) -> Void) {
        _machineId = State(initialValue: machineId)
        self.opened = opened
    }
    @State private var folder = ""
    @State private var title = ""
    @State private var working = false
    @State private var error: String?

    var body: some View {
        let online = store.snapshot.machines.filter { $0.registryStatus == .online && $0.freshness != .offline }
        let targetId = online.first(where: { $0.machineId == machineId })?.machineId ?? online.first?.machineId
        VStack(alignment: .leading, spacing: 20) {
            Text("New terminal").font(.heading(28)).tracking(-0.8)
            VStack(alignment: .leading, spacing: 0) {
                SectionHead(title: "Machine")
                ScrollView(.horizontal) {
                    HStack(spacing: 8) {
                        ForEach(online) { machine in
                            let selected = targetId == machine.machineId
                            Button(machine.displayName) { machineId = machine.machineId }
                                .font(.subheadline.weight(selected ? .semibold : .regular))
                                .padding(.horizontal, 14).frame(height: 36)
                                .foregroundStyle(selected ? Color.black : Theme.text1)
                                .background(selected ? Theme.text1 : Color.clear, in: Capsule())
                                .overlay(Capsule().strokeBorder(selected ? Color.clear : Theme.outline, lineWidth: 1))
                                .buttonStyle(.plain)
                                .accessibilityAddTraits(selected ? .isSelected : [])
                        }
                    }
                    .padding(.vertical, 12)
                }
                .scrollIndicators(.hidden)
                TextField("Folder", text: $folder, prompt: Text("Folder (default: home)").foregroundStyle(Theme.text3))
                    .font(.mono(15)).textInputAutocapitalization(.never).autocorrectionDisabled()
                    .frame(minHeight: 48).overlay(alignment: .bottom) { Rectangle().fill(Theme.hairline).frame(height: 1) }
                TextField("Name", text: $title, prompt: Text("Name (optional)").foregroundStyle(Theme.text3))
                    .frame(minHeight: 48).overlay(alignment: .bottom) { Rectangle().fill(Theme.hairline).frame(height: 1) }
            }
            if let error { Text(error).font(.footnote).foregroundStyle(Theme.color(.failed)) }
            Button {
                guard let target = targetId else { return }
                working = true
                error = nil
                Task {
                    do {
                        let key = try await store.createTerminal(on: target, cwd: folder, title: title)
                        opened(key)
                    } catch {
                        self.error = (error as? LocalizedError)?.errorDescription ?? "The terminal was not started."
                    }
                    working = false
                }
            } label: {
                if working { ProgressView().tint(.black) } else { Label("Start terminal", systemImage: "apple.terminal") }
            }
            .buttonStyle(PrimaryButtonStyle())
            .disabled(working || targetId == nil)
            if online.isEmpty { Text("No Machine is online.").font(.footnote).foregroundStyle(Theme.text3) }
        }
        .padding(Theme.margin)
        .presentationBackground(Theme.ground)
    }
}

struct InboxView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let needs = store.overview.needs
        List {
            if needs.isEmpty {
                ContentUnavailableView("Nothing needs you", systemImage: "checkmark.circle")
                    .listRowSeparator(.hidden).listRowBackground(Theme.ground)
            } else {
                Section {
                    ForEach(needs) { row in
                        PlainSessionRow(row: row).ruled()
                            .swipeActions { Button("Hide", systemImage: "eye.slash") { store.hide(row.key) }.tint(.gray) }
                    }
                } header: {
                    SectionHead(title: "Needs you", value: "\(needs.count)").sectionHeadInsets()
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Inbox")
    }
}

struct SettingsView: View {
    @Environment(AppStore.self) private var store
    @Environment(PushNotifications.self) private var push
    @State private var confirmingSignOut = false
    @State private var leaving: DeviceSignIn?
    @AppStorage("settings.notifications") private var notifications = true
    @AppStorage("settings.liveActivities") private var liveActivities = true
    @AppStorage("settings.lockScreenAnswers") private var lockScreenAnswers = false

    var body: some View {
        List {
            Section {
                Toggle("Notifications", isOn: $notifications).ruled()
                    .onChange(of: notifications) { _, _ in push.sync() }
                if store.mode == .live && notifications {
                    LabeledContent("Status", value: pushStatus).ruled()
                }
                Toggle("Answer from the lock screen", isOn: $lockScreenAnswers).ruled()
                    .onChange(of: lockScreenAnswers) { _, _ in push.installCategories() }
                Toggle("Live Activities", isOn: $liveActivities).ruled()
            } header: {
                SectionHead(title: "This iPhone").sectionHeadInsets()
            } footer: {
                Text("Notifications come from your control through Apple. They name the Machine, the terminal and what happened, never its output. A lock-screen answer needs Face ID, answers only the question it was asked for, and goes in the audit log. Live Activities come with a later control update.")
                    .font(.footnote).foregroundStyle(Theme.text3).padding(.horizontal, Theme.margin).padding(.vertical, 8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Theme.ground)
                    .listRowInsets(EdgeInsets())
            }
            if store.mode == .live {
                Section {
                    ForEach(store.snapshot.machines) { machine in
                        LabeledContent(machine.displayName, value: coverage(machine)).ruled()
                    }
                } header: {
                    SectionHead(title: "Machines").sectionHeadInsets()
                } footer: {
                    Text("How each Machine's terminals reach this iPhone. \"Asked directly\" means its worker sends no summary to the control, so the app asks the Machine itself every 10 s.")
                        .font(.footnote).foregroundStyle(Theme.text3).padding(.horizontal, Theme.margin).padding(.vertical, 8)
                        .frame(maxWidth: .infinity, alignment: .leading).background(Theme.ground).listRowInsets(EdgeInsets())
                }
            }
            Section {
                if store.mode == .live, let credentials = store.credentials {
                    LabeledContent("Control", value: store.controlHost).ruled()
                    LabeledContent("Signed in until", value: Date(timeIntervalSince1970: TimeInterval(credentials.expiresAt) / 1000)
                        .formatted(date: .abbreviated, time: .shortened)).ruled()
                    Button("Sign out…", role: .destructive) { confirmingSignOut = true }.ruled()
                } else {
                    LabeledContent("Data", value: "Demo").ruled()
                    Button("Connect to your control") { store.leaveDemo() }.ruled()
                }
            } header: {
                SectionHead(title: "Account").sectionHeadInsets()
            }
            .confirmationDialog("Sign out of \(store.controlHost)?", isPresented: $confirmingSignOut, titleVisibility: .visible) {
                Button("Sign out", role: .destructive) { store.signOut() }
            } message: {
                Text("This iPhone will need the owner password again.")
            }
            if store.mode == .live, let devices = store.devices {
                Section {
                    ForEach(devices) { device in
                        HStack(alignment: .firstTextBaseline) {
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(spacing: 8) {
                                    Text(device.name)
                                    if device.id == store.credentials?.deviceId {
                                        Text("This iPhone").font(.caption.weight(.semibold)).foregroundStyle(Theme.accent)
                                    }
                                }
                                Text("Last used \(Self.day(device.lastActiveAt)) · until \(Self.day(device.expiresAt))")
                                    .font(.footnote).foregroundStyle(Theme.text3)
                            }
                            Spacer()
                            Button("Sign out", role: .destructive) { leaving = device }
                                .buttonStyle(.borderless).font(.subheadline)
                        }
                        .ruled()
                    }
                } header: {
                    SectionHead(title: "Signed-in apps", value: "\(devices.count)").sectionHeadInsets()
                } footer: {
                    Text("Apps signed in to this control. Each stays signed in 30 days from its last use. Browsers aren't listed here.")
                        .font(.footnote).foregroundStyle(Theme.text3).padding(.horizontal, Theme.margin).padding(.vertical, 8)
                        .frame(maxWidth: .infinity, alignment: .leading).background(Theme.ground).listRowInsets(EdgeInsets())
                }
                .confirmationDialog("Sign out \(leaving?.name ?? "")?", isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }),
                                    titleVisibility: .visible, presenting: leaving) { device in
                    Button("Sign out", role: .destructive) { Task { await store.signOutDevice(device) } }
                } message: { device in
                    Text(device.id == store.credentials?.deviceId
                         ? "This iPhone will need the owner password again."
                         : "That app will need the owner password again.")
                }
            }
            Section {
                LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "—").ruled()
            } header: {
                SectionHead(title: "About").sectionHeadInsets()
            }
        }
        .listStyle(.plain)
        .listSectionSpacing(32)
        .tint(Theme.accent)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Settings")
        .task { await store.loadDevices() }
        .refreshable { await store.loadDevices() }
    }
}

extension SettingsView {
    static func day(_ ms: Int64) -> String {
        Date(timeIntervalSince1970: TimeInterval(ms) / 1000).formatted(date: .abbreviated, time: .omitted)
    }

    var pushStatus: String {
        switch push.status {
        case .off: "Off"
        case .asking: "Connecting…"
        case .on: "On"
        case .denied: "Allow them in iOS Settings"
        case .notSetUp: "Your control has no Apple push key"
        case let .failed(reason): reason
        }
    }

    /// "3 terminals · live", "5 terminals · asked directly", "offline".
    func coverage(_ machine: ControlProjectedMachine) -> String {
        let count = machine.sessions.count
        let terminals = "\(count) terminal\(count == 1 ? "" : "s")"
        if machine.registryStatus != .online { return "\(terminals) · \(machine.registryStatus.wire.lowercased())" }
        if !machine.projectionAvailable { return "\(terminals) · asked directly" }
        if machine.omittedSessions > 0 { return "\(terminals) · \(machine.omittedSessions) more asked directly" }
        return "\(terminals) · \(machine.freshness.wire.lowercased())"
    }
}

/// History and search: every command Sentinal saw, on every Machine. Before anything is
/// typed it lists the newest commands; typing searches terminals, commands, events and the
/// saved output a terminal allows. All / Failed / Running is the one filter a phone needs.
struct SearchView: View {
    @Environment(AppStore.self) private var store
    @State private var query = ""
    @State private var filter: HistoryFilter = .all
    @State private var results: HistoryResults?
    /// What `results` answered, so the heading never names a search the list does not show yet.
    @State private var shownTerm = ""
    @State private var loading = false

    var body: some View {
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let items = results?.items ?? []
        List {
            Section {
                Picker("Show", selection: $filter) {
                    ForEach(HistoryFilter.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .listRowBackground(Theme.ground)
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 4, leading: Theme.margin, bottom: 8, trailing: Theme.margin))
            }
            Section {
                if results != nil && items.isEmpty && !loading {
                    Text(emptyText(shownTerm)).font(.subheadline).foregroundStyle(Theme.text3).ruled()
                }
                ForEach(items) { HistoryRow(item: $0).ruled() }
                if let unavailable = results?.unavailable, !unavailable.isEmpty {
                    Text("Not searched: \(unavailable.joined(separator: ", ")) (offline or not answering).")
                        .font(.footnote).foregroundStyle(Theme.text3)
                        .listRowBackground(Theme.ground).listRowSeparator(.hidden)
                }
            } header: {
                SectionHead(title: shownTerm.isEmpty ? "Recent commands" : "Results",
                            value: loading && results == nil ? "" : "\(items.count)").sectionHeadInsets()
            }
            Color.clear.frame(height: 40).listRowBackground(Theme.ground).listRowSeparator(.hidden)
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .overlay { if loading && results == nil { ProgressView() } }
        .navigationTitle("History")
        .searchable(text: $query, prompt: "Commands, terminals, output")
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
        .refreshable { await load(term, debounce: false) }
        .task(id: "\(term)\u{1f}\(filter.rawValue)\u{1f}\(store.credentials?.base.absoluteString ?? "")") {
            await load(term, debounce: !term.isEmpty)
        }
    }

    private func load(_ term: String, debounce: Bool) async {
        if debounce {
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
        }
        loading = true
        let found = await store.history(query: term, filter: filter)
        guard !Task.isCancelled else { return }
        results = found
        shownTerm = term
        loading = false
    }

    private func emptyText(_ term: String) -> String {
        switch (term.isEmpty, filter) {
        case (true, .all): "No commands yet. Commands appear here once a terminal runs them."
        case (true, .failed): "No failed commands lately."
        case (true, .running): "Nothing running right now."
        case (false, _): "Nothing matches “\(term)”."
        }
    }
}

/// One History line: how it ended, the command (or terminal, event, output line), and where and when.
struct HistoryRow: View {
    @Environment(AppStore.self) private var store
    let item: HistoryItem

    var body: some View {
        let row = store.row(item.key)
        Group {
            if let row {
                if row.capture == .full && (row.canSendInput || !TerminalsView.live(row.state)) {
                    NavigationLink(value: TerminalRoute(key: row.key)) { label(row) }
                } else {
                    NavigationLink(value: row.key) { label(row) }
                }
            } else {
                label(nil)
            }
        }
        .contextMenu {
            Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = item.title }
            if let row {
                NavigationLink(value: row.key) { Label("Details", systemImage: "info.circle") }
            }
        }
    }

    private func label(_ row: SessionRow?) -> some View {
        HStack(alignment: .top, spacing: 14) {
            glyph(row).frame(width: 20, height: 20).padding(.top, 1)
            VStack(alignment: .leading, spacing: 3) {
                Text(item.title)
                    .font(item.kind == .command || item.kind == .output ? Font.mono(15) : .body.weight(.medium))
                    .lineLimit(2)
                Text(meta(row)).font(.footnote).foregroundStyle(Theme.text3).lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .frame(minHeight: 52)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private func glyph(_ row: SessionRow?) -> some View {
        switch (item.kind, item.result) {
        case (.command, .ok): StateGlyph(state: .completed, size: 18)
        case (.command, .failed): StateGlyph(state: .failed, size: 18)
        case (.command, .running): StateGlyph(state: .running, size: 18)
        case (.terminal, _): StateGlyph(state: row?.state ?? .completed, size: 18)
        case (.event, _): Image(systemName: "bell").foregroundStyle(Theme.text2)
        case (.output, _): Image(systemName: "text.alignleft").foregroundStyle(Theme.text2)
        default: Image(systemName: "chevron.right.2").foregroundStyle(Theme.text3)
        }
    }

    private func meta(_ row: SessionRow?) -> String {
        var parts: [String] = []
        if case let .failed(code) = item.result { parts.append("exit \(code)") }
        if let at = item.at { parts.append(Self.ago(at)) }
        if let row { parts.append(item.kind == .terminal ? row.machineName : "\(row.name) · \(row.machineName)") }
        else if let machine = store.snapshot.machines.first(where: { $0.machineId == item.machineId }) { parts.append(machine.displayName) }
        let context = item.context
        if !context.isEmpty && item.kind != .terminal { parts.append(context) }
        return parts.joined(separator: " · ")
    }

    static func ago(_ ms: Timestamp) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(ms) / 1000)
        if Date().timeIntervalSince(date) < 60 { return "just now" }
        let f = RelativeDateTimeFormatter()
        f.unitsStyle = .abbreviated
        return f.localizedString(for: date, relativeTo: Date())
    }
}

/// The terminals list's way to the hidden ones.
struct HiddenRoute: Hashable {}

/// Terminals hidden on their Machines: still searchable in History; Restore shows one again.
/// Deleting them for good is left to the web app.
struct HiddenView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let rows = store.hiddenRows
        List {
            Section {
                if rows.isEmpty {
                    Text("Nothing hidden.").font(.subheadline).foregroundStyle(Theme.text3).ruled()
                }
                ForEach(rows) { row in
                    TerminalRow(row: row)
                        .ruled()
                        .swipeActions { Button("Restore", systemImage: "eye") { store.restore(row.key) }.tint(Theme.accent) }
                        .contextMenu { Button("Restore", systemImage: "eye") { store.restore(row.key) } }
                }
                Text("Hidden terminals stay on their Machines and in History. Swipe one to restore it.")
                    .font(.footnote).foregroundStyle(Theme.text3)
                    .listRowBackground(Theme.ground).listRowSeparator(.hidden)
            } header: {
                SectionHead(title: "On every Machine", value: "\(rows.count)").sectionHeadInsets()
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Hidden")
    }
}
