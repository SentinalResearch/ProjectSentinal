import Testing
@testable import SentinalKit

@Suite struct OverviewTests {
    let model = OverviewModel(snapshot: Demo.snapshot, prompts: Demo.prompts)

    @Test func needsYouIsFailedThenWaitingThenStalled() {
        #expect(model.needs.map(\.state) == [.failed, .waiting, .waiting, .stalled])
        #expect(model.headline.count == 4)
        #expect(model.headline.words == "need you.")
    }

    @Test func summaryCountsEverySessionAndOnlineMachines() {
        #expect(model.summary == "7 sessions · 2 machines")
    }

    @Test func lanesHoldLiveSessionsOnlyAndSayTheLoad() throws {
        let rtx = try #require(model.lanes.first { $0.machineId == "rtx-pc" })
        #expect(rtx.rows.map(\.name) == ["Qwen Training", "vLLM"])
        #expect(rtx.rows.first?.percent == 69)
        #expect(rtx.load == "GPU 55 %")
        let macbook = try #require(model.lanes.first { $0.machineId == "macbook" })
        #expect(!macbook.online)
        #expect(macbook.load == "offline")
    }

    @Test func aMachineFilterNarrowsNeedsAndLanes() {
        let mini = OverviewModel(snapshot: Demo.snapshot, prompts: Demo.prompts, machineFilter: "mac-mini")
        #expect(mini.needs.map(\.name) == ["npm install", "Compression"])
        #expect(mini.lanes.map(\.machineId) == ["mac-mini"])
        #expect(mini.summary == "7 sessions · 2 machines")
    }

    @Test func hiddenRowsLeaveNeedsYou() {
        let key = SessionKey(machineId: "rtx-pc", sessionId: 131)
        let hidden = OverviewModel(snapshot: Demo.snapshot, prompts: Demo.prompts, hidden: [key])
        #expect(!hidden.needs.contains { $0.key == key })
        #expect(hidden.summary == "6 sessions · 2 machines")   // the count leaves out what the lists leave out
    }

    @Test func nothingNeedingYouSaysAllQuiet() {
        let quiet = ControlProjectionSnapshot(viewRevision: 1, generatedAt: 0, machines: [])
        #expect(OverviewModel(snapshot: quiet).headline.count == nil)
        #expect(OverviewModel(snapshot: quiet).headline.words == "All quiet.")
    }

    @Test func yesNoOnlyForAYesNoQuestionThatTakesInput() throws {
        let npm = try #require(model.needs.first { $0.name == "npm install" })
        #expect(npm.canAnswerYesNo)
        // Sentinal only watches the fine-tune's log, so it cannot type into it.
        let tune = try #require(model.needs.first { $0.name == "Tailed fine-tune" })
        #expect(!tune.canAnswerYesNo)
    }

    @Test func yesNoPatterns() {
        #expect(Answers.isYesNo("Continue? [y/N]"))
        #expect(Answers.isYesNo("Proceed (Y/n)"))
        #expect(Answers.isYesNo("Delete? [yes/no]"))
        #expect(!Answers.isYesNo("Type yes to continue (yes/no)"))
        #expect(!Answers.isYesNo("Password:"))
        #expect(!Answers.isYesNo(nil))
        #expect(Answers.bytes(for: "y") == "y\r")
    }

    @Test func nameFallsBackToCommandThenNumber() {
        var session = ProjectedSession(id: 4, title: nil, state: .running, createdAt: 0, updatedAt: 0, currentCommandLabel: "python3 serve.py")
        #expect(OverviewModel.name(session) == "python3 serve.py")
        session.currentCommandLabel = nil
        #expect(OverviewModel.name(session) == "Session 4")
        session.title = "  "
        #expect(OverviewModel.name(session) == "Session 4")
    }

    @Test func percentComesFromTheLatestProgressEventWhenHealthHasNone() {
        let session = ProjectedSession(id: 2, title: "t", state: .running, createdAt: 0, updatedAt: 0)
        let events = [
            ProjectedEventSummary(id: 1, sessionId: 2, at: 10, facts: .progress(current: 10, total: 100, unit: "EPOCH")),
            ProjectedEventSummary(id: 2, sessionId: 2, at: 20, facts: .progress(current: 30, total: 40, unit: "EPOCH")),
            ProjectedEventSummary(id: 3, sessionId: 9, at: 30, facts: .progress(current: 1, total: 2, unit: "EPOCH")),
        ]
        #expect(OverviewModel.percent(session, events: events) == 75)
        #expect(OverviewModel.percent(session, events: []) == nil)

        let withLaterCheckpoint = events + [
            ProjectedEventSummary(id: 4, sessionId: 2, at: 40, facts: .checkpoint),
        ]
        #expect(OverviewModel.percent(session, events: withLaterCheckpoint) == 75)
        #expect(OverviewModel.clampedPercent(.nan) == nil)
        #expect(OverviewModel.clampedPercent(.infinity) == nil)
        #expect(OverviewModel.clampedPercent(1e30) == 1000)
    }

    @Test func sortingHandlesInt64MinTimestampWithoutOverflow() {
        var snapshot = Demo.snapshot
        snapshot.machines[0].sessions[1].processStartedAt = Int64.min
        let model = OverviewModel(snapshot: snapshot)
        #expect(model.needs.contains { $0.startedAt == Int64.min })
    }
}
