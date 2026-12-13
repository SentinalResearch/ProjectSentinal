// Autocomplete against the Rust shapes (crates/protocol/tests/complete.rs), and the Live Activity's contents.

import Foundation
import Testing
@testable import SentinalKit

@Suite struct CompleteTests {
    private func object(_ text: String) throws -> NSDictionary {
        try #require(JSONSerialization.jsonObject(with: Data(text.utf8)) as? NSDictionary)
    }

    @Test func completeIsTheShapeTheDaemonReads() throws {
        let sent = try object(ClientRequest.complete(sessionId: 4, prefix: "python tr", includeFailed: false, limit: 20).envelope())
        let expected = try object(#"{"version":1,"payload":{"type":"COMPLETE","session_id":4,"prefix":"python tr","cwd":null,"limit":20}}"#)
        #expect(sent == expected)
        let failed = try object(ClientRequest.complete(sessionId: 4, prefix: "g", includeFailed: true, limit: 5).envelope())
        #expect((failed["payload"] as? [String: Any])?["include_failed"] as? Bool == true)
    }

    @Test func completionsDecode() throws {
        let text = """
        {"version":1,"payload":{"type":"COMPLETIONS","completions":[
          {"text":"git status","source":"HISTORY","count":12,"last_at":1700,"last_exit":0,"score":14.5},
          {"text":"git stash list","source":"HISTORY","count":1,"last_at":null,"last_exit":1,"score":0.2},
          {"text":"git standup","source":"RECIPE","count":0,"last_at":null,"last_exit":null,"score":1.0}
        ]}}
        """
        guard case let .completions(list) = try DaemonMessage.decode(text) else { Issue.record("not COMPLETIONS"); return }
        #expect(list.map(\.text) == ["git status", "git stash list", "git standup"])
        #expect(list[0].count == 12 && list[0].lastAt == 1700 && !list[0].failedLast)
        #expect(list[1].failedLast && list[2].source == "RECIPE" && !list[2].failedLast)
    }

    @Test func aLongerPrefixFiltersTheCachedAnswer() {
        var cache = CompletionCache()
        #expect(cache.answer(for: "g") == nil)
        cache.store([Completion(text: "git status"), Completion(text: "git stash"), Completion(text: "go test")], for: "g")
        #expect(cache.answer(for: "g")?.count == 3)
        #expect(cache.answer(for: "git st")?.map(\.text) == ["git status", "git stash"])
        #expect(cache.answer(for: "ls") == nil)                       // not a longer prefix: ask
        #expect(cache.answer(for: "") == nil)                         // shorter: ask

        // A full answer was cut at the limit, so a longer prefix may hold lines it did not list.
        cache.store((0..<Int(CompletionCache.limit)).map { Completion(text: "make \($0)") }, for: "m")
        #expect(cache.answer(for: "ma") == nil)
        #expect(cache.answer(for: "m")?.count == Int(CompletionCache.limit))
    }

    @Test func theStripShowsThreeAndNotTheTypedLine() {
        let list = ["git status", "git stash", "git stash pop", "git switch"].map { Completion(text: $0) }
        #expect(CompletionCache.suggestions(list, typed: "git st").map(\.text) == ["git status", "git stash", "git stash pop"])
        #expect(CompletionCache.suggestions(list, typed: "git stash").map(\.text) == ["git stash pop"])
    }

    // MARK: Live Activity

    @Test func theActivityCountsWaitingAndRunningOnly() throws {
        let summary = try #require(LiveSummary(overview: OverviewModel(snapshot: Demo.snapshot, prompts: Demo.prompts)))
        let overview = OverviewModel(snapshot: Demo.snapshot, prompts: Demo.prompts)
        let waiting = overview.needs.filter { $0.state == .waiting || $0.state == .stalled }.count
        let running = overview.lanes.flatMap(\.rows).filter { $0.state == .running }.count
        #expect(summary.waiting == waiting && summary.running == running)
        #expect(summary.cards.count == min(LiveSummary.shown, waiting + running))
        #expect(summary.cards.allSatisfy { ["WAITING", "STALLED", "RUNNING"].contains($0.state) })
        // The ones that wait come first.
        if waiting > 0 { #expect(summary.cards[0].state != "RUNNING") }
        #expect(LiveSummary(overview: OverviewModel(snapshot: ControlProjectionSnapshot(viewRevision: 0, generatedAt: 0, machines: []))) == nil)
    }

    @Test func headlineNamesWhatThereIs() {
        #expect(LiveSummary(waiting: 2, running: 3, cards: []).headline == "2 waiting · 3 running")
        #expect(LiveSummary(waiting: 0, running: 1, cards: []).headline == "1 running")
        #expect(LiveSummary(waiting: 1, running: 0, cards: []).headline == "1 waiting")
    }

    @Test func linksOpenOneTerminalAndNothingElse() throws {
        let url = try #require(LiveSummary.link(machineId: "gpu-box", sessionId: 42))
        #expect(url.absoluteString == "sentinal://session/gpu-box/42")
        #expect(LiveSummary.session(from: url) == SessionKey(machineId: "gpu-box", sessionId: 42))
        for bad in ["sentinal://answer/gpu/42", "sentinal://session/gpu", "sentinal://session/gpu/x",
                    "sentinal://session/gpu/1/2", "https://session/gpu/1", "sentinal://session//1"] {
            #expect(LiveSummary.session(from: try #require(URL(string: bad))) == nil, "\(bad)")
        }
    }

    // MARK: Progress on the Live Activity

    @Test func aBarOnlyForRealProgress() throws {
        #expect(LiveProgress.make(percent: nil, agent: nil) == nil)              // a plain `sleep`: timer, no bar
        let percent = try #require(LiveProgress.make(percent: 140, agent: nil))
        #expect(percent.percent == 100 && percent.fraction == 1)

        let agent = AgentReportedState(status: "WORKING", task: "migrate tests", step: 3, steps: 8,
                                       estimatedLeftSecs: 600, reportedAt: 1_000_000)
        let steps = try #require(LiveProgress.make(percent: nil, agent: agent))
        #expect(steps.segmented && steps.fraction == 3.0 / 8 && steps.task == "migrate tests")
        let span = try #require(steps.span)
        #expect(span.upperBound.timeIntervalSince1970 == 1_600)                 // reported at + 10 minutes
        #expect(span.lowerBound.timeIntervalSince1970 == 1_000)

        let done = AgentReportedState(status: "DONE", step: 8, steps: 8, reportedAt: 5)
        #expect(LiveProgress.make(percent: nil, agent: done) == nil)            // a finished agent adds nothing
        // Only the agent's own guess (Sentinal's pace estimate needs two steps first): still a span.
        let guess = AgentReportedState(status: "WORKING", step: 1, steps: 8, etaSecs: 720, taskStartedAt: 900_000, reportedAt: 1_000_000)
        let guessed = try #require(LiveProgress.make(percent: nil, agent: guess)?.span)
        #expect(guessed.lowerBound.timeIntervalSince1970 == 900 && guessed.upperBound.timeIntervalSince1970 == 1_720)
        let many = AgentReportedState(status: "WORKING", step: 30, steps: 40, reportedAt: 5)
        #expect(LiveProgress.make(percent: nil, agent: many)?.segmented == false)  // too many steps for segments
    }

    @Test func layoutAndAppearanceTravelAndOldContentStillReads() throws {
        let summary = LiveSummary(waiting: 1, running: 2, cards: [], layout: .list)
        var withLook = summary
        withLook.appearance = "light"
        let back = try JSONDecoder().decode(LiveSummary.self, from: JSONEncoder().encode(withLook))
        #expect(back.layout == .list && back.appearance == "light")
        // An activity started by the previous build has neither.
        let old = try JSONDecoder().decode(LiveSummary.self, from: Data(#"{"waiting":0,"running":1,"cards":[]}"#.utf8))
        #expect(old.layout == .focus && old.appearance == nil)
    }
}
