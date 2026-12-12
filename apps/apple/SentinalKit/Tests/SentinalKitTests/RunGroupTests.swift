import Foundation
import Testing

@testable import SentinalKit

@MainActor
private func mockStore() -> SessionStore {
    let store = SessionStore()
    MockFeed(store: store, interval: 0).start()
    return store
}

@MainActor
@Test func theMockRunGroupsLikeTheWeb() throws {
    let runs = mockStore().runs
    #expect(runs.map(\.name) == ["layout-tests"])
    let run = try #require(runs.first)
    #expect(run.lead?.live.name == "layout-tests queue")
    #expect(run.percent == 59)
    #expect(run.live.map(\.label) == ["gemma / job-1", "gemma / job-2", "ministral / job-1"])
    #expect(run.running == 4)  // the lead counts as running, as on the web
    #expect(run.failed == 1)
    #expect(run.failedParts.map(\.label) == ["ministral / job-2"])
    #expect(run.finished.count == 2)  // the failed part and qwen, which is IDLE
    #expect(run.tone == .failed)
    #expect(run.leftSecs == 3 * 3600 + 20 * 60)
    #expect(run.summaryText == "4 running · 1 failed · 2 done · 52 m left")
}

@MainActor
@Test func theSummaryLineCountsWhatMatters() {
    let summary = mockStore().summary
    #expect(summary.running == 5)
    // The waiting Claude Session and the failed ministral part, as the hero.
    #expect(summary.needsOwner == 2)
    #expect(summary.text == "5 running · 2 need you · 3 h 25 m left")
}

@MainActor
@Test func attentionMatchesTheWebsNeedsYou() {
    let store = mockStore()
    // The waiting Claude Session and the failed ministral part.
    #expect(Set(store.attention.map(\.id)) == [201, 105])
    // Lanes keep ungrouped live work that does not need you.
    #expect(store.lane.map(\.id) == [202])
}

@MainActor
@Test func aNewCommandClearsOldProgress() throws {
    let store = mockStore()
    #expect(store.sessions[102]?.percent == 72)
    var session = try #require(store.sessions[102]?.session)
    session.currentCommand = 999
    session.estimate = nil
    store.apply(.sessionUpdated(session))
    #expect(store.sessions[102]?.progress == nil)
    store.apply(.sessionsDeleted([102]))
    #expect(store.sessions[102] == nil)
}

@MainActor
@Test func ticksMoveTheMockAlong() {
    let store = SessionStore()
    let feed = MockFeed(store: store, interval: 0)
    feed.start()
    let before = store.sessions[102]?.progress?.current ?? 0
    feed.tick()
    #expect((store.sessions[102]?.progress?.current ?? 0) > before)
}

@Test func ungroupedSessionsMakeNoRuns() {
    #expect(runGroups([]).isEmpty)
    let session = MockFeed.sampleSessions(now: 0).first { $0.group == nil }!
    #expect(runGroups([LiveSession(session: session)]).isEmpty)
}

@Test func estimatesAreSaidLikeTheWeb() {
    #expect(shortDuration(45) == "45 s")
    #expect(shortDuration(240) == "4 m")
    #expect(shortDuration(4800) == "1 h 20 m")
    #expect(shortDuration(7200) == "2 h")
    #expect(estimateText(ProgressEstimate(basis: .counts, confidence: .high, leftSecs: 240)) == "about 4 m left")
    #expect(estimateText(ProgressEstimate(basis: .counts, confidence: .low, leftSecs: 240)) == "roughly 4 m left")
    #expect(estimateText(ProgressEstimate(basis: .counts, confidence: .high, leftSecs: 0)) == "almost done")
    #expect(estimateText(ProgressEstimate(basis: .counts, confidence: .high, leftSecs: 240, stalledSecs: 180))
        == "no progress for 3 m")
    #expect(estimateText(ProgressEstimate(basis: .history, confidence: .medium, leftSecs: 120, typicalSecs: 360))
        == "usually 6 m · about 2 m left")
    #expect(estimateText(ProgressEstimate(basis: .history, confidence: .medium, typicalSecs: 360, longerThanUsual: true))
        == "taking longer than usual (usually 6 m)")
    #expect(estimateText(nil) == nil)
    #expect(estimateShort(ProgressEstimate(basis: .counts, confidence: .high, stalledSecs: 5)) == "stalled?")
}
