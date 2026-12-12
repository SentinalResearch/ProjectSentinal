// The app's state: demo data, or the owner's control over Tailscale.
// Live: one snapshot, then the ordered live stream; a gap or SNAPSHOT_REQUIRED
// loads a new snapshot; a dropped connection retries with backoff; an ended
// sign-in returns to the connect screen. Prompt text is fetched from the owning
// Machine, never from the control's store.

import Observation
import SwiftUI
import SentinalKit

@MainActor
@Observable
final class AppStore {
    enum Mode: Equatable { case signedOut, demo, live }

    enum Link: Equatable {
        case connecting
        case live
        case reconnecting(String)
    }

    private(set) var mode: Mode
    private(set) var link: Link = .connecting
    private(set) var snapshot: ControlProjectionSnapshot
    private(set) var prompts: [SessionKey: String] = [:]
    private(set) var hidden: Set<SessionKey> = []
    private(set) var credentials: Credentials?
    var machineFilter: String?
    /// A one-line confirmation such as "Sent y to npm install".
    private(set) var banner: String?
    /// Counts answers and interrupts, so the view can play a haptic.
    private(set) var feedbackTick = 0

    private var liveTask: Task<Void, Never>?
    private var directTask: Task<Void, Never>?
    /// Sessions asked of Machines the snapshot does not cover, by Machine.
    private var directSessions: [String: [ProjectedSession]] = [:]
    private var asked: [SessionKey: UInt64] = [:]
    private var promptEvents: [SessionKey: UInt64] = [:]

    init() {
        let arguments = ProcessInfo.processInfo.arguments
        if arguments.contains("--demo") || UserDefaults.standard.bool(forKey: "useDemo") {
            mode = .demo
            snapshot = Demo.snapshot
            prompts = Demo.prompts
        } else if let saved = Keychain.load(), !saved.expired {
            mode = .live
            credentials = saved
            snapshot = ControlProjectionSnapshot(viewRevision: 0, generatedAt: 0, machines: [])
            startLive()
        } else {
            mode = .signedOut
            snapshot = ControlProjectionSnapshot(viewRevision: 0, generatedAt: 0, machines: [])
        }
    }

    var overview: OverviewModel {
        OverviewModel(snapshot: snapshot, prompts: prompts, hidden: hidden, machineFilter: machineFilter)
    }

    /// Every Session on every Machine, for the Terminals tab and search.
    var allRows: [SessionRow] {
        snapshot.machines.flatMap { machine in
            machine.sessions.map { OverviewModel.row($0, machine: machine, prompt: prompts[SessionKey(machineId: machine.machineId, sessionId: $0.id)]) }
        }
    }

    func row(_ key: SessionKey) -> SessionRow? {
        guard let machine = snapshot.machines.first(where: { $0.machineId == key.machineId }),
              let session = machine.sessions.first(where: { $0.id == key.sessionId }) else { return nil }
        return OverviewModel.row(session, machine: machine, prompt: prompts[key])
    }

    var controlHost: String { credentials?.base.host() ?? "" }

    /// The Commands view for a Session: the Machine's records when live, demo blocks otherwise.
    func commandBlocks(for key: SessionKey) -> CommandBlocksModel {
        guard mode == .live, let credentials else { return CommandBlocksModel(key: key, route: nil) }
        return CommandBlocksModel(key: key, route: (ControlClient(base: credentials.base), credentials.token, snapshot.controlMachineId))
    }

    /// A terminal for a Session: attached to its owning Machine when live, a local stand-in in demo.
    func terminalSession(for key: SessionKey) -> TerminalSession {
        guard mode == .live, let credentials else { return TerminalSession(key: key, route: nil) }
        return TerminalSession(key: key, route: (ControlClient(base: credentials.base), credentials.token, snapshot.controlMachineId))
    }

    // MARK: Sign-in

    #if DEBUG
    static let allowLoopback = true
    #else
    static let allowLoopback = false
    #endif

    /// Signs in with the owner password, keeps the token in the Keychain and goes live.
    func signIn(address: String, password: String) async throws {
        let base = try ControlAddress.parse(address, allowLoopback: Self.allowLoopback)
        let session = try await ControlClient(base: base).login(password: password)
        let saved = Credentials(base: base, token: session.token, expiresAt: session.expiresAt)
        try Keychain.save(saved)
        UserDefaults.standard.set(false, forKey: "useDemo")
        UserDefaults.standard.set(base.absoluteString, forKey: "lastControl")
        credentials = saved
        reset(to: .live)
        startLive()
    }

    /// Ends the sign-in at the control (best effort) and here.
    func signOut() {
        if let credentials {
            let client = ControlClient(base: credentials.base)
            Task { try? await client.logout(token: credentials.token) }
        }
        endSignIn()
    }

    func useDemo() {
        liveTask?.cancel()
        directTask?.cancel()
        UserDefaults.standard.set(true, forKey: "useDemo")
        reset(to: .demo)
        snapshot = Demo.snapshot
        prompts = Demo.prompts
    }

