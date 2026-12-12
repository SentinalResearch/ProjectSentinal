// Commands: every Command this Session ran, newest first, as a block with its
// exit code, time and output. Tap to unfold; copy the command or the output;
// Run again puts the command in the Line field to read and send (never sends);
// Find shows it in the terminal. See SentinalKit/CommandBlocks.swift for where
// each part comes from and why the command text is the daemon's record.

import SwiftUI
import UIKit
import SentinalKit

@MainActor
@Observable
final class CommandBlocksModel {
    enum State: Equatable { case loading, ready, failed(String) }

    private(set) var state: State = .loading
    private(set) var blocks: [CommandBlock] = []
    private let key: SessionKey
    private let route: (client: ControlClient, token: String, control: String?)?

    /// The most saved output read for blocks; older output is simply not shown.
    nonisolated static let readLimit: UInt64 = 16 * 1024 * 1024

    init(key: SessionKey, route: (client: ControlClient, token: String, control: String?)?) {
        self.key = key
        self.route = route
    }

    func load() async {
        guard let route else { blocks = Self.demo; state = .ready; return }
        state = .loading
        let key = self.key
        do {
            // Parse potentially large logs off the main actor so scrolling and UI stay responsive.
            blocks = try await Task.detached(priority: .userInitiated) {
                async let history = route.client.history(machineId: key.machineId, controlMachineId: route.control,
                                                         sessionId: key.sessionId, token: route.token)
                var parser = OutputMarkParser()
                var offset: UInt64 = 0
                while offset < Self.readLimit {
                    try Task.checkCancellation()
                    let page = try await route.client.output(machineId: key.machineId, controlMachineId: route.control,
                                                             sessionId: key.sessionId, offset: offset, token: route.token)
                    parser.feed(page.bytes)
                    if page.complete || page.next <= offset { break }
                    offset = page.next
                }
                return CommandBlock.build(history: try await history, pieces: parser.piecesIncludingOpen).reversed()
            }.value
            state = .ready
        } catch is CancellationError {
            return
        } catch {
            state = .failed((error as? LocalizedError)?.errorDescription ?? "The Commands could not be read.")
        }
    }

    private static let demo: [CommandBlock] = {
        let now = Demo.now
        return [
            CommandBlock(command: RecordedCommand(id: 3, sessionId: 7, text: "npm install", cwd: "~/web", startedAt: now - 120_000, finishedAt: nil, exitCode: nil),
                         output: "added 412 packages, audited 413 in 9s\n\n2 moderate severity vulnerabilities\nContinue? [y/N]", truncated: false),
            CommandBlock(command: RecordedCommand(id: 2, sessionId: 7, text: "pytest -q tests/parser", cwd: "~/web", startedAt: now - 600_000, finishedAt: now - 586_000, exitCode: 1),
                         output: "........F..F.....F......\nFAILED tests/parser/test_split.py::test_empty\nFAILED tests/parser/test_split.py::test_quotes\nFAILED tests/parser/test_tokens.py::test_unicode\n3 failed, 209 passed in 14.2s", truncated: false),
            CommandBlock(command: RecordedCommand(id: 1, sessionId: 7, text: "git status -s", cwd: "~/web", startedAt: now - 900_000, finishedAt: now - 899_900, exitCode: 0),
                         output: " M src/parser.rs\n M tests/parser.rs\n?? notes.md", truncated: false),
        ]
    }()
}

struct CommandBlocksSheet: View {
    @Environment(AppStore.self) private var store
    let key: SessionKey
    /// Puts a command in the Line field.
    let runAgain: (String) -> Void
    /// Opens find in the terminal with this text.
    let find: (String) -> Void
    @State private var model: CommandBlocksModel?
    @State private var open: Set<UInt64> = []
    @State private var copied: String?
    @State private var copyToken = 0

    var body: some View {
        NavigationStack {
            Group {
                switch model?.state ?? .loading {
                case .loading:
                    ProgressView("Reading this Session's Commands…").tint(Theme.text2).frame(maxWidth: .infinity, maxHeight: .infinity)
                case let .failed(reason):
                    ContentUnavailableView("Commands not available", systemImage: "exclamationmark.triangle", description: Text(reason))
                case .ready where (model?.blocks ?? []).isEmpty:
                    ContentUnavailableView("No Commands yet", systemImage: "terminal",
                                           description: Text("Commands appear here once the shell's Sentinal hooks report them."))
                case .ready:
                    list(model?.blocks ?? [])
                }
            }
            .background(Theme.ground)
            .navigationTitle("Commands")
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button { Task { await model?.load() } } label: { Image(systemName: "arrow.clockwise") }
                        .accessibilityLabel("Read again")
                }
            }
            .overlay(alignment: .bottom) {
                if let copied {
                    Label(copied, systemImage: "checkmark").font(.subheadline.weight(.medium))
                        .padding(.horizontal, 16).padding(.vertical, 10)
                        .glassEffect(.regular, in: .capsule).padding(.bottom, 16)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .animation(.default, value: copied)
        }
        .task {
            let current = model ?? store.commandBlocks(for: key)
            model = current
            await current.load()
        }
        .presentationBackground(Theme.ground)
    }

