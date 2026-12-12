// Talking to the control over its Tailnet HTTPS origin, the way `sentinal login`
// does: the owner password once for a bearer token, then the bearer on every
// request and WebSocket. No Origin header, no cookie, never a query token.

import Foundation

/// `POST /api/v1/auth/login`.
public struct AuthLoginRequest: Encodable, Sendable {
    public let password: String
    public init(password: String) { self.password = password }
}

/// The owner sign-in the control issued: a bearer token and when it ends.
public struct AuthSession: Codable, Sendable, Equatable {
    public let token: String
    public let expiresAt: Timestamp

    enum CodingKeys: String, CodingKey { case token; case expiresAt = "expires_at" }

    public init(token: String, expiresAt: Timestamp) { self.token = token; self.expiresAt = expiresAt }
}

/// Why a sign-in was refused.
public struct AuthFailure: Decodable, Sendable, Equatable {
    public let code: String
    public let message: String
    public let attemptsRemaining: Int?
    public let retryAt: Timestamp?

    enum CodingKeys: String, CodingKey {
        case code, message
        case attemptsRemaining = "attempts_remaining", retryAt = "retry_at"
    }

    var error: SentinalError {
        code == "LOCKED" ? .locked(until: retryAt) : .wrongPassword(attemptsRemaining: attemptsRemaining)
    }
}

/// `GET /api/v1/auth/status`.
public struct AuthStatus: Decodable, Sendable, Equatable {
    public let setupRequired: Bool
    enum CodingKeys: String, CodingKey { case setupRequired = "setup_required" }
}

/// Checks a control address: HTTPS on a `*.ts.net` name or a Tailscale address,
/// as the CLI's discovery requires. Loopback is allowed only when asked (debug builds).
public enum ControlAddress {
    public static func parse(_ text: String, allowLoopback: Bool = false) throws -> URL {
        var raw = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if !raw.contains("://") { raw = "https://" + raw }
        guard var parts = URLComponents(string: raw), let host = parts.host?.lowercased(), !host.isEmpty else {
            throw SentinalError.badControlURL(text, reason: "it has no host name")
        }
        guard parts.user == nil, parts.password == nil else {
            throw SentinalError.badControlURL(text, reason: "it must not carry a user name or password")
        }
        let loopback = host == "localhost" || host == "127.0.0.1" || host == "::1"
        if loopback {
            guard allowLoopback else { throw SentinalError.badControlURL(text, reason: "this Mac's own address works only in a debug build") }
        } else {
            guard parts.scheme == "https" else { throw SentinalError.badControlURL(text, reason: "it must use https") }
            guard host.hasSuffix(".ts.net") || isTailscaleIPv4(host) else {
                throw SentinalError.badControlURL(text, reason: "it must be a *.ts.net name or a 100.64.0.0/10 address")
            }
        }
        parts.path = ""; parts.query = nil; parts.fragment = nil
        guard let url = parts.url else { throw SentinalError.badControlURL(text, reason: "it is malformed") }
        return url
    }

    static func isTailscaleIPv4(_ host: String) -> Bool {
        let octets = host.split(separator: ".").compactMap { UInt8($0) }
        return octets.count == 4 && host.split(separator: ".").count == 4 && octets[0] == 100 && (64...127).contains(octets[1])
    }
}

/// HTTP and WebSocket calls to one control.
public struct ControlClient: Sendable {
    public let base: URL
    public let session: URLSession

    public init(base: URL, session: URLSession = .shared) {
        self.base = base
        self.session = session
    }

    /// Signs in with the owner password. The password is sent once, in the body, over HTTPS.
    public func login(password: String) async throws -> AuthSession {
        var request = URLRequest(url: base.appending(path: "api/v1/auth/login"))
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(AuthLoginRequest(password: password))
        let (data, response) = try await send(request)
        if response.statusCode == 200 { return try JSONDecoder().decode(AuthSession.self, from: data) }
        if let failure = try? JSONDecoder().decode(AuthFailure.self, from: data) { throw failure.error }
        throw SentinalError.http(response.statusCode, path: "/api/v1/auth/login")
    }

    /// Ends this sign-in at the control.
    public func logout(token: String) async throws {
        var request = authorized("api/v1/auth/logout", token: token)
        request.httpMethod = "POST"
        _ = try await send(request)
    }

