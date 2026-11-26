import Foundation

/// Something that fills a `SessionStore`: the daemon (`LiveFeed`) or sample
/// data (`MockFeed`).
@MainActor
public protocol SessionFeed: AnyObject {
    func start()
    func stop()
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

    public func stop() {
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
        defer { socket.cancel(with: .goingAway, reason: nil) }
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
            }
        }
    }
}
