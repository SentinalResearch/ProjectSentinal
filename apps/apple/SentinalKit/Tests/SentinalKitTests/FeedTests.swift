import Foundation
import Testing

@testable import SentinalKit

@MainActor
@Test func theMockAnswersEveryRequest() async throws {
    let store = SessionStore()
    let feed = MockFeed(store: store, interval: 0)
    feed.start()

    guard case .history(let all) = try await feed.request(.getHistory(sessionId: nil, limit: 100)) else {
        Issue.record("expected HISTORY"); return
    }
    #expect(all.count >= 10)
    #expect(all.map(\.startedAt) == all.map(\.startedAt).sorted(by: >))

    guard case .history(let found) = try await feed.request(.searchCommands(query: "cargo", limit: 10)) else {
        Issue.record("expected HISTORY"); return
    }
    #expect(!found.isEmpty && found.allSatisfy { $0.text.contains("cargo") })

    guard case .chat(_, let linked, let entries) = try await feed.request(.getChat(sessionId: 201)) else {
        Issue.record("expected CHAT"); return
    }
    #expect(linked && !entries.isEmpty)

    guard case .recipes(let recipes) = try await feed.request(.listRecipes) else {
        Issue.record("expected RECIPES"); return
    }
    #expect(recipes.count == 3)
}

@MainActor
@Test func theStoreKeepsCommandsEventsAndMetrics() {
    let store = SessionStore()
    MockFeed(store: store, interval: 0).start()
    #expect(store.commands[202]?.text == "python train.py --config moe.yaml")
    #expect(store.events[105]?.contains { if case .errorDetected = $0.kind { true } else { false } } == true)
    #expect(store.metrics?.gpus.first?.utilPercent != nil)
    #expect(store.done.map(\.id) == [203])
    #expect(store.hidden.map(\.id) == [204])

    // An older COMMAND_UPDATED never replaces a newer one.
    var older = store.commands[202]!
    older.id = 1
    older.text = "old"
    store.apply(.commandUpdated(older))
    #expect(store.commands[202]?.text == "python train.py --config moe.yaml")
}

@Test func repliesMatchTheirRequests() {
    #expect(ClientRequest.getChat(sessionId: 1).isAnswered(by: .chat(sessionId: 1, linked: false, entries: [])))
    #expect(!ClientRequest.getChat(sessionId: 1).isAnswered(by: .chat(sessionId: 2, linked: false, entries: [])))
    #expect(ClientRequest.searchCommands(query: "x", limit: 1).isAnswered(by: .history([])))
    #expect(ClientRequest.listRecipes.isAnswered(by: .error("nope")))
    #expect(!ClientRequest.listRecipes.isAnswered(by: .history([])))
}