    func leaveDemo() {
        UserDefaults.standard.set(false, forKey: "useDemo")
        reset(to: .signedOut)
    }

    private func endSignIn(_ reason: String? = nil) {
        liveTask?.cancel()
        directTask?.cancel()
        directSessions = [:]
        Keychain.delete()
        credentials = nil
        reset(to: .signedOut)
        if let reason { say(reason) }
    }

    private func reset(to mode: Mode) {
        self.mode = mode
        snapshot = ControlProjectionSnapshot(viewRevision: 0, generatedAt: 0, machines: [])
        prompts = [:]; hidden = []; asked = [:]; promptEvents = [:]; machineFilter = nil
        link = .connecting
    }

    // MARK: Live

    private func startLive() {
        liveTask?.cancel()
        liveTask = Task { [weak self] in await self?.runLive() }
        directTask?.cancel()
        directTask = Task { [weak self] in
            while !Task.isCancelled {
                await self?.refreshDirect()
                try? await Task.sleep(for: .seconds(10))
            }
        }
    }

    // MARK: Machines the snapshot does not cover

    /// An older worker (or a control with its read model off) uploads no projection, and a
    /// bounded snapshot may leave Sessions out: ask those Machines for their Sessions, as the PWA does.
    private func refreshDirect() async {
        guard mode == .live, let credentials else { return }
        let client = ControlClient(base: credentials.base)
        let control = snapshot.controlMachineId
        for machine in snapshot.machines where machine.needsDirectSessionList && machine.registryStatus == .online {
            guard let list = try? await client.listSessions(machineId: machine.machineId, controlMachineId: control,
                                                            token: credentials.token) else { continue }
            directSessions[machine.machineId] = list.map(\.projected)
        }
        snapshot = withDirect(snapshot)
        refreshPrompts()
    }

    private func withDirect(_ snapshot: ControlProjectionSnapshot) -> ControlProjectionSnapshot {
        var merged = snapshot
        for i in merged.machines.indices where merged.machines[i].needsDirectSessionList {
            guard let list = directSessions[merged.machines[i].machineId] else { continue }
            if !merged.machines[i].projectionAvailable {
                merged.machines[i].sessions = list
            } else {
                let known = Set(merged.machines[i].sessions.map(\.id))
                merged.machines[i].sessions += list.filter { !known.contains($0.id) }
            }
        }
        return merged
    }

    /// The latest whole-Machine metrics sample, if the Machine reports one.
    func load(of machineId: String) -> ProjectedMetrics? {
        snapshot.machines.first { $0.machineId == machineId }?.metrics
            .filter { $0.scope == "MACHINE" }.max { $0.at < $1.at }
    }

    // MARK: Terminals

    /// Starts a terminal on a Machine and returns its key, so the caller can open it.
    func createTerminal(on machineId: String, cwd: String?, title: String?) async throws -> SessionKey {
        let cwd = cwd?.trimmingCharacters(in: .whitespaces).nilIfEmpty
        let title = title?.trimmingCharacters(in: .whitespaces).nilIfEmpty
        guard mode == .live, let credentials else {
            // Demo: a local stand-in that runs nothing.
            let id = (snapshot.machines.flatMap(\.sessions).map(\.id).max() ?? 0) + 1
            if let m = snapshot.machines.firstIndex(where: { $0.machineId == machineId }) {
                snapshot.machines[m].sessions.append(ProjectedSession(id: id, title: title ?? "zsh", state: .idle,
                                                                      createdAt: Demo.now, updatedAt: Demo.now))
            }
            return SessionKey(machineId: machineId, sessionId: id)
        }
        let created = try await ControlClient(base: credentials.base).createSession(
            machineId: machineId, controlMachineId: snapshot.controlMachineId, token: credentials.token, cwd: cwd, title: title)
        if let m = snapshot.machines.firstIndex(where: { $0.machineId == machineId }),
           !snapshot.machines[m].sessions.contains(where: { $0.id == created.id }) {
            snapshot.machines[m].sessions.append(created.projected)
        }
        say("Started \(title ?? "a terminal") on \(snapshot.machines.first { $0.machineId == machineId }?.displayName ?? machineId)")
        return SessionKey(machineId: machineId, sessionId: created.id)
    }

    /// Ends a terminal's process. The daemon records it; the Session then shows as finished.
    func endTerminal(_ key: SessionKey) {
        guard let row = row(key) else { return }
        guard mode == .live, let credentials else {
            update(key) { $0.state = .interrupted }
            say("Ended \(row.name)")
            return
        }
        let client = ControlClient(base: credentials.base)
        let control = snapshot.controlMachineId
        Task { [weak self] in
            do {
                try await client.kill(sessionId: key.sessionId, machineId: key.machineId, controlMachineId: control, token: credentials.token)
                self?.update(key) { $0.state = .interrupted }
                self?.say("Ended \(row.name)")
            } catch {
                self?.say("Not ended: \((error as? LocalizedError)?.errorDescription ?? "the connection failed")")
            }
        }
    }

