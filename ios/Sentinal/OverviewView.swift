// Overview: one job, "what needs me and what is running", however many Machines.
// The thin count; All / Machine chips (the pill slides, the count rolls, the
// chosen Machine's live card slides in); Needs you (y / n in place, swipe to
// hide); Running (the first few, then Show all); Machines as one line each.
// Every terminal lives in the Terminals tab; each Machine has its own page.

import SwiftUI
import SentinalKit

struct OverviewView: View {
    @Environment(AppStore.self) private var store
    var openInbox: () -> Void = {}
    /// nil is All; otherwise one Machine's id. Everything below follows it.
    @State private var selection: String?
    /// Three taps on the `/.` open the About screen; one does nothing.
    @State private var showingAbout = false

    /// The About screen opens and closes without the sheet's slide: it starts on black.
    private static var instant: Transaction {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        return transaction
    }

    private func openAbout() { withTransaction(Self.instant) { showingAbout = true } }

    var body: some View {
        let allModel = store.overview
        let model = selection == nil ? allModel : OverviewModel(snapshot: store.snapshot, prompts: store.prompts, hidden: store.hidden, machineFilter: selection)
        let machines = Self.ordered(store.snapshot.machines)
        let selected = machines.first { $0.machineId == selection }
        let allRows = store.allRows
        let running = allRows
            .filter { ($0.state == .running || $0.state == .created) && (selection == nil || $0.key.machineId == selection) }
            .sorted { a, b in
                let pa = a.percent == nil ? 1 : 0
                let pb = b.percent == nil ? 1 : 0
                return pa != pb ? pa < pb : a.startedAt > b.startedAt
            }
        List {
            Hero(model: model)
                .listRowInsets(EdgeInsets(top: 8, leading: Theme.margin, bottom: 20, trailing: Theme.margin))
                .listRowSeparator(.hidden)
                .listRowBackground(Theme.ground)
            if machines.count > 1 {
                MachineSelector(selection: $selection, machines: machines,
                                needs: Dictionary(grouping: allModel.needs, by: \.key.machineId).mapValues(\.count))
                    .listRowInsets(EdgeInsets(top: 0, leading: 0, bottom: selected == nil ? 28 : 16, trailing: 0))
                    .listRowSeparator(.hidden)
                    .listRowBackground(Theme.ground)
            }
            if let selected {
                MachineCard(machine: selected, online: Self.online(selected), load: store.load(of: selected.machineId))
                    .id(selected.machineId)
                    .transition(.asymmetric(insertion: .move(edge: .top).combined(with: .opacity), removal: .opacity))
                    .listRowInsets(EdgeInsets(top: 0, leading: Theme.margin, bottom: 12, trailing: Theme.margin))
                    .listRowSeparator(.hidden)
                    .listRowBackground(Theme.ground)
            }

            if !model.needs.isEmpty {
                Section {
                    ForEach(model.needs) { row in
                        NeedsRow(row: row)
                            .ruled()
                            .transition(.move(edge: .leading).combined(with: .opacity))
                            .swipeActions(edge: .trailing) {
                                Button("Hide", systemImage: "eye.slash") { store.hide(row.key) }.tint(.gray)
                            }
                            .swipeActions(edge: .leading, allowsFullSwipe: false) {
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

            if !running.isEmpty {
                Section {
                    ForEach(running.prefix(Self.runningShown)) { row in
                        RunningRow(row: row, showMachine: selection == nil)
                            .ruled()
                            .transition(.move(edge: .leading).combined(with: .opacity))
                            .contextMenu { RowMenu(row: row) }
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
            } else if let selected, model.needs.isEmpty {
                Text(Self.online(selected) ? "Nothing running on \(selected.displayName)." : "\(selected.displayName) is offline.")
                    .font(.subheadline).foregroundStyle(Theme.text3)
                    .ruled()
                    .transition(.opacity)
            }

            if selection == nil {
                Section {
                    ForEach(machines) { machine in
                        MachineLine(machine: machine, online: Self.online(machine), load: store.load(of: machine.machineId),
                                    running: allRows.filter { $0.key.machineId == machine.machineId && $0.state == .running }.count)
                            .ruled()
                    }
                } header: {
                    SectionHead(title: "Machines",
                                value: "\(store.snapshot.machines.filter(Self.online).count) of \(store.snapshot.machines.count) online")
                        .sectionHeadInsets()
                }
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
            ToolbarItem(placement: .topBarLeading) {
                Mark(size: 20)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
                    .onTapGesture(count: 3) { openAbout() }
                    .accessibilityAction(named: "About Sentinal") { openAbout() }
            }
            .sharedBackgroundVisibility(.hidden)
            ToolbarItem(placement: .topBarTrailing) {
                Button("Inbox", systemImage: "bell", action: openInbox)
                    .badge(allModel.needs.count)
            }
        }
        .fullScreenCover(isPresented: $showingAbout) {
            AboutSplash(lines: AboutSplash.lines(control: store.mode == .live ? store.controlHost : nil)) {
                withTransaction(Self.instant) { showingAbout = false }
            }
        }
        .animation(.snappy(duration: 0.35), value: selection)
        .animation(.default, value: model.needs.map(\.key))
        .sensoryFeedback(.selection, trigger: selection)
        .onChange(of: store.snapshot.machines.map(\.machineId)) { _, ids in
            if let selection, !ids.contains(selection) { self.selection = nil }
        }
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
    var showMachine = true

    var body: some View {
        // Watch-only or read-only Sessions have no terminal to type into: open their details.
        if row.capture == .full && row.canSendInput {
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
                        .contentTransition(.numericText(value: Double(percent)))
                        .animation(.smooth, value: percent)
                } else {
                    StateGlyph(state: row.state, size: 18)
                }
            }
            .frame(width: 46, alignment: .leading)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.name).font(.body.weight(.medium)).lineLimit(1)
                Text(showMachine ? row.machineName : Theme.word(row.state).lowercased())
                    .font(.footnote).foregroundStyle(Theme.text3).lineLimit(1)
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
                        .contentTransition(.numericText())
                        .animation(.smooth, value: detail)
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
        var parts: [String] = []
        if let cpu = OverviewModel.clampedPercent(load.cpuPercent) { parts.append("CPU \(cpu) %") }
        if let gpu = load.gpuPercent.flatMap(OverviewModel.clampedPercent) { parts.append("GPU \(gpu) %") }
        if let used = load.ramUsedBytes { parts.append("RAM \(MetricsStrip.gigabytes(used)) GB") }
        return parts.isEmpty ? "online" : parts.joined(separator: " · ")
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
            Text(Self.day.string(from: day).uppercased())
                .font(.overline).tracking(0.9).foregroundStyle(Theme.text3)
            HStack(alignment: .lastTextBaseline, spacing: 12) {
                if let count = model.headline.count {
                    Text("\(count)").font(.thin(120)).tracking(-6).monospacedDigit()
                        .contentTransition(.numericText(value: Double(count)))
                    Text("\(model.headline.words.replacingOccurrences(of: "you.", with: ""))\(Text("you.").foregroundStyle(Theme.accentText))")
                        .font(.system(size: 24, weight: .light))
                } else {
                    Text(model.headline.words).font(.system(size: 40, weight: .light))
                }
            }
            .animation(.snappy, value: model.headline.count)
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
                PulseDot()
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
        .animation(.smooth(duration: 0.6), value: value)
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
            .foregroundStyle(filled ? Theme.inverse : Theme.text1)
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

/// All, then every Machine as a chip in one sideways row. The white pill slides
/// to the chosen chip; a blue number, like the \"you.\", says how many need you there.
private struct MachineSelector: View {
    @Binding var selection: String?
    let machines: [ControlProjectedMachine]
    let needs: [String: Int]
    @Namespace private var pill

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    chip(id: nil, name: "All", online: true, count: needs.values.reduce(0, +))
                    ForEach(machines) { machine in
                        chip(id: machine.machineId, name: machine.displayName,
                             online: OverviewView.online(machine), count: needs[machine.machineId] ?? 0)
                    }
                }
                .padding(.horizontal, Theme.margin)
                .padding(.vertical, 2)
            }
            .scrollIndicators(.hidden)
            .onChange(of: selection) { _, id in
                withAnimation(.snappy) { proxy.scrollTo(id ?? "all", anchor: .center) }
            }
        }
    }

    private func chip(id: String?, name: String, online: Bool, count: Int) -> some View {
        let chosen = selection == id
        return Button {
            selection = id
        } label: {
            HStack(spacing: 7) {
                if id != nil {
                    Circle().fill(online ? Theme.color(.running) : Color.clear)
                        .strokeBorder(online ? Color.clear : (chosen ? Theme.inverse.opacity(0.5) : Theme.text3), lineWidth: 1.2)
                        .frame(width: 7, height: 7)
                }
                Text(name).font(.subheadline.weight(.medium)).lineLimit(1)
                if count > 0 {
                    Text("\(count)")
                        .font(.subheadline.weight(.semibold).monospacedDigit())
                        .contentTransition(.numericText(value: Double(count)))
                        .foregroundStyle(chosen ? Theme.accent : Theme.accentText)
                }
            }
            .foregroundStyle(chosen ? Theme.inverse : (online ? Theme.text1 : Theme.text3))
            .padding(.horizontal, 14)
            .frame(height: 38)
            .background {
                if chosen {
                    Capsule().fill(Theme.text1).matchedGeometryEffect(id: "pill", in: pill)
                } else {
                    Capsule().strokeBorder(Theme.outline, lineWidth: 1)
                }
            }
            .contentShape(Capsule())
        }
        .buttonStyle(ChipPress())
        .id(id ?? "all")
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .accessibilityLabel(count > 0 ? "\(name), \(count) need you" : name)
    }
}

/// Chips give a little on press.
private struct ChipPress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.94 : 1)
            .animation(.snappy(duration: 0.2), value: configuration.isPressed)
    }
}

/// The chosen Machine's live load as big thin numbers with hairline bars that
/// glide as new samples arrive, and a way into its page.
private struct MachineCard: View {
    let machine: ControlProjectedMachine
    let online: Bool
    let load: ProjectedMetrics?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if online, let load {
                HStack(alignment: .top, spacing: 0) {
                    if let cpu = OverviewModel.clampedPercent(load.cpuPercent) {
                        gauge("CPU", value: load.cpuPercent, text: "\(cpu)", unit: "%")
                    }
                    if let gpu = load.gpuPercent, let rounded = OverviewModel.clampedPercent(gpu) {
                        gauge("GPU", value: gpu, text: "\(rounded)", unit: "%")
                    }
                    if let used = load.ramUsedBytes {
                        gauge("RAM", value: load.ramTotalBytes.map { Double(used) / Double(max($0, 1)) * 100 },
                              text: MetricsStrip.gigabytes(used), unit: load.ramTotalBytes.map { "/ \(MetricsStrip.gigabytes($0)) GB" } ?? "GB")
                    }
                }
            } else {
                Text(online ? "Waiting for the first sample…" : "Offline").font(.subheadline).foregroundStyle(Theme.text3)
            }
            NavigationLink(value: MachineRoute(id: machine.machineId)) {
                Text("Open \(machine.displayName)").font(.subheadline.weight(.medium))
                    .foregroundStyle(Theme.accentText)
            }
        }
        .padding(18)
        .background(RoundedRectangle(cornerRadius: 22, style: .continuous).fill(Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(Theme.hairline, lineWidth: 1))
    }

    private func gauge(_ label: String, value: Double?, text: String, unit: String) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(label).font(.overline).tracking(0.9).foregroundStyle(Theme.text3)
            HStack(alignment: .lastTextBaseline, spacing: 3) {
                Text(text).font(.thin(40)).monospacedDigit()
                    .contentTransition(.numericText(value: value ?? 0))
                Text(unit).font(.caption2).foregroundStyle(Theme.text3).lineLimit(1)
            }
            .animation(.smooth, value: text)
            if let value { ProgressBar(value: value / 100).padding(.trailing, 14) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

/// The live dot, breathing slowly so "live" reads as live.
private struct PulseDot: View {
    @State private var on = false

    var body: some View {
        ZStack {
            Circle().stroke(Theme.color(.running), lineWidth: 1.2)
                .frame(width: 14, height: 14)
                .scaleEffect(on ? 1.9 : 1).opacity(on ? 0 : 0.8)
            Circle().fill(Theme.color(.running)).frame(width: 7, height: 7)
        }
        .frame(width: 14, height: 14)
        .onAppear {
            withAnimation(.easeOut(duration: 1.8).repeatForever(autoreverses: false)) { on = true }
        }
        .accessibilityHidden(true)
    }
}
