import Foundation
import Security

/// Daemon tokens in the Keychain, one per daemon address. Passwords are
/// never stored anywhere.
public enum Keychain {
    static let service = "com.sentinalresearch.sentinal.daemon-token"

    /// Saves (or replaces) the token for this daemon.
    public static func save(_ credential: DaemonCredential) throws {
        let account = credential.baseURL.absoluteString
        SecItemDelete(query(account) as CFDictionary)
        var item = query(account)
        item[kSecValueData as String] = Data(credential.token.utf8)
        item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else {
            throw AuthError("Could not save the sign-in to the Keychain (status \(status)).")
        }
    }

    /// The saved token for this daemon, if any.
    public static func load(baseURL: URL) -> DaemonCredential? {
        var lookup = query(baseURL.absoluteString)
        lookup[kSecReturnData as String] = true
        lookup[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(lookup as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data
        else { return nil }
        return DaemonCredential(baseURL: baseURL, token: String(decoding: data, as: UTF8.self))
    }

    /// Forgets the token for this daemon.
    public static func delete(baseURL: URL) {
        SecItemDelete(query(baseURL.absoluteString) as CFDictionary)
    }

    private static func query(_ account: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
    }
}
