import Foundation
import Observation
import SentinalKit

/// What both apps hold at the top: signed in or not, which feed fills the
/// store, and the saved daemon address. Launch arguments:
/// `--mock` (or `SENTINAL_MOCK=1`) shows sample data;
/// `--daemon <url>` signs in with the CLI token file (macOS) for that daemon.
@MainActor
@Observable
public final class AppModel {
    public enum Mode: Equatable {
        case signedOut
        case mock
        case live(URL)
    }

    public private(set) var mode: Mode = .signedOut
    public let store = SessionStore()
    /// Where the app is and how it got there.
    public let navigator = Navigator()
    /// The address last signed in to, shown in the sign-in form.
    public var address: String
    private var feed: SessionFeed?

    private static let addressKey = "daemonAddress"

    public init(
        arguments: [String] = CommandLine.arguments,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) {
        address = UserDefaults.standard.string(forKey: Self.addressKey) ?? "http://127.0.0.1:7420"
        if arguments.contains("--mock") || environment["SENTINAL_MOCK"] == "1" {
            startMock()
        } else if let index = arguments.firstIndex(of: "--daemon"), arguments.indices.contains(index + 1) {
            address = arguments[index + 1]
            Task { try? await self.useTokenFile() }
        } else if let url = try? DaemonAuth.normalizedURL(address), let saved = Keychain.load(baseURL: url) {
            startLive(saved)
        }
    }

    /// Signs in with the owner password; only the returned token is kept.
    public func signIn(password: String) async throws {
        let url = try DaemonAuth.normalizedURL(address)
        let credential = try await DaemonAuth.login(baseURL: url, password: password)
        try Keychain.save(credential)
        remember(url)
        startLive(credential)
    }

    /// Signs in to a daemon on this Mac with the CLI's token file.
    public func useTokenFile() async throws {
        let url = try DaemonAuth.normalizedURL(address)
        let credential = DaemonCredential(baseURL: url, token: try DaemonAuth.readTokenFile())
        try await DaemonAuth.check(credential)
        try Keychain.save(credential)
        remember(url)
        startLive(credential)
    }

    /// Shows the sample Sessions instead of a daemon.
    public func startMock() {
        stopFeed()
        let mock = MockFeed(store: store)
        feed = mock
        mode = .mock
        mock.start()
    }

    /// Stops the feed and, for a daemon, forgets its token.
    public func signOut() {
        if case .live(let url) = mode { Keychain.delete(baseURL: url) }
        stopFeed()
        navigator.reset()
        mode = .signedOut
    }

    /// Asks the daemon (or the sample data) something and waits for the answer.
    public func request(_ request: ClientRequest) async throws -> DaemonMessage {
        guard let feed else { throw FeedError("Not signed in.") }
        return try await feed.request(request)
    }

    /// "Sample data" or the daemon's address, for a toolbar.
    public var sourceText: String {
        switch mode {
        case .signedOut: return "Signed out"
        case .mock: return "Sample data"
        case .live(let url): return url.host() ?? url.absoluteString
        }
    }

    private func startLive(_ credential: DaemonCredential) {
        stopFeed()
        let live = LiveFeed(credential: credential, store: store)
        live.onUnauthorized = { [weak self] in self?.signOut() }
        feed = live
        mode = .live(credential.baseURL)
        live.start()
    }

    private func stopFeed() {
        feed?.stop()
        feed = nil
        store.reset()
    }

    private func remember(_ url: URL) {
        address = url.absoluteString
        UserDefaults.standard.set(address, forKey: Self.addressKey)
    }
}