    private func runLive() async {
        var backoff: Double = 1
        while !Task.isCancelled, mode == .live, let credentials {
            let client = ControlClient(base: credentials.base)
            do {
                if snapshot.viewRevision > 0 { link = .reconnecting("Loading") } else { link = .connecting }
                snapshot = withDirect(try await client.snapshot(token: credentials.token))
                link = .live
                backoff = 1
                refreshPrompts()
                let socket = client.liveSocket(after: snapshot.viewRevision, token: credentials.token)
                socket.resume()
                defer { socket.cancel(with: .goingAway, reason: nil) }
                while !Task.isCancelled {
                    let frame: URLSessionWebSocketTask.Message
                    do { frame = try await socket.receive() } catch {
                        if socket.closeCode.rawValue == 4001 { throw SentinalError.signedOut }
                        throw error
                    }
                    guard case let .string(text) = frame,
                          let message = try? JSONDecoder().decode(ControlProjectionMessage.self, from: Data(text.utf8)),
                          snapshot.apply(message) == .applied else { break }
                    refreshPrompts()
                }
            } catch SentinalError.signedOut {
                endSignIn("Your sign-in ended. Sign in again.")
                return
            } catch {
                if Task.isCancelled { return }
                link = .reconnecting((error as? LocalizedError)?.errorDescription ?? "Connection lost")
                try? await Task.sleep(for: .seconds(backoff))
                backoff = min(backoff * 2, 30)
            }
        }
    }

    /// Fetches the words of each open question from its own Machine, once per question.
    private func refreshPrompts() {
        guard mode == .live, let credentials else { return }
        let open = OpenQuestions.events(in: snapshot)
        for key in prompts.keys where open[key] != promptEvents[key] {
            prompts[key] = nil   // that question is over
        }
        promptEvents = promptEvents.filter { open[$0.key] == $0.value }
        let control = snapshot.controlMachineId
        for (key, eventId) in open where prompts[key] == nil && asked[key] != eventId {
            asked[key] = eventId
            let client = ControlClient(base: credentials.base)
            Task { [weak self] in
                guard let text = try? await client.prompt(machineId: key.machineId, controlMachineId: control, sessionId: key.sessionId,
                                                          eventId: eventId, token: credentials.token) else { return }
                guard let self, OpenQuestions.events(in: self.snapshot)[key] == eventId else { return }
                self.prompts[key] = text
                self.promptEvents[key] = eventId
            }
        }
    }

    // MARK: Actions

    func answer(_ key: SessionKey, with answer: Character) {
        guard let row = row(key), row.canAnswerYesNo else { return }
        switch mode {
        case .demo:
            update(key) { $0.state = .running }
            prompts[key] = nil
            say("Sent \(answer) to \(row.name)")
        case .live:
            prompts[key] = nil
            sendBytes(Array(Answers.bytes(for: answer).utf8), to: key, done: "Sent \(answer) to \(row.name)")
        case .signedOut:
            break
        }
    }

    func interrupt(_ key: SessionKey) {
        guard let row = row(key) else { return }
        switch mode {
        case .demo:
            update(key) { $0.state = .interrupted }
            prompts[key] = nil
            say("Sent ^C to \(row.name)")
        case .live:
            sendBytes(TerminalFrame.interrupt, to: key, done: "Sent ^C to \(row.name)")
        case .signedOut:
            break
        }
    }

    /// Hides a row on this iPhone. (Hiding on the Machine is a later step.)
    func hide(_ key: SessionKey) {
        hidden.insert(key)
        if let row = row(key) { say("Hid \(row.name)") }
    }

    private func sendBytes(_ bytes: [UInt8], to key: SessionKey, done: String) {
        guard let credentials else { return }
        let client = ControlClient(base: credentials.base)
        let control = snapshot.controlMachineId
        Task { [weak self] in
            do {
                try await client.send(bytes: bytes, sessionId: key.sessionId, machineId: key.machineId,
                                      controlMachineId: control, token: credentials.token)
                self?.say(done)
            } catch {
                self?.say("Not sent: \((error as? LocalizedError)?.errorDescription ?? "the connection failed")")
            }
        }
    }

    private func say(_ text: String) {
        banner = text
        feedbackTick += 1
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(2.4))
            if self?.banner == text { self?.banner = nil }
        }
    }

    private func update(_ key: SessionKey, _ change: (inout ProjectedSession) -> Void) {
        guard let m = snapshot.machines.firstIndex(where: { $0.machineId == key.machineId }),
              let s = snapshot.machines[m].sessions.firstIndex(where: { $0.id == key.sessionId }) else { return }
        change(&snapshot.machines[m].sessions[s])
    }
}

extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}
