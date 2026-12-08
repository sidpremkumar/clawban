import XCTest
@testable import Clawban

/// The test host is a real Clawban.app: it must never read, write or delete the user's real Linear key.
@MainActor
final class KeychainTests: XCTestCase {
    func testKeychainIsOffInTests() {
        XCTAssertFalse(Keychain.isEnabled)
        XCTAssertNil(Keychain.get("linear-api-key"))
        XCTAssertFalse(Keychain.set("lin_api_fake", for: "linear-api-key"))
        Keychain.remove("linear-api-key")   // a no-op here
    }

    func testLinearSyncStartsWithoutAKeyInTests() {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-kc-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let sync = LinearSync(store: AppStore(fileURL: url))
        XCTAssertFalse(sync.isConfigured)
        sync.saveKey("lin_api_fake")
        XCTAssertTrue(sync.isConfigured)
        sync.removeKey()
        XCTAssertFalse(sync.isConfigured)
    }
}
