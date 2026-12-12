// Terminals, Inbox, Settings and Search for this slice: plain ruled lists on the
// same rows. Search is where the prompt grammar (go, run, find, y / n) will live.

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

/// Every terminal on every Machine, grouped by Machine with its live load.
/// Tap opens the terminal itself; swipe for details or End terminal….
struct TerminalsView: View {
    @Environment(AppStore.self) private var store
    @State private var creating = false
    @State private var creatingOn: String?
    @State private var openTerminal: TerminalRoute?
    @State private var ending: SessionRow?

    var body: some View {
        let machines = store.snapshot.machines.sorted { (online($0) ? 0 : 1, $0.displayName.lowercased()) < (online($1) ? 0 : 1, $1.displayName.lowercased()) }
        List {
            ForEach(machines) { machine in
                let rows = store.allRows.filter { $0.key.machineId == machine.machineId }
                    .sorted { (Self.order($0.state), -$0.startedAt) < (Self.order($1.state), -$1.startedAt) }
                Section {
                    if online(machine), let load = store.load(of: machine.machineId) {
                        MetricsStrip(sample: load).listRowInsets(EdgeInsets(top: 4, leading: Theme.margin, bottom: 12, trailing: Theme.margin))
                            .listRowBackground(Theme.ground).listRowSeparator(.hidden)
                    }
                    if rows.isEmpty {
                        Text(online(machine) ? "No terminals. Tap + to start one." : "Offline. Its terminals show here when it is back.")
                            .font(.subheadline).foregroundStyle(Theme.text3).ruled()
                    }
                    ForEach(rows) { row in
                        TerminalRow(row: row)
                            .ruled()
                            .swipeActions(edge: .trailing) {
                                if row.canSendInput && Self.live(row.state) {
                                    Button("End…", systemImage: "xmark.circle", role: .destructive) { ending = row }
                                        .tint(Theme.destructive)
                                }
                            }
                            .swipeActions(edge: .leading) {
                                NavigationLink(value: row.key) { Label("Details", systemImage: "info.circle") }.tint(.gray)
                            }
                            .contextMenu {
                                NavigationLink(value: row.key) { Label("Details", systemImage: "info.circle") }
                                if row.canSendInput && Self.live(row.state) {
                                    Button("End terminal…", systemImage: "xmark.circle", role: .destructive) { ending = row }
                                }
                            }
                    }
                } header: {
                    MachineHead(machine: machine, online: online(machine)) { creatingOn = machine.machineId; creating = true }
                        .sectionHeadInsets()
                }
            }
            Color.clear.frame(height: 40).listRowBackground(Theme.ground).listRowSeparator(.hidden)
        }
        .listStyle(.plain)
        .listSectionSpacing(28)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Terminals")
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button { creatingOn = nil; creating = true } label: { Image(systemName: "plus") }
                    .accessibilityLabel("New terminal")
            }
        }
        .sheet(isPresented: $creating) {
            NewTerminalSheet(machineId: creatingOn) { key in
                creating = false
                Task { try? await Task.sleep(for: .milliseconds(350)); openTerminal = TerminalRoute(key: key) }
            }
            .presentationDetents([.medium])
            .presentationDragIndicator(.visible)
        }
        .navigationDestination(item: $openTerminal) { route in TerminalDestination(key: route.key) }
        .confirmationDialog("End \(ending?.name ?? "this terminal")?", isPresented: Binding(get: { ending != nil }, set: { if !$0 { ending = nil } }),
                            titleVisibility: .visible) {
            Button("End terminal", role: .destructive) { if let ending { store.endTerminal(ending.key) } }
        } message: {
            Text("Ends the shell and everything running in it on \(ending?.machineName ?? "its Machine"). This cannot be undone.")
        }
    }

    private func online(_ machine: ControlProjectedMachine) -> Bool {
        machine.registryStatus == .online && machine.freshness != .offline
    }

    /// Live terminals first (what needs you, then running, then idle), finished ones last.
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

/// Builds the terminal screen with its session, made before the push.
struct TerminalDestination: View {
    @Environment(AppStore.self) private var store
    let key: SessionKey

    var body: some View { TerminalScreen(key: key, session: store.terminalSession(for: key)) }
}

/// A Machine's section head: name, online dot, and a + for a new terminal there.
private struct MachineHead: View {
    let machine: ControlProjectedMachine
    let online: Bool
    let add: () -> Void