    /// The bounded dashboard snapshot.
    public func snapshot(token: String) async throws -> ControlProjectionSnapshot {
        var request = authorized("api/v1/control/snapshot", token: token)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        let (data, response) = try await send(request)
        switch response.statusCode {
        case 200: return try JSONDecoder().decode(ControlProjectionSnapshot.self, from: data)
        case 401: throw SentinalError.signedOut
        default: throw SentinalError.http(response.statusCode, path: "/api/v1/control/snapshot")
        }
    }

    /// The live stream after a snapshot revision.
    public func liveSocket(after revision: UInt64, token: String) -> URLSessionWebSocketTask {
        var url = webSocketBase.appending(path: "api/v1/control/live")
        url.append(queryItems: [URLQueryItem(name: "after", value: String(revision))])
        var request = URLRequest(url: url)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        return session.webSocketTask(with: request)
    }

    /// The Session socket for a Machine: the control's own, or a worker's through the control.
    public func sessionSocket(machineId: String, controlMachineId: String?, token: String) -> URLSessionWebSocketTask {
        let path = machineId == controlMachineId ? "api/v1/ws" : "api/v1/machines/\(machineId)/ws"
        var request = URLRequest(url: webSocketBase.appending(path: path))
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        return session.webSocketTask(with: request)
    }

    var webSocketBase: URL {
        var parts = URLComponents(url: base, resolvingAgainstBaseURL: false)!
        parts.scheme = parts.scheme == "https" ? "wss" : "ws"
        return parts.url!
    }

    func authorized(_ path: String, token: String) -> URLRequest {
        var request = URLRequest(url: base.appending(path: path))
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        return request
    }

    func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) {
        do {
            let (data, response) = try await session.data(for: request)
            guard let http = response as? HTTPURLResponse else { throw SentinalError.unreachable(base.host() ?? base.absoluteString) }
            return (data, http)
        } catch let error as URLError {
            _ = error
            throw SentinalError.unreachable(base.host() ?? base.absoluteString)
        }
    }
}

extension ControlClient {
    /// Asks the owning Machine for one WAITING Event and returns its prompt text.
    /// The text travels only in this reply to the owner; the control never stores it.
    public func prompt(machineId: String, controlMachineId: String?, sessionId: UInt64, eventId: UInt64,
                       token: String, timeout: Duration = .seconds(6)) async throws -> String? {
        let socket = sessionSocket(machineId: machineId, controlMachineId: controlMachineId, token: token)
        socket.resume()
        defer { socket.cancel(with: .normalClosure, reason: nil) }
        try await socket.send(.string(ClientRequest.getEvents(sessionId: sessionId, after: eventId - 1, limit: 1).envelope()))
        return try await withThrowingTaskGroup(of: String?.self) { group in
            group.addTask {
                while true {
                    guard case let .string(text) = try await socket.receive() else { continue }
                    switch try DaemonMessage.decode(text) {
                    case let .events(events):
                        if let event = events.first(where: { $0.id == eventId }) { return event.prompt }
                    case let .error(message):
                        throw SentinalError.unreachable(message)
                    default:
                        continue
                    }
                }
            }
            group.addTask {
                try await Task.sleep(for: timeout)
                return nil
            }
            let first = try await group.next() ?? nil
            group.cancelAll()
            return first
        }
    }

    /// Sends terminal bytes to a Session (an answer, or ^C). The daemon audit-logs them before the PTY sees them.
    public func send(bytes: [UInt8], sessionId: UInt64, machineId: String, controlMachineId: String?, token: String) async throws {
        let socket = sessionSocket(machineId: machineId, controlMachineId: controlMachineId, token: token)
        socket.resume()
        try await socket.send(.data(TerminalFrame.encode(sessionId: sessionId, bytes: bytes)))
        socket.cancel(with: .normalClosure, reason: nil)
    }
}

extension ControlClient {
    /// The Commands the daemon recorded for a Session, oldest first.
    public func history(machineId: String, controlMachineId: String?, sessionId: UInt64,
                        token: String, limit: UInt32 = 200, timeout: Duration = .seconds(8)) async throws -> [RecordedCommand] {
        let socket = sessionSocket(machineId: machineId, controlMachineId: controlMachineId, token: token)
        socket.resume()
        defer { socket.cancel(with: .normalClosure, reason: nil) }
        try await socket.send(.string(ClientRequest.getHistory(sessionId: sessionId, limit: limit).envelope()))
        return try await withThrowingTaskGroup(of: [RecordedCommand]?.self) { group in
            group.addTask {
                while true {
                    guard case let .string(text) = try await socket.receive() else { continue }
                    switch try DaemonMessage.decode(text) {
                    case let .history(commands):
                        return commands.filter { $0.sessionId == sessionId }.sorted { $0.startedAt < $1.startedAt }
                    case let .error(message):
                        throw SentinalError.unreachable(message)
                    default:
                        continue
                    }
                }
            }
            group.addTask {
                try await Task.sleep(for: timeout)
                return nil
            }
            let first = try await group.next() ?? nil
            group.cancelAll()
            guard let first else { throw SentinalError.unreachable("the Machine did not answer in time") }
            return first
        }
    }

