import Foundation

/// Sample Sessions that move, so the apps run without a daemon: a grouped
/// `layout-tests` run (a lead queue, gemma and ministral parts with one
/// failed, qwen done) and two ungrouped Sessions, one waiting on the owner.
/// It feeds the store through `apply`, the same path as `LiveFeed`, and
/// answers requests from `MockSamples`.
@MainActor
public final class MockFeed: SessionFeed {
    private let store: SessionStore
    private var timer: Task<Void, Never>?
    private var sessions: [Session] = []
    private var progress: [SessionID: Progress] = [:]
    private var eventID = 10_000
    private var ticks = 0
    /// Seconds between ticks; tests set 0 and call `tick()` themselves.
    private let interval: Double

    public init(store: SessionStore, interval: Double = 2) {
        self.store = store
        self.interval = interval
    }

    public func start() {
        let now = Timestamp(Date().timeIntervalSince1970 * 1000)
        sessions = MockFeed.sampleSessions(now: now)
        progress = MockFeed.sampleProgress
        store.apply(.machine(MockSamples.machine()))
        store.apply(.sessions(sessions))
        for command in MockSamples.commands(now: now).sorted(by: { $0.id < $1.id }) { store.apply(.commandUpdated(command)) }
        store.apply(.events(MockSamples.events(now: now)))
        store.apply(.machineMetrics(MockSamples.metrics(now: now, tick: 0)))
        store.apply(.events(progress.sorted { $0.key < $1.key }.map { nextEvent($0.key, .progressUpdated($0.value), now) }))
        store.apply(.event(nextEvent(201, .waitingForInput(prompt: "Allow Claude to edit web/e2e/session-smoke.spec.ts?"), now)))
        store.connection = .connected
        guard interval > 0, timer == nil else { return }
        timer = Task { [weak self, interval] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(interval))
                self?.tick()
            }
        }
    }

    public func stop() {
        timer?.cancel()
        timer = nil
        store.connection = .idle
    }

    /// Answers a request from the samples, as the daemon would.
    public func request(_ request: ClientRequest) async throws -> DaemonMessage {
        let now = Timestamp(Date().timeIntervalSince1970 * 1000)
        let reply: DaemonMessage
        switch request {
        case .getMachine: reply = .machine(MockSamples.machine())
        case .listSessions: reply = .sessions(sessions)
        case .getEvents(let sessionId, _, let limit):
            let all = (store.events.values.flatMap { $0 }).filter { sessionId == nil || $0.sessionId == sessionId }
            reply = .events(Array(all.sorted { $0.id < $1.id }.suffix(limit)))
        case .getHistory(let sessionId, let limit):
            let all = MockSamples.commands(now: now).filter { sessionId == nil || $0.sessionId == sessionId }
            reply = .history(Array(all.sorted { $0.startedAt > $1.startedAt }.prefix(limit)))
        case .searchCommands(let query, let limit):
            let all = MockSamples.commands(now: now).filter { $0.text.localizedCaseInsensitiveContains(query) }
            reply = .history(Array(all.sorted { $0.startedAt > $1.startedAt }.prefix(limit)))
        case .listRecipes: reply = .recipes(MockSamples.recipes)
        case .getChat(let sessionId):
            let linked = sessionId == 201
            reply = .chat(sessionId: sessionId, linked: linked, entries: linked ? MockSamples.chat(now: now) : [])
        case .getMachineDetails: reply = .machineDetails(MockSamples.details(now: now))
        }
        store.apply(reply)
        return reply
    }

    /// Moves every running sample along by one step.
    public func tick() {
        let now = Timestamp(Date().timeIntervalSince1970 * 1000)
        ticks += 1
        store.apply(.machineMetrics(MockSamples.metrics(now: now, tick: ticks)))
        for index in sessions.indices where sessions[index].state == .running {
            let id = sessions[index].id
            if var counted = progress[id], let total = counted.total {
                counted.current = min(total, counted.current + total / 400)
                progress[id] = counted
                store.apply(.event(nextEvent(id, .progressUpdated(counted), now)))
                if counted.current >= total {
                    sessions[index].state = .idle
                    sessions[index].estimate = nil
                    sessions[index].health?.overall = .healthy
                }
            }
            if let left = sessions[index].estimate?.leftSecs {
                sessions[index].estimate?.leftSecs = max(0, left - Int(max(interval, 1)))
            }
            sessions[index].updatedAt = now
            store.apply(.sessionUpdated(sessions[index]))
        }
    }

    private func nextEvent(_ session: SessionID, _ kind: Event.Kind, _ at: Timestamp) -> Event {
        eventID += 1
        return Event(id: eventID, sessionId: session, at: at, kind: kind)
    }

    nonisolated static let sampleProgress: [SessionID: Progress] = [
        101: Progress(current: 13, total: 22, unit: "job"),
        102: Progress(current: 360, total: 500, unit: "page"),
        103: Progress(current: 120, total: 500, unit: "page"),
        104: Progress(current: 20, total: 500, unit: "page"),
        202: Progress(current: 41, total: 100, unit: "epoch"),
    ]

    /// The sample Sessions, `now` in Unix milliseconds.
    nonisolated public static func sampleSessions(now: Timestamp) -> [Session] {
        let minute: Timestamp = 60_000
        func make(
            _ id: SessionID, _ title: String?, group: String?, state: SessionState,
            startedMinutesAgo: Timestamp, cwd: String = "~/work/layout-tests"
        ) -> Session {
            Session(
                id: id, machineId: "mock", title: title, cwd: cwd, state: state,
                currentCommand: state == .running || state == .waiting ? id * 10 : nil,
                processStartedAt: now - startedMinutesAgo * minute, exitCode: nil,
                health: Health(progress: nil, errors: 0, overall: .healthy, evidence: []),
                codingAgent: nil, agentState: nil, estimate: nil, group: group,
                dismissedAt: nil, sandbox: nil,
                createdAt: now - startedMinutesAgo * minute, updatedAt: now
            )
        }

        var lead = make(101, "layout-tests queue", group: "layout-tests", state: .running, startedMinutesAgo: 64)
        lead.estimate = ProgressEstimate(basis: .history, confidence: .medium, leftSecs: 52 * 60, typicalSecs: 110 * 60, runs: 6)

        var gemma1 = make(102, "gemma job-1", group: "layout-tests/gemma/job-1", state: .running, startedMinutesAgo: 51)
        gemma1.estimate = ProgressEstimate(basis: .counts, confidence: .high, leftSecs: 40 * 60, perMinute: 7)

        var gemma2 = make(103, "gemma job-2", group: "layout-tests/gemma/job-2", state: .running, startedMinutesAgo: 22)
        gemma2.estimate = ProgressEstimate(basis: .counts, confidence: .low, leftSecs: 95 * 60, perMinute: 4)

        var ministral1 = make(104, "ministral job-1", group: "layout-tests/ministral/job-1", state: .running, startedMinutesAgo: 9)
        ministral1.estimate = ProgressEstimate(basis: .counts, confidence: .low, leftSecs: 3 * 3600 + 20 * 60, perMinute: 2)

        var ministral2 = make(105, "ministral job-2", group: "layout-tests/ministral/job-2", state: .failed, startedMinutesAgo: 30)
        ministral2.exitCode = 1
        ministral2.health = Health(progress: nil, errors: 3, overall: .failed, evidence: ["CUDA out of memory at page 212", "exit code 1"])

        var qwen = make(106, "qwen job-1", group: "layout-tests/qwen/job-1", state: .idle, startedMinutesAgo: 80)
        qwen.exitCode = 0

        var claude = make(201, nil, group: nil, state: .waiting, startedMinutesAgo: 18, cwd: "~/work/sentinal")
        claude.codingAgent = CodingAgentSummary(agent: "CLAUDE", working: false)
        claude.agentState = AgentReportedState(
            status: .waiting, detail: "Needs permission to edit a test", task: "Fix the flaky e2e smoke test",
            step: 3, steps: 7, etaSecs: nil, estimatedLeftSecs: 12 * 60, reportedAt: now - minute)

        var training = make(202, "Qwen Training", group: nil, state: .running, startedMinutesAgo: 140, cwd: "~/Projects/TIM")
        training.estimate = ProgressEstimate(basis: .counts, confidence: .high, leftSecs: 3 * 3600 + 25 * 60, perMinute: 0.3)

        var build = make(203, "release build", group: nil, state: .completed, startedMinutesAgo: 35, cwd: "~/work/sentinal")
        build.exitCode = 0

        var site = make(204, "site tests", group: nil, state: .completed, startedMinutesAgo: 300, cwd: "~/work/site")
        site.exitCode = 0
        site.dismissedAt = now - 200 * minute

        return [lead, gemma1, gemma2, ministral1, ministral2, qwen, claude, training, build, site]
    }
}
