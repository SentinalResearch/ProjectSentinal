// Overview: one job, "what needs me and what is running", however many Machines.
// The thin count; Needs you (y / n in place, swipe to hide); Running as one flat
// list across Machines (the first few, then Show all); Machines as one line each.
// Every terminal lives in the Terminals tab; each Machine has its own page.

import SwiftUI
import SentinalKit

struct OverviewView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        let model = store.overview
        List {
            Hero(model: model)
                .listRowInsets(EdgeInsets(top: 8, leading: Theme.margin, bottom: 24, trailing: Theme.margin))
                .listRowSeparator(.hidden)
                .listRowBackground(Theme.ground)
            if !model.needs.isEmpty {
                Section {
                    ForEach(model.needs) { row in
                        NeedsRow(row: row)
                            .ruled()
                            .swipeActions(edge: .trailing) {
                                Button("Hide", systemImage: "eye.slash") { store.hide(row.key) }.tint(.gray)
                            }
                            .swipeActions(edge: .leading) {
                                if row.canAnswerYesNo {
                                    Button("y") { store.answer(row.key, with: "y") }.tint(Theme.accent)
                                }
                            }
                            .contextMenu { RowMenu(row: row) }
                    }
                } header: {
                    SectionHead(title: "Needs you", value: "\(model.needs.count)").sectionHeadInsets()
                }
            }

            let running = store.allRows.filter { $0.state == .running || $0.state == .created }
                .sorted { ($0.percent == nil ? 1 : 0, -$0.startedAt) < ($1.percent == nil ? 1 : 0, -$1.startedAt) }
            if !running.isEmpty {
                Section {
                    ForEach(running.prefix(Self.runningShown)) { row in
                        RunningRow(row: row).ruled().contextMenu { RowMenu(row: row) }
                    }
                    if running.count > Self.runningShown {
                        NavigationLink { TerminalsView() } label: {
                            Text("Show all \(running.count) running").font(.subheadline.weight(.medium)).foregroundStyle(Theme.accentText)
                        }
                        .ruled()
                    }
                } header: {
                    SectionHead(title: "Running", value: "\(running.count)").sectionHeadInsets()
                }
            }

            Section {
                ForEach(Self.ordered(store.snapshot.machines)) { machine in
                    MachineLine(machine: machine, online: Self.online(machine), load: store.load(of: machine.machineId),
                                running: store.allRows.filter { $0.key.machineId == machine.machineId && $0.state == .running }.count)
                        .ruled()
                }
            } header: {
                SectionHead(title: "Machines",
                            value: "\(store.snapshot.machines.filter(Self.online).count) of \(store.snapshot.machines.count) online")
                    .sectionHeadInsets()
            }
            Color.clear.frame(height: 40).listRowSeparator(.hidden).listRowBackground(Theme.ground)
        }
        .listStyle(.plain)
        .listSectionSpacing(32)
        .scrollContentBackground(.hidden)
        .background(Theme.ground)
        .navigationTitle("Overview")
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarLeading) { Mark(size: 20) }
            ToolbarItem(placement: .topBarTrailing) {
                Button("Inbox", systemImage: "bell") {}
                    .badge(model.needs.count)
            }
        }
        .animation(.default, value: model.needs.map(\.key))
    }

    /// Running terminals shown before "Show all".
    static let runningShown = 5

    static func online(_ machine: ControlProjectedMachine) -> Bool {
        machine.registryStatus == .online && machine.freshness != .offline
    }

    /// Online first, then by name.
    static func ordered(_ machines: [ControlProjectedMachine]) -> [ControlProjectedMachine] {
        machines.sorted { (online($0) ? 0 : 1, $0.displayName.lowercased()) < (online($1) ? 0 : 1, $1.displayName.lowercased()) }
    }
}

/// A running terminal anywhere: progress (or its state), name, and its Machine.
private struct RunningRow: View {
    let row: SessionRow

    var body: some View {
        // Watch-only Sessions have no terminal to type into: open their details.
        if row.capture == .full {
            NavigationLink(value: TerminalRoute(key: row.key)) { label }
        } else {
            NavigationLink(value: row.key) { label }
        }
    }

