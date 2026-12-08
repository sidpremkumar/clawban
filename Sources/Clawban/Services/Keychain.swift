import Foundation
import Security
import os

/// The app's secrets (the Linear key) in the login keychain. Never touched in test runs: the test host is a real
/// Clawban.app with the same identity, so it would read and write the user's real key.
enum Keychain {
    private static let service = "com.sidpremkumar.clawban"
    private static let legacyService = "com.sidpremkumar.clawverview"
    private static let log = Logger(subsystem: "Clawban", category: "Keychain")

    /// Off in test runs (see the type's doc).
    static var isEnabled: Bool { !ClawbanApp.isTesting }

    static func get(_ account: String) -> String? {
        guard isEnabled else { return nil }
        if let value = read(account, service: service) { return value }
        // The app used to be called Clawverview: copy its saved secret over (the old item stays).
        guard let legacy = read(account, service: legacyService) else { return nil }
        set(legacy, for: account)
        return legacy
    }

    private static func read(_ account: String, service: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status != errSecSuccess && status != errSecItemNotFound {
            note("Couldn't read \(account) (\(service)): \(message(status))")
        }
        guard status == errSecSuccess, let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// Saves `value`, updating the item in place so a failed write never loses the saved one. An empty value does
    /// nothing: removing a secret is `remove`, only ever on the user's say-so.
    @discardableResult
    static func set(_ value: String?, for account: String) -> Bool {
        guard isEnabled, let value, !value.isEmpty else { return false }
        let base: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let data = Data(value.utf8)
        var status = SecItemUpdate(base as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecItemNotFound {
            var add = base
            add[kSecValueData as String] = data
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
            status = SecItemAdd(add as CFDictionary, nil)
        }
        if status != errSecSuccess { note("Couldn't save \(account): \(message(status))") }
        return status == errSecSuccess
    }

    /// Deletes the secret ("Remove Key" in Settings).
    static func remove(_ account: String) {
        guard isEnabled else { return }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let status = SecItemDelete(query as CFDictionary)
        note(status == errSecSuccess || status == errSecItemNotFound
             ? "Removed \(account) (Remove Key)" : "Couldn't remove \(account): \(message(status))")
    }

    private static func message(_ status: OSStatus) -> String {
        "\(status) \(SecCopyErrorMessageString(status, nil) as String? ?? "")"
    }

    /// To the system log and ~/Library/Logs/Clawban/keychain.log, so a lost key can be traced. Never the value.
    private static func note(_ line: String) {
        log.notice("\(line, privacy: .public)")
        LinearSync.log(line, file: "keychain.log")
    }
}
