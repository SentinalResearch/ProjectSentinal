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

struct TerminalsView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let rows = store.allRows.filter(\.canSendInput)
        List {
            Section {
                ForEach(rows) { PlainSessionRow(row: $0).ruled() }
            } header: {
                SectionHead(title: "Terminals you can type into", value: "\(rows.count)").sectionHeadInsets()
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Terminals")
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
