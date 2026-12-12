import SentinalKit
import SwiftUI

/// The Session's Commands, newest first (`GET_HISTORY` for this Session),
/// as the web's `SessionCommands` panel.
struct CommandsSection: View {
    let model: AppModel
    let sessionId: SessionID
    @State private var commands: [Command] = []
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Overline("Commands")
                Spacer()
                Text("Session #\(sessionId)").font(Theme.mono(11)).foregroundStyle(Theme.text3)
            }
            .padding(.bottom, 4)
            if let error { Text(error).font(Theme.ui(12.5)).foregroundStyle(Theme.text3).padding(.vertical, 8) }
            ForEach(commands.prefix(12)) { command in
                CommandRow(command: command)
            }
            if commands.isEmpty && error == nil {
                Text("No Commands yet.").font(Theme.ui(13)).foregroundStyle(Theme.text3).padding(.vertical, 8)
            }
        }
        .glassPanel(radius: 12, padding: 14)
        // Reload when the Session starts a new Command.
        .task(id: model.store.commands[sessionId]?.id) {
            do {
                if case .history(let found) = try await model.request(.getHistory(sessionId: sessionId, limit: 50)) {
                    commands = found
                    error = nil
                }
            } catch {
                self.error = "Commands are not available: \(error.localizedDescription)"
            }
        }
    }
}

/// What the watcher noticed, newest first, as the web's `EventsList`.
struct EventsSection: View {
    let model: AppModel
    let sessionId: SessionID

    var body: some View {
        let events = (model.store.events[sessionId] ?? []).filter {
            if case .progressUpdated = $0.kind { return false }
            return true
        }
        VStack(alignment: .leading, spacing: 0) {
            Overline("Events").padding(.bottom, 6)
            if events.isEmpty {
                Text("Nothing noted yet.").font(Theme.ui(13)).foregroundStyle(Theme.text3).padding(.vertical, 6)
            }
            ForEach(events.suffix(30).reversed()) { event in
                let line = eventLine(event)
                VStack(spacing: 0) {
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Text(clockText(event.at)).font(Theme.mono(11.5)).foregroundStyle(Theme.text3)
                            .frame(width: 92, alignment: .leading)
                        Text(line.label.uppercased()).font(Theme.mono(11, bold: true)).foregroundStyle(Theme.color(line.state))
                            .frame(width: 92, alignment: .leading)
                        Text(line.text).font(Theme.mono(12)).foregroundStyle(Theme.text1).lineLimit(2)
                        Spacer(minLength: 0)
                    }
                    .padding(.vertical, 7)
                    RowRule()
                }
            }
        }
        .task {
            // Fill in what happened before the app connected.
            _ = try? await model.request(.getEvents(sessionId: sessionId, after: nil, limit: 100))
        }
    }
}

/// An agent Session as a conversation (`GET_CHAT`), as the web's
/// `AgentChatView`: what the owner asked, what the agent said, its tool calls.
struct ChatSection: View {
    let model: AppModel
    let sessionId: SessionID
    @State private var entries: [ChatEntry] = []
    @State private var linked = true

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Overline("Conversation")
                Spacer()
                if !entries.isEmpty {
                    Text("\(entries.count) entries").font(Theme.mono(11)).foregroundStyle(Theme.text3)
                }
            }
            if !linked {
                Text("This agent's conversation file is not linked yet; the terminal still shows everything.")
                    .font(Theme.ui(12.5)).foregroundStyle(Theme.text3)
            }
            ForEach(Array(entries.enumerated()), id: \.offset) { _, entry in
                ChatBubble(entry: entry)
            }
        }
        .glassPanel(radius: 12, padding: 14)
        .task(id: model.store.sessions[sessionId]?.session.updatedAt) {
            if case .chat(_, let isLinked, let found)? = try? await model.request(.getChat(sessionId: sessionId)) {
                linked = isLinked
                entries = found
            }
        }
    }
}

private struct ChatBubble: View {
    let entry: ChatEntry

    var body: some View {
        switch entry.item {
        case .user(let text):
            HStack {
                Spacer(minLength: 60)
                Text(text).font(Theme.ui(13.5)).foregroundStyle(Theme.text1)
                    .padding(.horizontal, 12).padding(.vertical, 8)
                    .background(RoundedRectangle(cornerRadius: 12).fill(Theme.accent.opacity(0.22)))
            }
        case .agent(let text):
            Text(text).font(Theme.ui(13.5)).foregroundStyle(Theme.text1)
                .frame(maxWidth: .infinity, alignment: .leading)
        case .tool(let tool, let summary):
            HStack(spacing: 8) {
                Text(tool).font(Theme.mono(11, bold: true)).foregroundStyle(Theme.accentText)
                Text(summary).font(Theme.mono(12)).foregroundStyle(Theme.text2).lineLimit(1)
            }
            .padding(8).frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 8).fill(Theme.well))
        case .toolResult(let ok, let preview):
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                StateIcon(state: ok ? .completed : .failed, size: 13)
                Text(preview).font(Theme.mono(11.5)).foregroundStyle(Theme.text3).lineLimit(2)
            }
            .padding(.leading, 8)
        case .turnFinished(let uses):
            Text("turn finished · \(uses) tool use\(uses == 1 ? "" : "s")").font(Theme.mono(11)).foregroundStyle(Theme.text3)
        case .other:
            EmptyView()
        }
    }
}