    private func list(_ blocks: [CommandBlock]) -> some View {
        List {
            ForEach(blocks) { block in
                BlockRow(block: block, open: open.contains(block.id))
                    .contentShape(Rectangle())
                    .onTapGesture { toggle(block.id) }
                    .listRowInsets(EdgeInsets(top: 0, leading: Theme.margin, bottom: 0, trailing: Theme.margin))
                    .listRowBackground(Theme.ground)
                    .listRowSeparatorTint(Theme.hairline)
                    .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
                    .swipeActions(edge: .leading) {
                        Button("Run again", systemImage: "arrow.counterclockwise") { runAgain(block.command.text) }.tint(Theme.accent)
                    }
                    .swipeActions(edge: .trailing) {
                        if let output = block.output { Button("Copy output", systemImage: "doc.on.doc") { copy(output, "Output copied") }.tint(.gray) }
                    }
                    .contextMenu {
                        Button("Copy command", systemImage: "terminal") { copy(block.command.text, "Command copied") }
                        if let output = block.output { Button("Copy output", systemImage: "doc.on.doc") { copy(output, "Output copied") } }
                        Button("Run again", systemImage: "arrow.counterclockwise") { runAgain(block.command.text) }
                        Button("Find in the terminal", systemImage: "magnifyingglass") { find(block.command.text) }
                    } preview: {
                        BlockRow(block: block, open: true).padding(16).frame(width: 360).background(Theme.ground)
                    }
                    .accessibilityAction(named: "Copy command") { copy(block.command.text, "Command copied") }
                    .accessibilityAction(named: "Run again") { runAgain(block.command.text) }
            }
            Text("Command, exit and time are the Machine's own record. Run again puts the command in the Line field; nothing is sent until you send it.")
                .font(.footnote).foregroundStyle(Theme.text3)
                .listRowBackground(Theme.ground).listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 16, leading: Theme.margin, bottom: 24, trailing: Theme.margin))
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
    }

    private func toggle(_ id: UInt64) {
        withAnimation(.snappy) { if open.contains(id) { open.remove(id) } else { open.insert(id) } }
    }

    private func copy(_ text: String, _ said: String) {
        UIPasteboard.general.string = text
        copyToken += 1
        let token = copyToken
        copied = said
        Task {
            try? await Task.sleep(for: .seconds(1.6))
            if copyToken == token { copied = nil }
        }
    }
}

/// One block: glyph, command, exit and time; then the output, folded or open.
private struct BlockRow: View {
    let block: CommandBlock
    let open: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                StateGlyph(state: block.running ? .running : block.failed ? .failed : .completed, size: 16)
                    .alignmentGuide(.firstTextBaseline) { $0[.bottom] - 3 }
                Text(block.command.text).font(.mono(14, weight: .medium)).foregroundStyle(Theme.text1)
                    .lineLimit(open ? nil : 2)
                Spacer(minLength: 8)
                Image(systemName: "chevron.down").font(.caption.weight(.semibold)).foregroundStyle(Theme.text3)
                    .rotationEffect(.degrees(open ? 180 : 0))
            }
            Text(meta).font(.caption).foregroundStyle(block.failed ? Theme.color(.failed) : Theme.text3)
            if let text = open ? block.output : block.preview(lines: 2) {
                Text(text)
                    .font(.mono(12))
                    .foregroundStyle(Color(red: 0.831, green: 0.831, blue: 0.816))
                    .lineLimit(open ? nil : 5)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(12)
                    .background(Theme.terminal, in: RoundedRectangle(cornerRadius: 12))
                if open && block.truncated {
                    Text("Only the first 256 KB of this output is shown here.").font(.caption2).foregroundStyle(Theme.text3)
                }
            } else if block.output == nil {
                Text("Output not found in the saved log.").font(.caption).foregroundStyle(Theme.text3)
            }
        }
        .padding(.vertical, 14)
        .accessibilityElement(children: .combine)
        .accessibilityHint(open ? "Tap to fold" : "Tap to unfold")
    }

    private var meta: String {
        let started = Date(timeIntervalSince1970: TimeInterval(block.command.startedAt) / 1000).formatted(date: .omitted, time: .shortened)
        if block.running { return "running · started \(started)" }
        let exit = block.command.exitCode.map { "exit \($0)" } ?? "finished"
        return [exit, block.durationText, started].compactMap { $0 }.joined(separator: " · ")
    }
}
