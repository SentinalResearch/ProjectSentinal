// Talking to the control over its Tailnet HTTPS origin, the way `sentinal login`
// does: the owner password once for a bearer token, then the bearer on every
// request and WebSocket. No Origin header, no cookie, never a query token.

import Foundation

/// `POST /api/v1/auth/login`. With a device name the control signs the app in as a
/// device: 30 days from its last use instead of a browser's 24 hours. A control from
/// before device sign-ins ignores the name and signs it in as a browser.
public struct AuthLoginRequest: Encodable, Sendable {
    public let password: String
    public let deviceName: String?

    enum CodingKeys: String, CodingKey { case password; case deviceName = "device_name" }

    public init(password: String, deviceName: String? = nil) {
        self.password = password
        self.deviceName = deviceName
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(password, forKey: .password)
        try container.encodeIfPresent(deviceName, forKey: .deviceName)
    }
}

/// The name a device signs in under, made to pass the control's check (1–64
/// characters, no control characters) so a sign-in never fails on it.
public enum DeviceName {
    public static let maxCharacters = 64

    public static func make(_ raw: String, fallback: String = "iPhone") -> String {
        let scalars = raw.unicodeScalars.filter { $0.properties.generalCategory != .control }
        var name = String(String.UnicodeScalarView(scalars)).trimmingCharacters(in: .whitespacesAndNewlines)
        // The control counts Unicode scalars, as Rust's `chars()` does.
        if name.unicodeScalars.count > maxCharacters {
            name = String(String.UnicodeScalarView(name.unicodeScalars.prefix(maxCharacters)))
                .trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return name.isEmpty ? fallback : name
    }
}

/// `GET /api/v1/auth/session`: when this sign-in ends. A device sign-in moves
/// later as it is used, so the app asks rather than trusting the expiry it signed in with.
public struct AuthSessionInfo: Decodable, Sendable, Equatable {
    public let expiresAt: Timestamp
    enum CodingKeys: String, CodingKey { case expiresAt = "expires_at" }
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
        switch code {
        case "LOCKED": .locked(until: retryAt)
        case "INVALID_PASSWORD", "": .wrongPassword(attemptsRemaining: attemptsRemaining)
        default: .refused(message.isEmpty ? code : message)
        }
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
        let scheme = parts.scheme?.lowercased()
        let loopback = host == "localhost" || host == "127.0.0.1" || host == "::1"
        if loopback {
            guard allowLoopback else { throw SentinalError.badControlURL(text, reason: "this Mac's own address works only in a debug build") }
            guard scheme == "http" || scheme == "https" else {
                throw SentinalError.badControlURL(text, reason: "it must use http or https")
            }
        } else {
            guard scheme == "https" else { throw SentinalError.badControlURL(text, reason: "it must use https") }
            let isTailnetHost = host.hasSuffix(".ts.net") && host.count > ".ts.net".count && !host.hasPrefix(".")
            guard isTailnetHost || isTailscaleIPv4(host) else {
                throw SentinalError.badControlURL(text, reason: "it must be a *.ts.net name or a 100.64.0.0/10 address")
            }
        }
        parts.scheme = scheme
        parts.path = ""; parts.query = nil; parts.fragment = nil
        guard let url = parts.url else { throw SentinalError.badControlURL(text, reason: "it is malformed") }
        return url
    }

    static func isTailscaleIPv4(_ host: String) -> Bool {
        let octets = host.split(separator: ".").compactMap { UInt8($0) }
        return octets.count == 4 && host.split(separator: ".").count == 4 && octets[0] == 100 && (64...127).contains(octets[1])
    }
}

/// Refuses HTTP redirects so bearer tokens and requests never follow untrusted redirects.
private final class NoRedirectDelegate: NSObject, URLSessionTaskDelegate, Sendable {
    static let shared = NoRedirectDelegate()

    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

/// HTTP and WebSocket calls to one control.
public struct ControlClient: Sendable {
    /// Ephemeral session: no cookies, no disk/memory cache, and no automatic HTTP redirects.
    public static let defaultSession: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.httpShouldSetCookies = false
        config.httpCookieAcceptPolicy = .never
        config.urlCache = nil
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        return URLSession(configuration: config, delegate: NoRedirectDelegate.shared, delegateQueue: nil)
    }()

    public let base: URL
    public let session: URLSession

