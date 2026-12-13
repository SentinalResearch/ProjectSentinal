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
    /// This iPhone's entry in the control's list of signed-in apps, when known.
    var deviceId: String?

    var expired: Bool { Double(expiresAt) / 1000 <= Date().timeIntervalSince1970 }

    /// The same sign-in: the expiry moves later as an app sign-in is used, so it is left out.
    static func == (lhs: Credentials, rhs: Credentials) -> Bool {
        lhs.base == rhs.base && lhs.token == rhs.token
    }

    func until(_ expiresAt: Int64) -> Credentials {
        Credentials(base: base, token: token, expiresAt: expiresAt, deviceId: deviceId)
    }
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
        let data = try JSONEncoder().encode(credentials)
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let attributes: [String: Any] = [
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            kSecValueData as String: data,
        ]
        let updated = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
        if updated == errSecSuccess { return }
        if updated != errSecItemNotFound {
            // Accessibility class changes can prevent in-place update; replace after encoding already succeeded.
            delete()
        }
        let item = query.merging(attributes) { _, new in new }
        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else { throw KeychainError(status: status) }
    }

    static func delete() {
        SecItemDelete([
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ] as CFDictionary)
    }
}

struct KeychainError: Error, LocalizedError {
    let status: OSStatus
    var errorDescription: String? { "The Keychain refused to keep the sign-in (status \(status))." }
}
