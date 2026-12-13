// One Machine: its live load as big thin numbers, a new terminal there, and its
// terminals (live first, finished folded away). Reached from the Overview's
// Machines list and the Terminals filter.

import SwiftUI
import SentinalKit

struct MachineView: View {
    @Environment(AppStore.self) private var store
    let id: String
    @State private var creating = false
    @State private var pendingTerminal: SessionKey?
    @State private var openTerminal: TerminalRoute?
    @State private var showFinished = false

    var body: some View {
        if let machine = store.snapshot.machines.first(where: { $0.machineId == id }) {
            let online = OverviewView.online(machine)
            let rows = store.allRows.filter { $0.key.machineId == id }
                .sorted { a, b in
                    let oa = TerminalsView.order(a.state), ob = TerminalsView.order(b.state)
                    return oa != ob ? oa < ob : a.startedAt > b.startedAt
                }
            let live = rows.filter { TerminalsView.live($0.state) }
            let finished = rows.filter { !TerminalsView.live($0.state) }
            List {
                VStack(alignment: .leading, spacing: 20) {
                    HStack(spacing: 8) {
                        Circle().fill(online ? Theme.color(.running) : Color.clear)
                            .strokeBorder(online ? Color.clear : Theme.text3, lineWidth: 1.2).frame(width: 8, height: 8)
                        Text(online ? "Online" : machine.registryStatus.wire.capitalized).font(.subheadline).foregroundStyle(Theme.text2)
                    }
                    if online, let load = store.load(of: id) {
                        MetricsStrip(sample: load)
                    }
                    if online {
                        Button { creating = true } label: { Label("New terminal here", systemImage: "plus") }
                            .buttonStyle(OutlineButtonStyle())
                    }
                }
                .listRowInsets(EdgeInsets(top: 8, leading: Theme.margin, bottom: 28, trailing: Theme.margin))
                .listRowBackground(Theme.ground).listRowSeparator(.hidden)

                Section {
                    if live.isEmpty {
                        Text(online ? "No terminals running." : "Offline. Its terminals show here when it is back.")
                            .font(.subheadline).foregroundStyle(Theme.text3).ruled()
                    }
                    ForEach(live) { row in TerminalRow(row: row, showMachine: false).ruled() }
                } header: {
                    SectionHead(title: "Terminals", value: "\(live.count)").sectionHeadInsets()
                }

                if !finished.isEmpty {
                    Section {
                        FinishedToggle(count: finished.count, open: $showFinished).ruled()
                        if showFinished {
                            ForEach(finished) { row in TerminalRow(row: row, showMachine: false).ruled() }
                        }
                    }
                }
            }
            .listStyle(.plain)
            .listSectionSpacing(24)
            .scrollContentBackground(.hidden)
            .background(Theme.ground)
            .navigationTitle(machine.displayName)
            .sheet(isPresented: $creating, onDismiss: {
                if let key = pendingTerminal {
                    pendingTerminal = nil
                    openTerminal = TerminalRoute(key: key)
                }
            }) {
                NewTerminalSheet(machineId: id) { key in
                    pendingTerminal = key
                    creating = false
                }
                .presentationDetents([.medium])
                .presentationDragIndicator(.visible)
            }
            .navigationDestination(item: $openTerminal) { route in TerminalDestination(key: route.key) }
        } else {
            ContentUnavailableView("Machine not found", systemImage: "desktopcomputer",
                                   description: Text("It may have been removed from this control."))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Theme.ground)
        }
    }
}

/// "Finished (12)": tap to show or hide terminals that have ended.
struct FinishedToggle: View {
    let count: Int
    @Binding var open: Bool

    var body: some View {
        Button {
            withAnimation(.snappy) { open.toggle() }
        } label: {
            HStack {
                Text("Finished").font(.subheadline.weight(.medium))
                Text("\(count)").font(.subheadline).foregroundStyle(Theme.text3)
                Spacer()
                Image(systemName: "chevron.down").font(.caption.weight(.semibold)).foregroundStyle(Theme.text3)
                    .rotationEffect(.degrees(open ? 180 : 0))
            }
            .frame(minHeight: 48)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(open ? "shown" : "hidden")
    }
}
