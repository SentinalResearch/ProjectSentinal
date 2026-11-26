import SentinalKit
import SentinalUI
import SwiftUI

/// What the sidebar can show in the detail pane.
enum MacSelection: Hashable {
    case overview
    case session(SessionID)
}

/// The main window: sign in, or a sidebar of runs and Sessions beside the
/// overview or one Session.
struct MacMainView: View {
    @Bindable var model: AppModel
    @State private var selection: MacSelection?

    init(model: AppModel, selection: MacSelection = .overview) {
        self.model = model
        _selection = State(initialValue: selection)
    }

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            NavigationSplitView {
                sidebar
            } detail: {
                detail
            }
            .toolbar {
                ToolbarItem(placement: .status) {
                    Text(model.sourceText).font(.callout).foregroundStyle(.secondary)
                }
                ToolbarItem {
                    Button("Sign out", systemImage: "rectangle.portrait.and.arrow.right") {
                        selection = .overview
                        model.signOut()
                    }
                    .help(model.mode == .mock ? "Leave sample data" : "Sign out and forget this daemon's token")
                }
            }
        }
    }

    private var sidebar: some View {
        List(selection: $selection) {
            Label("Overview", systemImage: "square.grid.2x2").tag(MacSelection.overview)
            ForEach(model.store.runs) { run in
                Section(run.name) {
                    ForEach(members(of: run)) { member in
                        SidebarRow(live: member.live, label: member.id == run.lead?.id ? "Lead" : member.label)
                            .tag(MacSelection.session(member.id))
                    }
                }
            }
            let ungrouped = model.store.ungrouped
            if !ungrouped.isEmpty {
                Section("Sessions") {
                    ForEach(ungrouped) { live in
                        SidebarRow(live: live, label: live.name).tag(MacSelection.session(live.id))
                    }
                }
            }
        }
        .navigationSplitViewColumnWidth(min: 220, ideal: 260)
    }

    /// The lead first, then live parts, then finished ones.
    private func members(of run: RunGroup) -> [RunMember] {
        var members: [RunMember] = []
        if let lead = run.lead { members.append(lead) }
        members += run.live
        members += run.finished.filter { $0.id != run.lead?.id }
        return members
    }

    @ViewBuilder private var detail: some View {
        switch selection {
        case .session(let id):
            if let live = model.store.sessions[id] {
                SessionDetailView(live: live, machineName: model.store.machine?.name)
            } else {
                ContentUnavailableView("This Session is gone", systemImage: "terminal")
            }
        default:
            OverviewView(store: model.store) { selection = .session($0) }
                .navigationTitle("Overview")
        }
    }
}

private struct SidebarRow: View {
    let live: LiveSession
    let label: String

    var body: some View {
        HStack(spacing: 8) {
            Circle().fill(Theme.color(live.state)).frame(width: 7, height: 7)
            Text(label).lineLimit(1)
            Spacer()
            if let percent = live.percent {
                Text("\(percent)%").font(.caption).monospacedDigit().foregroundStyle(.secondary)
            }
        }
    }
}
