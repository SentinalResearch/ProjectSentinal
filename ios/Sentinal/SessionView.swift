// Session: the Machine, a bold title and its state; the program's question
// with big Yes / No; the details in a 2-column grid; Open terminal and ^C.

import SwiftUI
import SentinalKit

struct SessionView: View {
    @Environment(AppStore.self) private var store
    let key: SessionKey
    @State private var confirmingInterrupt = false
    @State private var confirmingEnd = false

    var body: some View {
        if let row = store.row(key) {
            ScrollView {
                VStack(alignment: .leading, spacing: 32) {
                    header(row)
                    if row.state == .waiting { question(row) }
                    details(row)
                }
                .padding(.horizontal, Theme.margin)
                .padding(.top, 8)
                .padding(.bottom, 120)
            }
            .background(Theme.ground)
            .navigationTitle(row.name)
            .toolbarTitleDisplayMode(.inline)
            .safeAreaInset(edge: .bottom) { actions(row) }
            .toolbar {
                if row.canSendInput && [.running, .waiting, .stalled, .idle, .created].contains(row.state) {
                    ToolbarItem(placement: .topBarTrailing) {
                        Menu {
                            Button("End terminal…", systemImage: "xmark.circle", role: .destructive) { confirmingEnd = true }
                        } label: { Image(systemName: "ellipsis") }
                        .accessibilityLabel("More")
                    }
                }
            }
            .confirmationDialog("End \(row.name)?", isPresented: $confirmingEnd, titleVisibility: .visible) {
                Button("End terminal", role: .destructive) { store.endTerminal(row.key) }
            } message: {
                Text("Ends the shell and everything running in it on \(row.machineName). This cannot be undone.")
            }
            .sheet(isPresented: $confirmingInterrupt) {
                InterruptSheet(row: row) {
                    confirmingInterrupt = false
                    store.interrupt(row.key)
                }
                .presentationDetents([.medium])
                .presentationDragIndicator(.visible)
            }
        } else {
            ContentUnavailableView("This Session is gone", systemImage: "questionmark.circle",
                                   description: Text("It may have been hidden or removed on its Machine."))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Theme.ground)
        }
    }

    private func header(_ row: SessionRow) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(row.machineName.uppercased()).font(.overline).tracking(0.9).foregroundStyle(Theme.text3)
            Text(row.name).font(.heading(44)).tracking(-1.4).lineLimit(2).minimumScaleFactor(0.7)
            HStack(spacing: 8) {
                StateGlyph(state: row.state, size: 18)
                Text(Theme.word(row.state)).font(.subheadline.weight(.medium)).foregroundStyle(Theme.text2)
            }
            .accessibilityElement(children: .combine)
            if let agent = row.agent {
                Label(agent, systemImage: "sparkles")
                    .font(.subheadline)
                    .foregroundStyle(row.agentNeedsYou ? Theme.color(.waiting) : Theme.accentText)
            }
        }
    }

    @ViewBuilder private func question(_ row: SessionRow) -> some View {
        VStack(alignment: .leading, spacing: 20) {
            VStack(alignment: .leading, spacing: 0) {
                Rectangle().fill(Theme.text1).frame(height: 1.5)
                Text(row.prompt ?? "The program is waiting for input.")
                    .font(row.prompt == nil ? .body : .mono(26))
                    .foregroundStyle(row.prompt == nil ? Theme.text2 : Theme.text1)
                    .padding(.vertical, 24)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Rectangle().fill(Theme.hairline).frame(height: 1)
            }
            if row.canAnswerYesNo {
                HStack(spacing: 16) {
                    Button { store.answer(row.key, with: "y") } label: { Text("Yes  \(Text("y").font(.mono(17, weight: .bold)))") }
                        .buttonStyle(PrimaryButtonStyle())
                    Button { store.answer(row.key, with: "n") } label: { Text("No  \(Text("n").font(.mono(17)))") }
                        .buttonStyle(OutlineButtonStyle())
                }
                Text("Sends the key and Enter. Anything else needs the terminal.")
                    .font(.footnote).foregroundStyle(Theme.text3)
            } else {
                Text(row.canSendInput ? "Answer it in the terminal." : "Sentinal only watches this one. Answer it in its own terminal.")
                    .font(.footnote).foregroundStyle(Theme.text3)
            }
        }
    }

    private func details(_ row: SessionRow) -> some View {
        let started = Date(timeIntervalSince1970: TimeInterval(row.startedAt) / 1000)
        let cells: [(String, String, Bool)] = [
            ("Command", row.command ?? "—", true),
            ("Started", started.formatted(date: .omitted, time: .shortened), false),
            ("Machine", row.machineName, false),
            ("Capture", row.capture.wire.replacingOccurrences(of: "_", with: " ").capitalized, false),
        ]
        return LazyVGrid(columns: [GridItem(.flexible(), spacing: 16), GridItem(.flexible(), spacing: 16)], alignment: .leading, spacing: 0) {
            ForEach(cells, id: \.0) { label, value, mono in
                VStack(alignment: .leading, spacing: 4) {
                    Text(label.uppercased()).font(.overline).tracking(0.9).foregroundStyle(Theme.text3)
                    Text(value).font(mono ? .mono(14) : .body.weight(.medium)).lineLimit(2)
                }
                .frame(maxWidth: .infinity, minHeight: 64, alignment: .leading)
                .overlay(alignment: .bottom) { Rectangle().fill(Theme.hairline).frame(height: 1) }
                .accessibilityElement(children: .combine)
            }
        }
    }

    private func actions(_ row: SessionRow) -> some View {
        HStack(spacing: 12) {
            NavigationLink(value: TerminalRoute(key: row.key)) {
                Label(row.ended ? "What it printed" : "Open terminal", systemImage: "apple.terminal")
            }
            .buttonStyle(PrimaryButtonStyle())
            // An ended terminal opens read only on its saved output; a watch-only one has none.
            .disabled(!(row.canSendInput || (row.ended && row.capture == .full)))
            if row.canSendInput && [.running, .waiting, .stalled, .idle].contains(row.state) {
                Button {
                    let longRunning = (Date().timeIntervalSince1970 * 1000 - Double(row.startedAt)) >= 30_000
                    if longRunning {
                        confirmingInterrupt = true
                    } else {
                        store.interrupt(row.key)
                    }
                } label: {
                    Image(systemName: "stop.fill").font(.title3).foregroundStyle(Theme.destructive)
                        .frame(width: 56, height: 56)
                }
                .glassEffect(.regular.interactive(), in: .circle)
                .accessibilityLabel("Ctrl-C…")
            }
        }
        .padding(.horizontal, Theme.margin)
        .padding(.bottom, 8)
    }
}