    private var label: some View {
        HStack(spacing: 14) {
            Group {
                if let percent = row.percent {
                    Text("\(Text("\(percent)").font(.thin(22)))\(Text(" %").font(.caption2))")
                } else {
                    StateGlyph(state: row.state, size: 18)
                }
            }
            .frame(width: 46, alignment: .leading)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.name).font(.body.weight(.medium)).lineLimit(1)
                Text(row.machineName).font(.footnote).foregroundStyle(Theme.text3).lineLimit(1)
                if let percent = row.percent { ProgressBar(value: Double(percent) / 100).padding(.top, 4) }
            }
        }
        .frame(minHeight: 58)
    }
}

/// A Machine in one line: status, name, load, and how many terminals run there.
struct MachineLine: View {
    let machine: ControlProjectedMachine
    let online: Bool
    let load: ProjectedMetrics?
    let running: Int

    var body: some View {
        NavigationLink(value: MachineRoute(id: machine.machineId)) {
            HStack(spacing: 12) {
                Circle().fill(online ? Theme.color(.running) : Color.clear)
                    .strokeBorder(online ? Color.clear : Theme.text3, lineWidth: 1.2).frame(width: 8, height: 8)
                VStack(alignment: .leading, spacing: 3) {
                    Text(machine.displayName).font(.body.weight(.medium)).lineLimit(1)
                    Text(detail).font(.footnote.monospacedDigit()).foregroundStyle(Theme.text3).lineLimit(1)
                }
                Spacer(minLength: 8)
                if online && running > 0 {
                    Text("\(running)").font(.thin(22)).monospacedDigit()
                        .accessibilityLabel("\(running) running")
                }
            }
            .frame(minHeight: 56)
            .opacity(online ? 1 : 0.55)
        }
    }

    private var detail: String {
        guard online else { return "offline" }
        guard let load else { return "online" }
        var parts = ["CPU \(Int(load.cpuPercent.rounded())) %"]
        if let gpu = load.gpuPercent { parts.append("GPU \(Int(gpu.rounded())) %") }
        if let used = load.ramUsedBytes { parts.append("RAM \(MetricsStrip.gigabytes(used)) GB") }
        return parts.joined(separator: " · ")
    }
}

/// A Machine's own page.
struct MachineRoute: Hashable { let id: String }


/// "5 need you." over the date and the summary.
private struct Hero: View {
    @Environment(AppStore.self) private var store
    let model: OverviewModel

    private var day: Date {
        store.mode == .demo || store.snapshot.generatedAt == 0
            ? (store.mode == .demo ? Date(timeIntervalSince1970: TimeInterval(Demo.now) / 1000) : .now)
            : Date(timeIntervalSince1970: TimeInterval(store.snapshot.generatedAt) / 1000)
    }

    /// "Fri 11 Dec", Swiss order whatever the region.
    static let day: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_GB")
        formatter.setLocalizedDateFormatFromTemplate("EEEdMMM")
        return formatter
    }()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("\(Self.day.string(from: day).uppercased()) · \(model.sessionCount) SESSIONS")
                .font(.overline).tracking(0.9).foregroundStyle(Theme.text3)
            HStack(alignment: .lastTextBaseline, spacing: 12) {
                if let count = model.headline.count {
                    Text("\(count)").font(.thin(120)).tracking(-6).monospacedDigit()
                    Text("\(model.headline.words.replacingOccurrences(of: "you.", with: ""))\(Text("you.").foregroundStyle(Theme.accentText))")
                        .font(.system(size: 24, weight: .light))
                } else {
                    Text(model.headline.words).font(.system(size: 40, weight: .light))
                }
            }
            .accessibilityElement(children: .combine)
            Text(model.summary).font(.subheadline).foregroundStyle(Theme.text3)
            LinkLine()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Where the data comes from, said plainly: demo, live, or reconnecting.