    /// One page of a Session's saved output: the bytes, where the next page starts, and whether this is the end.
    public func output(machineId: String, controlMachineId: String?, sessionId: UInt64, offset: UInt64,
                       limit: Int = 1024 * 1024, token: String) async throws -> (bytes: Data, next: UInt64, complete: Bool) {
        let prefix = machineId == controlMachineId ? "api/v1" : "api/v1/machines/\(machineId)"
        var url = base.appending(path: "\(prefix)/sessions/\(sessionId)/output")
        url.append(queryItems: [URLQueryItem(name: "offset", value: String(offset)), URLQueryItem(name: "limit", value: String(limit))])
        var request = URLRequest(url: url)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let (data, response) = try await send(request)
        switch response.statusCode {
        case 200:
            let next = response.value(forHTTPHeaderField: "x-sentinal-output-next-offset").flatMap(UInt64.init) ?? offset + UInt64(data.count)
            let complete = response.value(forHTTPHeaderField: "x-sentinal-output-complete") == "true"
            return (data, next, complete)
        case 401: throw SentinalError.signedOut
        default: throw SentinalError.http(response.statusCode, path: "/\(prefix)/sessions/\(sessionId)/output")
        }
    }
}

extension ControlClient {
    /// Sends one request on a Machine's Session socket and waits for the first reply `pick` accepts.
    func request<T: Sendable>(_ request: ClientRequest, machineId: String, controlMachineId: String?, token: String,
                              timeout: Duration = .seconds(8),
                              pick: @escaping @Sendable (DaemonMessage) -> T?) async throws -> T {
        let socket = sessionSocket(machineId: machineId, controlMachineId: controlMachineId, token: token)
        socket.resume()
        defer { socket.cancel(with: .normalClosure, reason: nil) }
        try await socket.send(.string(request.envelope()))
        return try await withThrowingTaskGroup(of: T?.self) { group in
            group.addTask {
                while true {
                    guard case let .string(text) = try await socket.receive() else { continue }
                    let message = try DaemonMessage.decode(text)
                    if let value = pick(message) { return value }
                    if case let .error(reason) = message { throw SentinalError.refused(reason) }
                }
            }
            group.addTask {
                try await Task.sleep(for: timeout)
                return nil
            }
            let first = try await group.next() ?? nil
            group.cancelAll()
            guard let first else { throw SentinalError.unreachable("the Machine did not answer in time") }
            return first
        }
    }

    /// Every Session on a Machine, asked of the Machine itself (for one the snapshot does not cover).
    public func listSessions(machineId: String, controlMachineId: String?, token: String) async throws -> [MachineSession] {
        try await request(.listSessions, machineId: machineId, controlMachineId: controlMachineId, token: token) { message in
            if case let .sessions(sessions) = message { return sessions.filter { $0.machineId == machineId } }
            return nil
        }
    }

    /// Starts a terminal (the owner's shell) on a Machine and returns it.
    public func createSession(machineId: String, controlMachineId: String?, token: String,
                              cwd: String?, title: String?, cols: UInt16 = 80, rows: UInt16 = 24) async throws -> MachineSession {
        try await request(.createSession(cwd: cwd, title: title, cols: cols, rows: rows),
                          machineId: machineId, controlMachineId: controlMachineId, token: token) { message in
            if case let .sessionUpdated(session) = message, session.origin == "UI", session.machineId == machineId,
               session.title == title || title == nil { return session }
            return nil
        }
    }

    /// Ends a Session's process.
    public func kill(sessionId: UInt64, machineId: String, controlMachineId: String?, token: String) async throws {
        _ = try await request(.kill(sessionId: sessionId), machineId: machineId, controlMachineId: controlMachineId, token: token) { message in
            if case let .sessionUpdated(session) = message, session.id == sessionId { return true }
            return nil
        }
    }
}