    public init(base: URL, session: URLSession = ControlClient.defaultSession) {
        self.base = base
        self.session = session
    }

    /// Signs in with the owner password. The password is sent once, in the body, over HTTPS.
    public func login(password: String, deviceName: String? = nil) async throws -> AuthSession {
        var request = URLRequest(url: base.appending(path: "api/v1/auth/login"))
        request.httpMethod = "POST"
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(AuthLoginRequest(password: password, deviceName: deviceName))
        let (data, response) = try await send(request)
        if response.statusCode == 200 { return try JSONDecoder().decode(AuthSession.self, from: data) }
        if let failure = try? JSONDecoder().decode(AuthFailure.self, from: data) { throw failure.error }
        throw SentinalError.http(response.statusCode, path: "/api/v1/auth/login")
    }

    /// When this sign-in ends now. Asking counts as using it.
    public func sessionInfo(token: String) async throws -> AuthSessionInfo {
        var request = authorized("api/v1/auth/session", token: token)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        let (data, response) = try await send(request)
        switch response.statusCode {
        case 200: return try JSONDecoder().decode(AuthSessionInfo.self, from: data)
        case 401: throw SentinalError.signedOut
        default: throw SentinalError.http(response.statusCode, path: "/api/v1/auth/session")
        }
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
        let url = machineURL(base: webSocketBase, machineId: machineId, controlMachineId: controlMachineId)
            .appending(component: "ws")
        var request = URLRequest(url: url)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        return session.webSocketTask(with: request)
    }

    /// Builds `/api/v1` for the control or `/api/v1/machines/<safe-segment>` for a worker without allowing traversal.
    func machineURL(base root: URL, machineId: String, controlMachineId: String?) -> URL {
        let v1 = root.appending(component: "api").appending(component: "v1")
        if machineId == controlMachineId { return v1 }
        let safeSegment = Self.safePathSegment(machineId)
        return v1.appending(component: "machines").appending(component: safeSegment)
    }

    static func safePathSegment(_ raw: String) -> String {
        guard !raw.isEmpty, raw != ".", raw != "..", !raw.contains("/"), !raw.contains("\\") else {
            return "_"
        }
        return raw
    }

    var webSocketBase: URL {
        guard var parts = URLComponents(url: base, resolvingAgainstBaseURL: false) else { return base }
        parts.scheme = parts.scheme?.lowercased() == "https" ? "wss" : "ws"
        return parts.url ?? base
    }

    func authorized(_ path: String, token: String) -> URLRequest {
        var request = URLRequest(url: base.appending(path: path))
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        return request
    }

    func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) {
        do {
            let (data, response) = try await session.data(for: request)
            guard let http = response as? HTTPURLResponse else { throw SentinalError.unreachable(base.host() ?? base.absoluteString) }
            return (data, http)
        } catch let error as URLError {
            if error.code == .cancelled { throw CancellationError() }
            if Self.isTLSError(error.code) {
                throw SentinalError.tlsFailed(base.host() ?? base.absoluteString)
            }
            throw SentinalError.unreachable(base.host() ?? base.absoluteString)
        }
    }

    private static func isTLSError(_ code: URLError.Code) -> Bool {
        switch code {
        case .secureConnectionFailed, .serverCertificateHasBadDate, .serverCertificateUntrusted,
             .serverCertificateHasUnknownRoot, .serverCertificateNotYetValid, .clientCertificateRejected,
             .clientCertificateRequired:
            return true
        default:
            return false
        }
    }
}

extension ControlClient {
    /// Asks the owning Machine for one WAITING Event and returns its prompt text.
    /// The text travels only in this reply to the owner; the control never stores it.
    public func prompt(machineId: String, controlMachineId: String?, sessionId: UInt64, eventId: UInt64,
                       token: String, timeout: Duration = .seconds(6)) async throws -> String? {
        let after = eventId > 0 ? eventId - 1 : 0
        return try await requestOptional(.getEvents(sessionId: sessionId, after: after, limit: 1),
                                         machineId: machineId, controlMachineId: controlMachineId,
                                         token: token, timeout: timeout) { message in
            if case let .events(events) = message, let event = events.first(where: { $0.id == eventId }) {
                return event.prompt
            }
            return nil
        }
    }

