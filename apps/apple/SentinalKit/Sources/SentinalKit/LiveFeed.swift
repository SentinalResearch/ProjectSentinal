import Foundation

/// Something that fills a `SessionStore`: the daemon (`LiveFeed`) or sample
/// data (`MockFeed`).
@MainActor
public protocol SessionFeed: AnyObject {
    func start()
    func stop()
    /// Sends one request and returns the message that answers it
    /// (`ClientRequest.isAnswered(by:)`); an `ERROR` reply throws.
    func request(_ request: ClientRequest) async throws -> DaemonMessage
}

/// Why a request got no answer.
public struct FeedError: Error, Sendable, LocalizedError, Equatable {
    public var message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

/// The daemon's WebSocket (`/api/v1/ws`), kept open: it asks for the
/// Session list and recent Events on every connect, folds every frame into
/// the store, and reconnects with backoff when the connection drops.
@MainActor
public final class LiveFeed: SessionFeed {
    private let credential: DaemonCredential
    private let store: SessionStore
    private let urlSession: URLSession
    private var task: URLSessionWebSocketTask?
    private var loop: Task<Void, Never>?
    private var pending: [(id: Int, request: ClientRequest, reply: CheckedContinuation<DaemonMessage, Error>)] = []
    private var nextPending = 0
    /// Called when the daemon rejects the token, so the app can sign out.
    public var onUnauthorized: (() -> Void)?

    public init(credential: DaemonCredential, store: SessionStore, urlSession: URLSession = .shared) {
        self.credential = credential
        self.store = store
        self.urlSession = urlSession
    }

    public func start() {
        guard loop == nil else { return }
        loop = Task { [weak self] in await self?.run() }
    }

    public func request(_ request: ClientRequest) async throws -> DaemonMessage {
        guard let task, store.connection == .connected else {
            throw FeedError("Not connected to the daemon.")
        }
        nextPending += 1
        let id = nextPending
        let frame = try request.frame()
        let reply: DaemonMessage = try await withCheckedThrowingContinuation { continuation in
            pending.append((id, request, continuation))
            task.send(.string(frame)) { [weak self] error in
                guard let error else { return }
                Task { @MainActor in self?.finish(id, with: .failure(error)) }
            }
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .seconds(15))
                self?.finish(id, with: .failure(FeedError("The daemon did not answer in time.")))
            }
        }
        if case .error(let message) = reply { throw FeedError(message) }
        return reply
    }

    private func finish(_ id: Int, with result: Result<DaemonMessage, Error>) {
        guard let index = pending.firstIndex(where: { $0.id == id }) else { return }
        let entry = pending.remove(at: index)
        entry.reply.resume(with: result)
    }

    /// Hands a frame to the oldest request it answers.
    private func answer(_ message: DaemonMessage) {
        if let entry = pending.first(where: { $0.request.isAnswered(by: message) }) {
            finish(entry.id, with: .success(message))
        }
    }

    private func failPending(_ reason: String) {
        for entry in pending { entry.reply.resume(throwing: FeedError(reason)) }
        pending = []
    }

    public func stop() {
        failPending("Signed out.")
        loop?.cancel()
        loop = nil
        task?.cancel(with: .goingAway, reason: nil)
        task = nil
        store.connection = .idle
    }

    private func run() async {
        var delay = 1
        while !Task.isCancelled {
            store.connection = .connecting
            do {
                // A plain request first: a WebSocket refusal says nothing
                // about why, but this tells an expired token from a dead daemon.
                try await DaemonAuth.check(credential, session: urlSession)
                try await connectOnce { delay = 1 }
            } catch let error as AuthError where error.unauthorized {
                store.connection = .failed(error.message)
                onUnauthorized?()
                return
            } catch {
                if Task.isCancelled { return }
                let reason = (error as? AuthError)?.message ?? error.localizedDescription
                store.connection = .reconnecting(retryIn: delay, reason: reason)
            }
            try? await Task.sleep(for: .seconds(delay))
            delay = min(delay * 2, 30)
        }
    }

    private func connectOnce(onOpen: () -> Void) async throws {
        var request = URLRequest(url: credential.webSocketURL)
        request.setValue("Bearer \(credential.token)", forHTTPHeaderField: "Authorization")
        let socket = urlSession.webSocketTask(with: request)
        task = socket
        socket.resume()
        defer {
            socket.cancel(with: .goingAway, reason: nil)
            failPending("The connection to the daemon dropped.")
        }
        for request in [ClientRequest.getMachine, .listSessions, .getEvents(limit: 500)] {
            try await socket.send(.string(try request.frame()))
        }
        var opened = false
        while !Task.isCancelled {
            let frame = try await socket.receive()
            if !opened {
                opened = true
                store.connection = .connected
                onOpen()
            }
            let data: Data
            switch frame {
            case .string(let text): data = Data(text.utf8)
            case .data(let bytes): data = bytes
            @unknown default: continue
            }
            // One frame the app does not understand must not end the connection.
            if let message = try? DaemonMessage.decodeFrame(data) {
                store.apply(message)
                answer(message)
            }
        }
    }
}
