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
    /// A one-line confirmation such as "Sent y to npm install".
    private(set) var banner: String?
    /// Counts answers and interrupts, so the view can play a haptic.
    private(set) var feedbackTick = 0
    /// The owner's signed-in apps, newest first; nil until loaded or from an older control.
    private(set) var devices: [DeviceSignIn]?
    /// A terminal a tapped notification asked to open; the root view shows it and clears this.
    var openRequest: SessionKey?
    /// Told when a sign-in ends, with the one that ended (notifications take this iPhone off the control's list).
    @ObservationIgnored var onSignedOut: ((Credentials?) -> Task<Void, Never>?)?

    private var liveTask: Task<Void, Never>?
    private var directTask: Task<Void, Never>?
    /// The control's unmerged projection snapshot, so direct session refreshes replace stale omitted rows cleanly.
    private var baseSnapshot: ControlProjectionSnapshot
    /// Sessions asked of Machines the snapshot does not cover, by Machine.
    private var directSessions: [String: [ProjectedSession]] = [:]
    private var asked: [SessionKey: UInt64] = [:]
    private var promptEvents: [SessionKey: UInt64] = [:]
    private var bannerToken = 0

    init() {
        let empty = ControlProjectionSnapshot(viewRevision: 0, generatedAt: 0, machines: [])
        #if DEBUG
        let demoRequested = ProcessInfo.processInfo.arguments.contains("--demo") || UserDefaults.standard.bool(forKey: "useDemo")
        #else
        let demoRequested = UserDefaults.standard.bool(forKey: "useDemo")
        #endif
        if demoRequested {
            mode = .demo
            baseSnapshot = Demo.snapshot
            snapshot = Demo.snapshot
            prompts = Demo.prompts
        } else if let saved = Keychain.load(), !saved.expired {
            mode = .live
            credentials = saved
            baseSnapshot = empty
            snapshot = empty
            startLive()
        } else {
            mode = .signedOut
            baseSnapshot = empty
            snapshot = empty
        }
    }

    var overview: OverviewModel {
        OverviewModel(snapshot: snapshot, prompts: prompts, hidden: hidden)
    }

    /// Every visible Session on every Machine, for the Terminals tab, Overview running list, and search.
    var allRows: [SessionRow] {
        snapshot.machines.flatMap { machine in
            machine.sessions.compactMap { session -> SessionRow? in
                let key = SessionKey(machineId: machine.machineId, sessionId: session.id)
                guard session.dismissedAt == nil, !hidden.contains(key) else { return nil }
                return OverviewModel.row(session, machine: machine, prompt: prompts[key])
            }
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

    /// Lines the Session's Machine suggests for what is typed; nil in demo, offline, or on a refusal.
    func completions(for key: SessionKey, prefix: String, includeFailed: Bool) async -> [Completion]? {
        guard mode == .live, let credentials, prefix.utf8.count <= 1_024 else { return nil }
        return try? await ControlClient(base: credentials.base).complete(
            prefix, sessionId: key.sessionId, includeFailed: includeFailed, machineId: key.machineId,
            controlMachineId: snapshot.controlMachineId, token: credentials.token)
    }

    /// A terminal for a Session: attached to its owning Machine when live, a local stand-in in demo.
    func terminalSession(for key: SessionKey) -> TerminalSession {
        guard mode == .live, let credentials else { return TerminalSession(key: key, route: nil) }
        let session = TerminalSession(key: key, route: (ControlClient(base: credentials.base), credentials.token, snapshot.controlMachineId))
        // A terminal the list already shows as ended opens on what it printed, read only.
        if let state = row(key)?.state, ![.running, .waiting, .stalled, .idle, .created].contains(state) {
            session.preferSaved = true
        }
        return session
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
        // A named device stays signed in 30 days from its last use, not 24 hours.
        let device = UIDevice.current
        let name = DeviceName.make(device.name, fallback: device.model)
        let client = ControlClient(base: base)
        let session = try await client.login(password: password, deviceName: name)
        // Which entry in the list of signed-in apps is this iPhone: the one that ends when this sign-in does.
        let list = try? await client.devices(token: session.token)
        let mine = list.flatMap { DeviceSignIn.made(by: session, in: $0) }
        let saved = Credentials(base: base, token: session.token, expiresAt: session.expiresAt, deviceId: mine?.id)
        try Keychain.save(saved)
        UserDefaults.standard.set(false, forKey: "useDemo")
        UserDefaults.standard.set(base.absoluteString, forKey: "lastControl")
        credentials = saved
        reset(to: .live)
        startLive()
    }

    /// Ends the sign-in at the control (best effort) and here.
    func signOut() {
        let ended = credentials
        // This iPhone leaves the control's notification list before its token is ended.
        let removal = endSignIn()
        if let ended {
            let client = ControlClient(base: ended.base)
            Task {
                await removal?.value
                try? await client.logout(token: ended.token)
            }
        }
    }

    func useDemo() {
        liveTask?.cancel()
        directTask?.cancel()
        directSessions = [:]
        UserDefaults.standard.set(true, forKey: "useDemo")
        reset(to: .demo)
        baseSnapshot = Demo.snapshot
        snapshot = Demo.snapshot
        prompts = Demo.prompts
    }

    func leaveDemo() {
        UserDefaults.standard.set(false, forKey: "useDemo")
        reset(to: .signedOut)
    }

    /// Keeps the saved expiry in step with the control's: using an app sign-in moves it
    /// later, and the app would otherwise sign itself out at the date it signed in with.
    /// Best effort: on failure the saved one stands and the next connection asks again.
    private func refreshExpiry(client: ControlClient, credentials: Credentials) async {
        guard let info = try? await client.sessionInfo(token: credentials.token),
              mode == .live, let current = self.credentials, current == credentials,
              info.expiresAt != current.expiresAt else { return }
        let renewed = current.until(info.expiresAt)
        try? Keychain.save(renewed)
        self.credentials = renewed
    }

    @discardableResult
    private func endSignIn(_ reason: String? = nil) -> Task<Void, Never>? {
        let removal = onSignedOut?(credentials) ?? nil
        liveTask?.cancel()
        directTask?.cancel()
        directSessions = [:]
        Keychain.delete()
        credentials = nil
        reset(to: .signedOut)
        if let reason { say(reason) }
        return removal
    }

    private func reset(to mode: Mode) {
        self.mode = mode
        let empty = ControlProjectionSnapshot(viewRevision: 0, generatedAt: 0, machines: [])
        baseSnapshot = empty
        snapshot = empty
        prompts = [:]; hidden = []; asked = [:]; promptEvents = [:]; devices = nil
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
        guard !Task.isCancelled, mode == .live, let credentials else { return }
        if credentials.expired {
            endSignIn("Your sign-in ended. Sign in again.")
            return
        }
        let client = ControlClient(base: credentials.base)
        let control = baseSnapshot.controlMachineId
        let machines = baseSnapshot.machines
        let coveredIds = Set(machines.filter(\.needsDirectSessionList).map(\.machineId))
        directSessions = directSessions.filter { coveredIds.contains($0.key) }
        for machine in machines where machine.needsDirectSessionList && machine.registryStatus == .online {
            guard !Task.isCancelled else { return }
            do {
                let list = try await client.listSessions(machineId: machine.machineId, controlMachineId: control,
                                                         token: credentials.token)
                guard !Task.isCancelled, mode == .live, self.credentials == credentials else { return }
                directSessions[machine.machineId] = list.map(\.projected)
            } catch SentinalError.signedOut {
                guard mode == .live, self.credentials == credentials else { return }
                endSignIn("Your sign-in ended. Sign in again.")
                return
            } catch {
                continue
            }
        }
        guard !Task.isCancelled, mode == .live, self.credentials == credentials else { return }
        snapshot = withDirect(baseSnapshot)
        refreshPrompts()
    }

    private func withDirect(_ source: ControlProjectionSnapshot) -> ControlProjectionSnapshot {
        var merged = source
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
        let existingIds = Set(snapshot.machines.first { $0.machineId == machineId }?.sessions.map(\.id) ?? [])
        let created: MachineSession
        do {
            created = try await ControlClient(base: credentials.base).createSession(
                machineId: machineId, controlMachineId: snapshot.controlMachineId, token: credentials.token,
                cwd: cwd, title: title, existingIds: existingIds)
        } catch SentinalError.signedOut {
            endSignIn("Your sign-in ended. Sign in again.")
            throw SentinalError.signedOut
        }
        if let m = baseSnapshot.machines.firstIndex(where: { $0.machineId == machineId }),
           !baseSnapshot.machines[m].sessions.contains(where: { $0.id == created.id }) {
            baseSnapshot.machines[m].sessions.append(created.projected)
            snapshot = withDirect(baseSnapshot)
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
                guard let self, self.mode == .live, self.credentials == credentials else { return }
                self.update(key) { $0.state = .interrupted }
                self.say("Ended \(row.name)")
            } catch SentinalError.signedOut {
                self?.endSignIn("Your sign-in ended. Sign in again.")
            } catch {
                self?.say("Not ended: \((error as? LocalizedError)?.errorDescription ?? "the connection failed")")
            }
        }
    }

    private func runLive() async {
        var backoff: Double = 1
        while !Task.isCancelled, mode == .live, let credentials {
            if credentials.expired {
                endSignIn("Your sign-in ended. Sign in again.")
                return
            }
            let client = ControlClient(base: credentials.base)
            do {
                if baseSnapshot.viewRevision > 0 { link = .reconnecting("Loading") } else { link = .connecting }
                let loaded = try await client.snapshot(token: credentials.token)
                guard !Task.isCancelled, mode == .live, self.credentials == credentials else { return }
                baseSnapshot = loaded
                snapshot = withDirect(baseSnapshot)
                link = .live
                UserDefaults.standard.set(loaded.controlMachineId, forKey: Self.controlMachineKey)
                Task { [weak self] in await self?.refreshExpiry(client: client, credentials: credentials) }
                refreshPrompts()
                let socket = client.liveSocket(after: baseSnapshot.viewRevision, token: credentials.token)
                socket.resume()
                defer { socket.cancel(with: .goingAway, reason: nil) }
                var receivedDelta = false
                while !Task.isCancelled {
                    let frame: URLSessionWebSocketTask.Message
                    do { frame = try await socket.receive() } catch {
                        if socket.closeCode.rawValue == 4001 { throw SentinalError.signedOut }
                        throw error
                    }
                    guard case let .string(text) = frame,
                          let message = try? JSONDecoder().decode(ControlProjectionMessage.self, from: Data(text.utf8)),
                          baseSnapshot.apply(message) == .applied else { break }
                    receivedDelta = true
                    backoff = 1
                    snapshot = withDirect(baseSnapshot)
                    refreshPrompts()
                }
                if !Task.isCancelled, !receivedDelta {
                    // Avoid a tight reload spin loop if the stream repeatedly sends SNAPSHOT_REQUIRED or bad frames.
                    try? await Task.sleep(for: .seconds(backoff))
                    backoff = min(backoff * 2, 30)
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
        asked = asked.filter { open[$0.key] == $0.value }
        let control = snapshot.controlMachineId
        for (key, eventId) in open where prompts[key] == nil && asked[key] != eventId {
            asked[key] = eventId
            let client = ControlClient(base: credentials.base)
            Task { [weak self] in
                do {
                    let text = try await Self.promptText(client: client, key: key, eventId: eventId, control: control,
                                                         token: credentials.token)
                    guard let self, self.mode == .live, self.credentials == credentials else { return }
                    guard let text else {
                        if self.asked[key] == eventId { self.asked[key] = nil }
                        return
                    }
                    guard OpenQuestions.events(in: self.snapshot)[key] == eventId else { return }
                    self.prompts[key] = text
                    self.promptEvents[key] = eventId
                } catch SentinalError.signedOut {
                    self?.endSignIn("Your sign-in ended. Sign in again.")
                } catch {
                    // Allow retrying on the next snapshot/delta after a transient failure.
                    if self?.asked[key] == eventId { self?.asked[key] = nil }
                }
            }
        }
    }

    /// The words of question `eventId`: one small HTTP read, or for a Machine from before
    /// that route, the WAITING Event asked over its socket.
    private nonisolated static func promptText(client: ControlClient, key: SessionKey, eventId: UInt64,
                                               control: String?, token: String) async throws -> String? {
        do {
            let current = try await client.currentPrompt(machineId: key.machineId, controlMachineId: control,
                                                         sessionId: key.sessionId, token: token)
            guard let current, current.eventId == eventId else { return nil }
            return current.prompt
        } catch SentinalError.http(404, _) {
            return try await client.prompt(machineId: key.machineId, controlMachineId: control, sessionId: key.sessionId,
                                           eventId: eventId, token: token)
        }
    }

    // MARK: Signed-in apps

    /// Loads the owner's signed-in apps (Settings).
    func loadDevices() async {
        guard mode == .live, let credentials else { return }
        do {
            let list = try await ControlClient(base: credentials.base).devices(token: credentials.token)
            guard mode == .live, self.credentials == credentials else { return }
            devices = list
        } catch SentinalError.signedOut {
            endSignIn("Your sign-in ended. Sign in again.")
        } catch {}
    }

    /// Signs one app out at the control. Signing this iPhone out returns to the connect screen.
    func signOutDevice(_ device: DeviceSignIn) async {
        guard mode == .live, let credentials else { return }
        if device.id == credentials.deviceId {
            signOut()
            return
        }
        do {
            try await ControlClient(base: credentials.base).revokeDevice(id: device.id, token: credentials.token)
            say("Signed out \(device.name)")
            await loadDevices()
        } catch SentinalError.signedOut {
            endSignIn("Your sign-in ended. Sign in again.")
        } catch {
            say("Not signed out: \((error as? LocalizedError)?.errorDescription ?? "the connection failed")")
        }
    }

    // MARK: Notifications

    private static let controlMachineKey = "control.machineId"

    /// Opens a terminal from a tapped notification.
    func requestOpen(_ key: SessionKey) {
        guard mode == .live else { return }
        openRequest = key
    }

    /// The control's own Machine id, which picks the route to a Session: from the snapshot, the
    /// last one seen, or (launched by a notification before any snapshot) a fresh snapshot.
    func controlMachineId(client: ControlClient, token: String) async throws -> String? {
        if snapshot.viewRevision > 0 { return snapshot.controlMachineId }
        if let saved = UserDefaults.standard.string(forKey: Self.controlMachineKey) { return saved }
        return try await client.snapshot(token: token).controlMachineId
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
            guard let credentials else { return }
            let previousPrompt = prompts[key]
            prompts[key] = nil
            let restore: @MainActor () -> Void = { [weak self] in
                guard let self, self.prompts[key] == nil else { return }
                self.prompts[key] = previousPrompt
            }
            // The answer names the question it answers, so a late tap can't land on a newer one.
            let eventId = OpenQuestions.events(in: snapshot)[key]
            let client = ControlClient(base: credentials.base)
            let control = snapshot.controlMachineId
            Task { [weak self] in
                do {
                    try await Self.sendAnswer(String(answer), key: key, eventId: eventId, client: client,
                                              control: control, token: credentials.token)
                    self?.say("Sent \(answer) to \(row.name)")
                } catch SentinalError.signedOut {
                    self?.endSignIn("Your sign-in ended. Sign in again.")
                } catch SentinalError.promptChanged {
                    self?.asked[key] = nil
                    self?.refreshPrompts()
                    self?.say("Not sent: the question changed. Look again.")
                } catch SentinalError.notWaiting {
                    self?.say("Not sent: \(row.name) isn't waiting any more")
                } catch {
                    restore()
                    self?.say("Not sent: \((error as? LocalizedError)?.errorDescription ?? "the connection failed")")
                }
            }
        case .signedOut:
            break
        }
    }

    /// Answers a line question: with `ANSWER_PROMPT` for the open question, or as typed
    /// bytes to a Machine from before stale-safe answers.
    nonisolated static func sendAnswer(_ text: String, key: SessionKey, eventId: UInt64?, client: ControlClient,
                                       control: String?, token: String) async throws {
        var question = eventId
        if question == nil {
            question = try? await client.currentPrompt(machineId: key.machineId, controlMachineId: control,
                                                       sessionId: key.sessionId, token: token)?.eventId
        }
        if let question {
            do {
                try await client.answer(text, eventId: question, sessionId: key.sessionId, machineId: key.machineId,
                                        controlMachineId: control, token: token)
                return
            } catch is AnswerUnsupported {}
        }
        try await client.send(bytes: Array(Answers.bytes(for: Character(text)).utf8), sessionId: key.sessionId,
                              machineId: key.machineId, controlMachineId: control, token: token)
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

    /// Hides a row. A finished terminal is hidden on its Machine, so the web app hides it too and it stays
    /// searchable; a live one (or one an older Machine will not hide) only on this iPhone, until the app restarts.
    func hide(_ key: SessionKey) {
        guard let row = row(key) else { return }
        guard mode == .live, let credentials, !TerminalsView.live(row.state) else {
            if mode == .demo, !TerminalsView.live(row.state) { update(key) { $0.dismissedAt = Self.nowMs } } else { hidden.insert(key) }
            say("Hid \(row.name)")
            return
        }
        hidden.insert(key)
        let client = ControlClient(base: credentials.base)
        let control = snapshot.controlMachineId
        Task { [weak self] in
            do {
                try await client.setHidden(true, sessionId: key.sessionId, machineId: key.machineId, controlMachineId: control, token: credentials.token)
                guard let self, self.mode == .live, self.credentials == credentials else { return }
                self.update(key) { $0.dismissedAt = Self.nowMs }
                self.hidden.remove(key)
                self.say("Hid \(row.name)")
            } catch SentinalError.signedOut {
                self?.endSignIn("Your sign-in ended. Sign in again.")
            } catch {
                self?.say("Hid \(row.name) on this iPhone only")
            }
        }
    }

    /// Terminals hidden on their Machines, newest first: still searchable, and can be shown again.
    var hiddenRows: [SessionRow] {
        snapshot.machines.flatMap { machine in
            machine.sessions.filter { $0.dismissedAt != nil }.map { OverviewModel.row($0, machine: machine, prompt: nil) }
        }
        .sorted { $0.startedAt > $1.startedAt }
    }

    /// Shows a hidden terminal again in every list.
    func restore(_ key: SessionKey) {
        guard let row = row(key) else { return }
        guard mode == .live, let credentials else {
            update(key) { $0.dismissedAt = nil }
            say("Restored \(row.name)")
            return
        }
        let client = ControlClient(base: credentials.base)
        let control = snapshot.controlMachineId
        Task { [weak self] in
            do {
                try await client.setHidden(false, sessionId: key.sessionId, machineId: key.machineId, controlMachineId: control, token: credentials.token)
                guard let self, self.mode == .live, self.credentials == credentials else { return }
                self.update(key) { $0.dismissedAt = nil }
                self.say("Restored \(row.name)")
            } catch SentinalError.signedOut {
                self?.endSignIn("Your sign-in ended. Sign in again.")
            } catch {
                self?.say("Not restored: \((error as? LocalizedError)?.errorDescription ?? "the connection failed")")
            }
        }
    }

    /// History: recent Commands on every Machine when `query` is empty, else ranked hits for it.
    /// Machines ask in parallel; one that is offline or too old is named, not fatal.
    func history(query: String, filter: HistoryFilter) async -> HistoryResults {
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        switch mode {
        case .signedOut:
            return HistoryResults(items: [], unavailable: [])
        case .demo:
            let rows = allRows.filter { term.isEmpty || $0.name.localizedCaseInsensitiveContains(term) || ($0.command ?? "").localizedCaseInsensitiveContains(term) }
            let items = rows.map { row in
                HistoryItem(machineId: row.key.machineId, kind: row.command == nil ? .terminal : .command,
                            title: row.command ?? row.name, detail: row.name, sessionId: row.key.sessionId, at: row.startedAt,
                            result: row.state == .failed ? .failed(row.exitCode ?? 1) : TerminalsView.live(row.state) ? .running : .ok)
            }
            return HistoryResults(items: items.filter(filter.keeps), unavailable: [])
        case .live:
            break
        }
        guard let credentials else { return HistoryResults(items: [], unavailable: []) }
        let client = ControlClient(base: credentials.base)
        let control = snapshot.controlMachineId
        let machines = snapshot.machines.filter(OverviewView.online)
        let offline = snapshot.machines.filter { !OverviewView.online($0) }.map(\.displayName)
        let token = credentials.token
        let answers = await withTaskGroup(of: (String, [HistoryItem]?).self) { group in
            for machine in machines {
                group.addTask {
                    let id = machine.machineId
                    do {
                        let items = term.isEmpty
                            ? try await client.recentCommands(machineId: id, controlMachineId: control, token: token)
                            : try await client.search(term, filter: filter, machineId: id, controlMachineId: control, token: token)
                        return (machine.displayName, items)
                    } catch {
                        return (machine.displayName, nil)
                    }
                }
            }
            var all: [(String, [HistoryItem]?)] = []
            for await answer in group { all.append(answer) }
            return all
        }
        let lists = answers.compactMap(\.1)
        let items = term.isEmpty ? HistoryResults.recent(lists).filter(filter.keeps) : HistoryResults.ranked(lists)
        return HistoryResults(items: items, unavailable: (offline + answers.filter { $0.1 == nil }.map(\.0)).sorted())
    }

    static var nowMs: Timestamp { Timestamp(Date().timeIntervalSince1970 * 1000) }

    private func sendBytes(_ bytes: [UInt8], to key: SessionKey, done: String, onFailure: (@MainActor () -> Void)? = nil) {
        guard let credentials else { return }
        let client = ControlClient(base: credentials.base)
        let control = snapshot.controlMachineId
        Task { [weak self] in
            do {
                try await client.send(bytes: bytes, sessionId: key.sessionId, machineId: key.machineId,
                                      controlMachineId: control, token: credentials.token)
                self?.say(done)
            } catch SentinalError.signedOut {
                self?.endSignIn("Your sign-in ended. Sign in again.")
            } catch {
                onFailure?()
                self?.say("Not sent: \((error as? LocalizedError)?.errorDescription ?? "the connection failed")")
            }
        }
    }

    private func say(_ text: String) {
        bannerToken += 1
        let token = bannerToken
        banner = text
        feedbackTick += 1
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(2.4))
            if self?.bannerToken == token { self?.banner = nil }
        }
    }

    private func update(_ key: SessionKey, _ change: (inout ProjectedSession) -> Void) {
        if let m = baseSnapshot.machines.firstIndex(where: { $0.machineId == key.machineId }),
           let s = baseSnapshot.machines[m].sessions.firstIndex(where: { $0.id == key.sessionId }) {
            change(&baseSnapshot.machines[m].sessions[s])
        }
        guard let m = snapshot.machines.firstIndex(where: { $0.machineId == key.machineId }),
              let s = snapshot.machines[m].sessions.firstIndex(where: { $0.id == key.sessionId }) else { return }
        change(&snapshot.machines[m].sessions[s])
    }
}

extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}