/// ^C for a job running 30 s or more is hold-to-send (MOBILE_GLASS_SPEC §5).
struct InterruptSheet: View {
    let row: SessionRow
    let send: () -> Void
    @State private var progress: Double = 0
    @State private var firedTick = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 28) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Interrupt\n\(row.name)?").font(.heading(32)).tracking(-1)
                Text("Sends ^C to \(row.command ?? row.name) on \(row.machineName). Most programs stop; work since the last save is lost.")
                    .font(.subheadline).foregroundStyle(Theme.text2)
            }
            Spacer(minLength: 0)
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.destructive.opacity(0.22))
                GeometryReader { geo in
                    Capsule().fill(Theme.destructive).frame(width: max(56, geo.size.width * progress))
                        .opacity(progress > 0 ? 1 : 0)
                }
                Text("Hold to send ^C").font(.headline).frame(maxWidth: .infinity)
            }
            .frame(height: 56)
            .contentShape(Capsule())
            .onLongPressGesture(minimumDuration: 0.6) {
                firedTick += 1
                send()
            } onPressingChanged: { pressing in
                withAnimation(.linear(duration: pressing ? 0.6 : 0.2)) { progress = pressing ? 1 : 0 }
            }
            .sensoryFeedback(.impact(weight: .heavy), trigger: firedTick)
            .accessibilityElement()
            .accessibilityLabel("Send Ctrl-C to \(row.name)")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction {
                firedTick += 1
                send()
            }
            Text("Under 30 s, ^C goes at once.").font(.footnote).foregroundStyle(Theme.text3).frame(maxWidth: .infinity)
        }
        .padding(Theme.margin)
        .padding(.top, 12)
    }
}

private extension SessionRow {
    /// The terminal has ended: no live screen, only what it printed.
    var ended: Bool { ![.running, .waiting, .stalled, .idle, .created].contains(state) }
}