private struct LinkLine: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        HStack(spacing: 8) {
            switch (store.mode, store.link) {
            case (.demo, _):
                StateGlyph(state: .idle, size: 14)
                Text("Demo data").foregroundStyle(Theme.text3)
            case (_, .live):
                StateGlyph(state: .running, size: 14)
                Text("Live · \(store.controlHost)").foregroundStyle(Theme.text3)
            case (_, .connecting):
                ProgressView().controlSize(.mini)
                Text("Connecting to \(store.controlHost)…").foregroundStyle(Theme.text3)
            case let (_, .reconnecting(reason)):
                StateGlyph(state: .stalled, size: 14)
                Text("Reconnecting · \(reason)").foregroundStyle(Theme.text2).lineLimit(2)
            }
        }
        .font(.footnote)
        .accessibilityElement(children: .combine)
    }
}

private struct NeedsRow: View {
    @Environment(AppStore.self) private var store
    let row: SessionRow

    var body: some View {
        HStack(spacing: 16) {
            HStack(spacing: 16) {
                StateGlyph(state: row.state)
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.name).font(.body.weight(.medium)).foregroundStyle(Theme.text1)
                    subtitle
                }
                Spacer(minLength: 0)
            }
            .background { NavigationLink(value: row.key) { EmptyView() }.opacity(0) }
            if row.canAnswerYesNo {
                HStack(spacing: 8) {
                    Button("y") { store.answer(row.key, with: "y") }
                        .buttonStyle(KeyPill(filled: true))
                        .accessibilityLabel("Answer y to \(row.name)")
                    Button("n") { store.answer(row.key, with: "n") }
                        .buttonStyle(KeyPill(filled: false))
                        .accessibilityLabel("Answer n to \(row.name)")
                }
            } else {
                Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(Theme.text3)
            }
        }
        .frame(minHeight: 64)
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder private var subtitle: some View {
        if let prompt = row.prompt {
            Text(prompt).font(.mono(12)).foregroundStyle(Theme.text3).lineLimit(1)
        } else if row.state == .failed, let code = row.exitCode {
            Text("\(row.machineName) · exit \(code)").font(.footnote).foregroundStyle(Theme.text3)
        } else {
            Text("\(row.machineName) · \(Theme.word(row.state).lowercased())").font(.footnote).foregroundStyle(Theme.text3)
        }
    }
}

/// A 2 pt hairline track with a white fill.
struct ProgressBar: View {
    let value: Double

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Rectangle().fill(Theme.hairline)
                Rectangle().fill(Theme.text1).frame(width: geo.size.width * min(max(value, 0), 1))
            }
        }
        .frame(height: 2)
        .accessibilityElement()
        .accessibilityValue("\(Int(value * 100)) percent")
    }
}

/// Long-press actions for any Session row.
struct RowMenu: View {
    @Environment(AppStore.self) private var store
    let row: SessionRow

    var body: some View {
        if row.canAnswerYesNo {
            Button("Answer y", systemImage: "checkmark") { store.answer(row.key, with: "y") }
            Button("Answer n", systemImage: "xmark") { store.answer(row.key, with: "n") }
        }
        Button("Hide", systemImage: "eye.slash") { store.hide(row.key) }
    }
}

/// The small y / n capsules on a row.
struct KeyPill: ButtonStyle {
    let filled: Bool

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.mono(14, weight: filled ? .bold : .medium))
            .frame(width: 46, height: 38)
            .foregroundStyle(filled ? Color.black : Theme.text1)
            .background(filled ? Theme.text1 : Color.clear, in: Capsule())
            .overlay(Capsule().strokeBorder(filled ? Color.clear : Theme.outline, lineWidth: 1))
            .opacity(configuration.isPressed ? 0.7 : 1)
    }
}

extension View {
    /// A list row on the 24 pt margin with a hairline under it.
    func ruled() -> some View {
        listRowInsets(EdgeInsets(top: 0, leading: Theme.margin, bottom: 0, trailing: Theme.margin))
            .listRowSeparatorTint(Theme.hairline)
            .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
            .listRowBackground(Theme.ground)
    }

    func sectionHeadInsets() -> some View {
        listRowInsets(EdgeInsets(top: 0, leading: Theme.margin, bottom: 0, trailing: Theme.margin))
            .background(Theme.ground)
    }
}