    /// Sends terminal bytes to a Session (an answer, or ^C). The daemon audit-logs them before the PTY sees them.
    public func send(bytes: [UInt8], sessionId: UInt64, machineId: String, controlMachineId: String?, token: String) async throws {
        let socket = sessionSocket(machineId: machineId, controlMachineId: controlMachineId, token: token)
        socket.resume()
        defer { socket.cancel(with: .normalClosure, reason: nil) }
        do {
            try await socket.send(.data(TerminalFrame.encode(sessionId: sessionId, bytes: bytes)))
        } catch {
            if socket.closeCode.rawValue == 4001 { throw SentinalError.signedOut }
            throw error
        }
        // Briefly watch for an immediate daemon error or 4001 auth close before tearing down the socket.
        try await withThrowingTaskGroup(of: Void.self) { group in
            group.addTask {
                while !Task.isCancelled {
                    let frame: URLSessionWebSocketTask.Message
                    do {
                        frame = try await socket.receive()
                    } catch {
                        if socket.closeCode.rawValue == 4001 { throw SentinalError.signedOut }
                        return
                    }
                    if case let .string(text) = frame,
                       case let .error(reason, _) = try? DaemonMessage.decode(text) {
                        throw SentinalError.refused(reason)
                    }
                }
            }
            group.addTask {
                try await Task.sleep(for: .milliseconds(150))
            }
            do {
                try await group.next()
                socket.cancel(with: .normalClosure, reason: nil)
                group.cancelAll()
            } catch {
                socket.cancel(with: .normalClosure, reason: nil)
                group.cancelAll()
                throw error
            }
        }
    }
}

extension ControlClient {
    /// The Commands the daemon recorded for a Session, oldest first.
    public func history(machineId: String, controlMachineId: String?, sessionId: UInt64,
                        token: String, limit: UInt32 = 200, timeout: Duration = .seconds(8)) async throws -> [RecordedCommand] {
        try await request(.getHistory(sessionId: sessionId, limit: limit),
                          machineId: machineId, controlMachineId: controlMachineId,
                          token: token, timeout: timeout) { message in
            if case let .history(commands) = message {
                return commands.filter { $0.sessionId == sessionId }.sorted { $0.startedAt < $1.startedAt }
            }
            return nil
        }
    }

    /// One page of a Session's saved output: the bytes, where the next page starts, whether this is
    /// the end, and the terminal sizes the page was drawn at (none for output saved before sizes were).
    public func output(machineId: String, controlMachineId: String?, sessionId: UInt64, offset: UInt64,
                       limit: Int = 1024 * 1024, token: String) async throws -> (bytes: Data, next: UInt64, complete: Bool, sizes: [OutputSize]) {
        var url = machineURL(base: base, machineId: machineId, controlMachineId: controlMachineId)
            .appending(component: "sessions")
            .appending(component: String(sessionId))
            .appending(component: "output")
        url.append(queryItems: [URLQueryItem(name: "offset", value: String(offset)), URLQueryItem(name: "limit", value: String(limit))])
        var request = URLRequest(url: url)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let (data, response) = try await send(request)
        switch response.statusCode {
        case 200:
            let next = response.value(forHTTPHeaderField: "x-sentinal-output-next-offset").flatMap(UInt64.init) ?? offset + UInt64(data.count)
            let complete = response.value(forHTTPHeaderField: "x-sentinal-output-complete") == "true"
            let sizes = OutputSize.parse(response.value(forHTTPHeaderField: "x-sentinal-output-sizes"))
            return (data, next, complete, sizes)
        case 401: throw SentinalError.signedOut
        default: throw SentinalError.http(response.statusCode, path: url.path())
        }
    }
}

