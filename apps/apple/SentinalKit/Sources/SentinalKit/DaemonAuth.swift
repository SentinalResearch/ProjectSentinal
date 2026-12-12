import Foundation

/// A daemon address plus a bearer token for it.
public struct DaemonCredential: Sendable, Equatable {
    public var baseURL: URL
    public var token: String

    public init(baseURL: URL, token: String) {
        self.baseURL = baseURL
        self.token = token
    }

    /// `ws(s)://host:port/api/v1/ws`.
    public var webSocketURL: URL {
        var parts = URLComponents(url: baseURL, resolvingAgainstBaseURL: false) ?? URLComponents()
        parts.scheme = parts.scheme == "https" ? "wss" : "ws"
        parts.path = "/api/v1/ws"
        parts.query = nil
        return parts.url ?? baseURL
    }
}

/// Why signing in failed, in words to show.
public struct AuthError: Error, Sendable, Equatable, LocalizedError {
    public var message: String
    /// The daemon refused the token: sign in again rather than retry.
    public var unauthorized: Bool
    public init(_ message: String, unauthorized: Bool = false) {
        self.message = message
        self.unauthorized = unauthorized
    }
    public var errorDescription: String? { message }
}

/// Signing in to a daemon's HTTP API (`crates/daemon/src/api/auth_routes.rs`).
/// The password is sent once and never kept; the token it returns goes in
/// the Keychain (`Keychain`).
public enum DaemonAuth {
    private struct LoginBody: Encodable { let password: String }
    private struct SessionReply: Decodable { let token: String }
    private struct Failure: Decodable { let code: String; let message: String }

    /// Turns what the owner typed ("100.64.0.2:7420", "localhost:7420") into a base URL.
    public static func normalizedURL(_ text: String) throws -> URL {
        var value = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty { throw AuthError("Enter the daemon's address, for example http://127.0.0.1:7420.") }
        if !value.contains("://") { value = "http://" + value }
        guard var parts = URLComponents(string: value), let host = parts.host, !host.isEmpty,
              parts.scheme == "http" || parts.scheme == "https"
        else { throw AuthError("'\(text)' is not a daemon address. Use http://host:port.") }
        parts.path = ""
        parts.query = nil
        parts.fragment = nil
        guard let url = parts.url else { throw AuthError("'\(text)' is not a daemon address.") }
        return url
    }

    /// `POST /api/v1/auth/login` with the password; returns the bearer token.
    public static func login(baseURL: URL, password: String, session: URLSession = .shared) async throws -> DaemonCredential {
        var request = URLRequest(url: baseURL.appending(path: "api/v1/auth/login"))
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(LoginBody(password: password))
        request.timeoutInterval = 10
        let (data, response) = try await send(request, session: session, baseURL: baseURL)
        guard response.statusCode == 200 else { throw failure(data, status: response.statusCode) }
        do {
            let reply = try JSONDecoder().decode(SessionReply.self, from: data)
            return DaemonCredential(baseURL: baseURL, token: reply.token)
        } catch {
            throw AuthError("The daemon at \(baseURL.absoluteString) answered, but not with a sign-in token.")
        }
    }

    /// Whether the token still works: `GET /api/v1/sessions` with it.
    public static func check(_ credential: DaemonCredential, session: URLSession = .shared) async throws {
        var request = URLRequest(url: credential.baseURL.appending(path: "api/v1/sessions"))
        request.setValue("Bearer \(credential.token)", forHTTPHeaderField: "Authorization")
        request.timeoutInterval = 10
        let (data, response) = try await send(request, session: session, baseURL: credential.baseURL)
        if response.statusCode == 401 { throw AuthError("The saved sign-in has expired. Sign in again.", unauthorized: true) }
        guard response.statusCode == 200 else { throw failure(data, status: response.statusCode) }
    }

    /// The CLI's token file (`~/.config/terminal-agent/token`), for a daemon on this Mac.
    public static func readTokenFile(at path: String? = nil) throws -> String {
        let file = path ?? defaultTokenFile
        guard let text = try? String(contentsOfFile: file, encoding: .utf8) else {
            throw AuthError("No token file at \(file). Is Sentinal installed on this Mac?")
        }
        let token = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if token.isEmpty { throw AuthError("The token file at \(file) is empty.") }
        return token
    }

    /// Where the CLI keeps its token. `SENTINAL_CONFIG_DIR` points at a dev daemon's.
    public static var defaultTokenFile: String {
        if let dir = ProcessInfo.processInfo.environment["SENTINAL_CONFIG_DIR"], !dir.isEmpty {
            return (dir as NSString).appendingPathComponent("token")
        }
        return (NSHomeDirectory() as NSString).appendingPathComponent(".config/terminal-agent/token")
    }

    private static func send(_ request: URLRequest, session: URLSession, baseURL: URL) async throws -> (Data, HTTPURLResponse) {
        do {
            let (data, response) = try await session.data(for: request)
            guard let http = response as? HTTPURLResponse else { throw AuthError("No HTTP reply from \(baseURL.absoluteString).") }
            return (data, http)
        } catch let error as AuthError {
            throw error
        } catch {
            throw AuthError("Could not reach the daemon at \(baseURL.absoluteString): \(error.localizedDescription)")
        }
    }

    private static func failure(_ data: Data, status: Int) -> AuthError {
        if let failure = try? JSONDecoder().decode(Failure.self, from: data) {
            return AuthError(failure.message)
        }
        return AuthError("The daemon refused the request (HTTP \(status)).")
    }
}
