import SentinalKit
import SwiftUI

/// Every Command the Machine ran, newest first, with search (the web's
/// History page: `GET_HISTORY`, or `SEARCH_COMMANDS` with a query).
struct HistoryView: View {
    let model: AppModel
    var topInset: CGFloat = 76
    @State private var query = ""
    @State private var commands: [Command] = []
    @State private var error: String?
    @State private var loaded = false

    var body: some View {
        PageFrame(topInset: topInset) {
            PageTitle(title: "History", crumb: "History", line: "Every Command, newest first. Search finds any part of a command line.")
            TextField("", text: $query, prompt: Text("Search commands").foregroundStyle(Theme.text3))
                .modifier(SquareField())
            if let error { Text(error).font(Theme.ui(13)).foregroundStyle(Theme.color(SessionState.failed)) }
            VStack(spacing: 0) {
                ForEach(commands) { command in
                    CommandRow(command: command, session: model.store.sessions[command.sessionId]?.name) {
                        model.navigator.go(.session(command.sessionId))
                    }
                }
                if loaded && commands.isEmpty && error == nil {
                    Text(query.isEmpty ? "No Commands yet." : "Nothing matches “\(query)”.")
                        .font(Theme.ui(14)).foregroundStyle(Theme.text3).padding(.vertical, 14)
                }
            }
        }
        .task(id: query) {
            // Wait for typing to pause, as the web's history query does.
            if !query.isEmpty { try? await Task.sleep(for: .milliseconds(250)) }
            guard !Task.isCancelled else { return }
            let trimmed = query.trimmingCharacters(in: .whitespaces)
            do {
                let reply = try await model.request(trimmed.isEmpty
                    ? .getHistory(sessionId: nil, limit: 500) : .searchCommands(query: trimmed, limit: 500))
                if case .history(let found) = reply { commands = found; error = nil }
            } catch {
                self.error = error.localizedDescription
            }
            loaded = true
        }
    }
}

/// One Command: outcome icon, the command line, where and when.
struct CommandRow: View {
    let command: Command
    var session: String?
    var open: (() -> Void)?

    var body: some View {
        Button { open?() } label: {
            VStack(spacing: 0) {
                HStack(alignment: .top, spacing: 14) {
                    StateIcon(state: commandState(command), size: 18).padding(.top, 1)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(command.text).font(Theme.mono(13)).foregroundStyle(Theme.text1).lineLimit(2)
                        Text([session, command.cwd, commandFacts(command)].compactMap { $0 }.joined(separator: " · "))
                            .font(Theme.ui(12)).foregroundStyle(Theme.text3).lineLimit(1)
                    }
                    Spacer(minLength: 8)
                    Text(clockText(command.startedAt)).font(Theme.mono(11.5)).foregroundStyle(Theme.text3)
                }
                .padding(.vertical, 11)
                RowRule()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(open == nil)
    }
}

/// Saved commands with parameters (`LIST_RECIPES`), grouped by category.
struct RecipesView: View {
    let model: AppModel
    var topInset: CGFloat = 76
    @State private var recipes: [Recipe] = []
    @State private var error: String?

    var body: some View {
        PageFrame(topInset: topInset) {
            PageTitle(title: "Recipes", crumb: "Recipes", line: "Saved commands with parameters. Running one from here comes with the next step.")
            if let error { Text(error).font(Theme.ui(13)).foregroundStyle(Theme.color(SessionState.failed)) }
            ForEach(categories, id: \.self) { category in
                VStack(alignment: .leading, spacing: 10) {
                    Overline(category.replacingOccurrences(of: "_", with: " "))
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 300), spacing: 12, alignment: .top)], spacing: 12) {
                        ForEach(recipes.filter { ($0.category ?? "OTHER") == category }) { recipe in
                            RecipeCard(recipe: recipe)
                        }
                    }
                }
            }
        }
        .task {
            do {
                if case .recipes(let found) = try await model.request(.listRecipes) { recipes = found }
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private var categories: [String] {
        Array(Set(recipes.map { $0.category ?? "OTHER" })).sorted()
    }
}

private struct RecipeCard: View {
    let recipe: Recipe

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(recipe.name).font(Theme.ui(15, .bold)).foregroundStyle(Theme.text1)
                Spacer()
                if let project = recipe.project { OutlineBadge(text: project) }
            }
            Text(recipe.command).font(Theme.mono(12.5)).foregroundStyle(Theme.text2)
                .padding(10).frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 10).fill(Theme.well))
            ForEach(recipe.params, id: \.name) { param in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(param.name).font(Theme.mono(12, bold: true)).foregroundStyle(Theme.text1)
                    Text("= \(param.default ?? "")").font(Theme.mono(12)).foregroundStyle(Theme.text2)
                    if let description = param.description {
                        Text(description).font(Theme.ui(11.5)).foregroundStyle(Theme.text3).lineLimit(1)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassPanel(radius: 14, padding: 14)
    }
}

/// Sessions the owner hid; they stay searchable (the web's Hidden page).
struct HiddenView: View {
    let model: AppModel
    var topInset: CGFloat = 76

    var body: some View {
        PageFrame(topInset: topInset) {
            let hidden = model.store.hidden
            PageTitle(title: "Hidden", crumb: "Hidden",
                      line: "\(hidden.count) hidden Session\(hidden.count == 1 ? "" : "s"). They stay searchable; restoring one comes with the next step.")
            VStack(spacing: 0) {
                ForEach(hidden) { live in
                    Button { model.navigator.go(.session(live.id)) } label: {
                        VStack(spacing: 0) {
                            HStack(spacing: 14) {
                                StateIcon(state: live.state, size: 20)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(live.name).font(Theme.ui(14.5, .bold)).foregroundStyle(Theme.text1)
                                    Text(model.store.commands[live.id]?.text ?? live.session.cwd)
                                        .font(Theme.mono(12)).foregroundStyle(Theme.text3).lineLimit(1)
                                }
                                Spacer()
                                Text(live.session.dismissedAt.map { "hidden \(agoText($0))" } ?? "")
                                    .font(Theme.ui(12)).foregroundStyle(Theme.text3)
                            }
                            .padding(.vertical, 12)
                            RowRule()
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }
}
