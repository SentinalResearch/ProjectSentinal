// Overview: the big thin count, the Machines filter, then ruled lists:
// Needs you (y / n in place, swipe to hide) and one section per Machine.

import SwiftUI
import SentinalKit

struct OverviewView: View {
    @Environment(AppStore.self) private var store

    var body: some View {
        @Bindable var store = store
        let model = store.overview
        List {
            Hero(model: model)
                .listRowInsets(EdgeInsets(top: 8, leading: Theme.margin, bottom: 24, trailing: Theme.margin))
                .listRowSeparator(.hidden)
                .listRowBackground(Theme.ground)
            MachinePicker(selection: $store.machineFilter, machines: model.machines,
                          needs: Dictionary(grouping: store.allRows.filter { [.failed, .waiting, .stalled].contains($0.state) && !store.hidden.contains($0.key) },
                                            by: \.key.machineId).mapValues(\.count))
                .listRowInsets(EdgeInsets(top: 0, leading: 0, bottom: 32, trailing: 0))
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

            ForEach(model.lanes) { lane in
                Section {
                    if lane.rows.isEmpty {
                        Text(lane.online ? "Nothing running." : "Offline. Last-known Sessions show here when it returns.")
                            .font(.subheadline).foregroundStyle(Theme.text3)
                            .ruled()
                    }
                    ForEach(lane.rows) { row in
                        LaneRow(row: row).ruled().contextMenu { RowMenu(row: row) }
                    }
                } header: {
                    SectionHead(title: lane.name, value: lane.load).sectionHeadInsets()
                        .opacity(lane.online ? 1 : 0.5)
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
            ToolbarItem(placement: .topBarLeading) { Mark(size: 20) }
            ToolbarItem(placement: .topBarTrailing) {
                Button("Inbox", systemImage: "bell") {}
                    .badge(model.needs.count)
            }
        }
        .animation(.default, value: model.needs.map(\.key))
    }
}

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

/// All, then every Machine as a chip in one sideways-scrolling row, so any
/// number of Machines fits. Online first; a dot says online, a number says
/// how many need you there.
private struct MachinePicker: View {
    @Binding var selection: String?
    let machines: [(id: String, name: String, online: Bool)]
    let needs: [String: Int]

    var body: some View {
        let ordered = machines.sorted { ($0.online ? 0 : 1, $0.name.lowercased()) < ($1.online ? 0 : 1, $1.name.lowercased()) }
        ScrollViewReader { proxy in
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    chip(id: nil, name: "All", online: nil, count: needs.values.reduce(0, +))
                    ForEach(ordered, id: \.id) { machine in
                        chip(id: machine.id, name: machine.name, online: machine.online, count: needs[machine.id] ?? 0)
                    }
                }
                .padding(.horizontal, Theme.margin)
            }
            .scrollIndicators(.hidden)
            .onChange(of: selection) { _, id in withAnimation { proxy.scrollTo(id ?? "all", anchor: .center) } }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Machines")
    }

    private func chip(id: String?, name: String, online: Bool?, count: Int) -> some View {
        let selected = selection == id
        return Button {
            selection = id
        } label: {
            HStack(spacing: 7) {
                if let online {
                    Circle()
                        .fill(online ? Theme.color(.running) : Color.clear)
                        .strokeBorder(online ? Color.clear : Theme.text3, lineWidth: 1.2)
                        .frame(width: 7, height: 7)
                }
                Text(name).lineLimit(1)
                if count > 0 {
                    Text("\(count)").font(.caption.weight(.bold)).monospacedDigit()
                        .foregroundStyle(selected ? Color.black.opacity(0.6) : Theme.text3)
                }
            }
            .font(.subheadline.weight(selected ? .semibold : .regular))
            .padding(.horizontal, 14)
            .frame(height: 36)
            .foregroundStyle(selected ? Color.black : (online == false ? Theme.text3 : Theme.text1))
            .background(selected ? Theme.text1 : Color.clear, in: Capsule())
            .overlay(Capsule().strokeBorder(selected ? Color.clear : Theme.outline, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .id(id ?? "all")
        .accessibilityLabel("\(name)\(online == false ? ", offline" : "")\(count > 0 ? ", \(count) need you" : "")")
        .accessibilityAddTraits(selected ? .isSelected : [])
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

private struct LaneRow: View {
    let row: SessionRow

    var body: some View {
        NavigationLink(value: row.key) {
            if let percent = row.percent {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(row.name).font(.body.weight(.medium))
                        Spacer()
                        Text("\(Text("\(percent)").font(.thin(28)))\(Text(" %").font(.caption))")
                    }
                    ProgressBar(value: Double(percent) / 100)
                }
                .frame(minHeight: 72)
            } else {
                HStack(spacing: 16) {
                    StateGlyph(state: row.state, size: 20)
                    Text(row.name).font(.body.weight(.medium))
                    Spacer()
                    if let command = row.command {
                        Text(command).font(.mono(11)).foregroundStyle(Theme.text3).lineLimit(1).truncationMode(.middle)
                            .frame(maxWidth: 150, alignment: .trailing)
                    }
                }
                .frame(minHeight: 60)
            }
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