    var body: some View {
        VStack(spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Circle().fill(online ? Theme.color(.running) : Color.clear)
                    .strokeBorder(online ? Color.clear : Theme.text3, lineWidth: 1.2).frame(width: 7, height: 7)
                Text(machine.displayName.uppercased()).font(.overline).tracking(0.9).foregroundStyle(Theme.text1)
                Spacer()
                if online {
                    Button(action: add) { Image(systemName: "plus").font(.footnote.weight(.semibold)) }
                        .buttonStyle(.plain).foregroundStyle(Theme.text2)
                        .accessibilityLabel("New terminal on \(machine.displayName)")
                } else {
                    Text("offline").font(.footnote).foregroundStyle(Theme.text3)
                }
            }
            Rectangle().fill(Theme.text1).frame(height: 1.5)
        }
        .opacity(online ? 1 : 0.6)
        .accessibilityElement(children: .contain)
    }
}

/// CPU, memory, GPU and video memory as thin numbers, live from the Machine.
struct MetricsStrip: View {
    let sample: ProjectedMetrics

    var body: some View {
        let cells: [(String, String, String)] = [
            ("CPU", "\(Int(sample.cpuPercent.rounded()))", "%"),
            ("RAM", Self.gigabytes(sample.ramUsedBytes), sample.ramTotalBytes.map { "/ \(Self.gigabytes($0)) GB" } ?? "GB"),
        ] + (sample.gpuPercent.map { [("GPU", "\(Int($0.rounded()))", "%")] } ?? [])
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

/// One terminal: state, name, where it runs; tap opens it.
private struct TerminalRow: View {
    let row: SessionRow

    var body: some View {
        let opens = row.capture == .full && TerminalsView.live(row.state)
        NavigationLink(value: TerminalRoute(key: row.key)) {
            HStack(spacing: 14) {
                StateGlyph(state: row.state, size: 20)
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.name).font(.body.weight(.medium)).lineLimit(1)
                    Text(meta).font(.footnote).foregroundStyle(Theme.text3).lineLimit(1)
                }
                Spacer(minLength: 0)
                if opens {
                    Image(systemName: "apple.terminal").font(.footnote).foregroundStyle(Theme.text3)
                }
            }
            .frame(minHeight: 60)
            .opacity(TerminalsView.live(row.state) ? 1 : 0.55)
        }
        .disabled(!opens)
        .overlay {
            // Finished or watch-only Sessions have no live terminal: open their details instead.
            if !opens { NavigationLink(value: row.key) { Color.clear }.opacity(0.02) }
        }
    }

    private var meta: String {
        var parts = [Theme.word(row.state)]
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
        VStack(alignment: .leading, spacing: 20) {
            Text("New terminal").font(.heading(28)).tracking(-0.8)
            VStack(alignment: .leading, spacing: 0) {
                SectionHead(title: "Machine")
                ScrollView(.horizontal) {
                    HStack(spacing: 8) {
                        ForEach(online) { machine in
                            let selected = (machineId ?? online.first?.machineId) == machine.machineId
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
                guard let target = machineId ?? online.first?.machineId else { return }
                working = true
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
            .disabled(working || online.isEmpty)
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
    @State private var confirmingSignOut = false
    @State private var notifications = true
    @State private var liveActivities = true
    @State private var lockScreenAnswers = false

    var body: some View {
        List {
            Section {
                Toggle("Notifications", isOn: $notifications).ruled()
                Toggle("Live Activities", isOn: $liveActivities).ruled()
                Toggle("Answer from the lock screen", isOn: $lockScreenAnswers).ruled()
            } header: {
                SectionHead(title: "This iPhone").sectionHeadInsets()
            } footer: {
                Text("Lock-screen answers need Face ID and go in the audit log. Push arrives with the APNs step of milestone 4.N.")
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
    }
}

extension SettingsView {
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

struct SearchView: View {
    @Environment(AppStore.self) private var store
    @State private var query = ""

    var body: some View {
        let term = query.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: #"^go\s+"#, with: "", options: .regularExpression)
        let rows = store.allRows.filter { term.isEmpty || $0.name.localizedCaseInsensitiveContains(term) || $0.machineName.localizedCaseInsensitiveContains(term) }
        List {
            Section {
                ForEach(rows) { PlainSessionRow(row: $0).ruled() }
            } header: {
                SectionHead(title: term.isEmpty ? "Go to" : "Matches", value: "\(rows.count)").sectionHeadInsets()
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Search")
        .searchable(text: $query, prompt: "go, run, find, y / n")
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
    }
}
