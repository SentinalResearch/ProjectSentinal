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
    @State private var selection: MacSelection
    @AppStorage(AppearanceChoice.storageKey) private var appearance = AppearanceChoice.dark.rawValue

    init(model: AppModel, selection: MacSelection = .overview) {
        self.model = model
        _selection = State(initialValue: selection)
    }

    var body: some View {
        if model.mode == .signedOut {
            SignInView(model: model)
        } else {
            NavigationSplitView {
                MacSidebar(model: model, selection: $selection)
                    .navigationSplitViewColumnWidth(min: 230, ideal: 260)
            } detail: {
                detail
            }
            .toolbar {
                ToolbarItem(placement: .status) {
                    Text(model.sourceText.uppercased()).font(Theme.mono(11)).foregroundStyle(Theme.text3)
                }
                ToolbarItem {
                    Picker("Appearance", selection: $appearance) {
                        ForEach(AppearanceChoice.allCases) { Text($0.title).tag($0.rawValue) }
                    }
                    .help("Dark is Sentinal's default")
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

    @ViewBuilder private var detail: some View {
        switch selection {
        case .session(let id):
            if let live = model.store.sessions[id] {
                SessionDetailView(live: live, machineName: model.store.machine?.name)
            } else {
                Text("This Session is gone.").font(Theme.ui(15)).foregroundStyle(Theme.text2)
                    .frame(maxWidth: .infinity, maxHeight: .infinity).sentinalGround()
            }
        case .overview:
            OverviewView(store: model.store) { selection = .session($0) }
                .navigationTitle("Overview")
        }
    }
}

/// The sidebar: the lockup, Overview, each run's parts, other Sessions.
/// Drawn on the brand's surface colour rather than the system material.
private struct MacSidebar: View {
    let model: AppModel
    @Binding var selection: MacSelection

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                SentinalLockup(size: 17).padding(.horizontal, 14).padding(.top, 6).padding(.bottom, 18)
                item(.overview) { Text("Overview").font(Theme.ui(14, .bold)) }
                ForEach(model.store.runs) { run in
                    group(run.name)
                    ForEach(members(of: run)) { member in
                        item(.session(member.id)) {
                            row(member.live, label: member.id == run.lead?.id ? "lead" : member.label)
                        }
                    }
                }
                let ungrouped = model.store.ungrouped
                if !ungrouped.isEmpty {
                    group("Sessions")
                    ForEach(ungrouped) { live in
                        item(.session(live.id)) { row(live, label: live.name) }
                    }
                }
            }
            .padding(.vertical, 10)
            .padding(.horizontal, 8)
        }
        .sentinalGround(Theme.bg1)
    }

    private func group(_ title: String) -> some View {
        Text(title.uppercased())
            .font(Theme.mono(10.5))
            .tracking(0.6)
            .foregroundStyle(Theme.text3)
            .padding(.horizontal, 14)
            .padding(.top, 18)
            .padding(.bottom, 6)
    }

    private func row(_ live: LiveSession, label: String) -> some View {
        HStack(spacing: 8) {
            Rectangle().fill(Theme.color(live.state)).frame(width: 6, height: 6)
            Text(label).font(Theme.ui(13)).lineLimit(1)
            Spacer()
            if let percent = live.percent {
                Text("\(percent)").font(Theme.mono(11)).foregroundStyle(Theme.text3)
            }
        }
    }

    private func item<Label: View>(_ target: MacSelection, @ViewBuilder label: () -> Label) -> some View {
        let selected = selection == target
        return Button { selection = target } label: {
            label()
                .foregroundStyle(Theme.text1)
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(selected ? Theme.bg2 : Color.clear)
                .overlay(alignment: .leading) {
                    if selected { Rectangle().fill(Theme.accent).frame(width: 2) }
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    /// The lead first, then live parts, then finished ones.
    private func members(of run: RunGroup) -> [RunMember] {
        var members: [RunMember] = []
        if let lead = run.lead { members.append(lead) }
        members += run.live
        members += run.finished.filter { $0.id != run.lead?.id }
        return members
    }
}
