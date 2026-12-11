// The control address and the owner sign-in, kept in the Keychain for this
// device only (no iCloud sync, not restored to another phone). The password is
// never stored: it is sent once and the bearer token is kept.

import Foundation
import Security

struct Credentials: Codable, Equatable {
    let base: URL
    let token: String
    /// Unix milliseconds, from the control.
    let expiresAt: Int64

    var expired: Bool { Double(expiresAt) / 1000 <= Date().timeIntervalSince1970 }
}

enum Keychain {
    private static let service = "com.sentinalresearch.Sentinal.control"
    private static let account = "owner"

    static func load() -> Credentials? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess, let data = item as? Data else { return nil }
        return try? JSONDecoder().decode(Credentials.self, from: data)
    }

    static func save(_ credentials: Credentials) throws {
        delete()
        let item: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData as String: try JSONEncoder().encode(credentials),
        ]
        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else { throw KeychainError(status: status) }
    }

    static func delete() {
        SecItemDelete([kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service] as CFDictionary)
    }
}

struct KeychainError: Error, LocalizedError {
    let status: OSStatus
    var errorDescription: String? { "The Keychain refused to keep the sign-in (status \(status))." }
}