extension ControlClient {
    /// Sends one request on a Machine's Session socket and waits for the first reply `pick` accepts, or nil on timeout.
    func requestOptional<T: Sendable>(_ request: ClientRequest, machineId: String, controlMachineId: String?, token: String,
                                      timeout: Duration = .seconds(8),
                                      pick: @escaping @Sendable (DaemonMessage) -> T?) async throws -> T? {
        let socket = sessionSocket(machineId: machineId, controlMachineId: controlMachineId, token: token)
        socket.resume()
        defer { socket.cancel(with: .normalClosure, reason: nil) }
        try await socket.send(.string(request.envelope()))
        return try await withThrowingTaskGroup(of: T?.self) { group in
            group.addTask {
                while !Task.isCancelled {
                    let frame: URLSessionWebSocketTask.Message
                    do {
                        frame = try await socket.receive()
                    } catch {
                        if socket.closeCode.rawValue == 4001 { throw SentinalError.signedOut }
                        throw error
                    }
                    guard case let .string(text) = frame else { continue }
                    let message = try DaemonMessage.decode(text)
                    if let value = pick(message) { return value }
                    if case let .error(reason, code) = message { throw SentinalError.answerRefusal(code) ?? .refused(reason) }
                }
                return nil
            }
            group.addTask {
                try await Task.sleep(for: timeout)
                return nil
            }
            do {
                let first = try await group.next() ?? nil
                // Cancel the socket inside the group so a blocked `receive()` exits immediately instead of deadlocking.
                socket.cancel(with: .normalClosure, reason: nil)
                group.cancelAll()
                return first
            } catch {
                socket.cancel(with: .normalClosure, reason: nil)
                group.cancelAll()
                throw error
            }
        }
    }

    /// Sends one request on a Machine's Session socket and waits for the first reply `pick` accepts.
    func request<T: Sendable>(_ request: ClientRequest, machineId: String, controlMachineId: String?, token: String,
                              timeout: Duration = .seconds(8),
                              pick: @escaping @Sendable (DaemonMessage) -> T?) async throws -> T {
        guard let value = try await requestOptional(request, machineId: machineId, controlMachineId: controlMachineId,
                                                    token: token, timeout: timeout, pick: pick) else {
            throw SentinalError.unreachable("the Machine did not answer in time")
        }
        return value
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
                              cwd: String?, title: String?, cols: UInt16 = 80, rows: UInt16 = 24,
                              existingIds: Set<UInt64> = []) async throws -> MachineSession {
        try await request(.createSession(cwd: cwd, title: title, cols: cols, rows: rows),
                          machineId: machineId, controlMachineId: controlMachineId, token: token) { message in
            if case let .sessionUpdated(session) = message, session.origin == "UI", session.machineId == machineId,
               !existingIds.contains(session.id),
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

/// One signed-in app (`DeviceSignIn`): its name, when it signed in, was last used, and ends.
public struct DeviceSignIn: Decodable, Sendable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let createdAt: Timestamp
    public let lastActiveAt: Timestamp
    public let expiresAt: Timestamp

    enum CodingKeys: String, CodingKey {
        case id, name
        case createdAt = "created_at", lastActiveAt = "last_active_at", expiresAt = "expires_at"
    }

    public init(id: String, name: String, createdAt: Timestamp, lastActiveAt: Timestamp, expiresAt: Timestamp) {
        self.id = id; self.name = name; self.createdAt = createdAt; self.lastActiveAt = lastActiveAt; self.expiresAt = expiresAt
    }
}

extension DeviceSignIn {
    /// The sign-in a login just made: the one whose end is the session's. Nil when none or several match.
    public static func made(by session: AuthSession, in devices: [DeviceSignIn]) -> DeviceSignIn? {
        let matches = devices.filter { $0.expiresAt == session.expiresAt }
        return matches.count == 1 ? matches[0] : nil
    }
}

extension ControlClient {
    /// The owner's signed-in apps, newest first (`GET /api/v1/auth/devices`). Nil from a control without device sign-ins.
    public func devices(token: String) async throws -> [DeviceSignIn]? {
        struct List: Decodable { let devices: [DeviceSignIn] }
        let (data, response) = try await send(authorized("api/v1/auth/devices", token: token))
        switch response.statusCode {
        case 200: return try JSONDecoder().decode(List.self, from: data).devices
        case 401: throw SentinalError.signedOut
        case 404, 405: return nil
        default: throw SentinalError.http(response.statusCode, path: "/api/v1/auth/devices")
        }
    }

    /// Signs one app out (`POST /api/v1/auth/devices/{id}/revoke`).
    public func revokeDevice(id: String, token: String) async throws {
        var request = authorized("api/v1/auth/devices/\(Self.safePathSegment(id))/revoke", token: token)
        request.httpMethod = "POST"
        let (_, response) = try await send(request)
        switch response.statusCode {
        case 200, 204, 404: return
        case 401: throw SentinalError.signedOut
        default: throw SentinalError.http(response.statusCode, path: "/api/v1/auth/devices")
        }
    }
}
