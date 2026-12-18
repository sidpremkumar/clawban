import XCTest
@testable import Clawban

/// Settling a thread is refused while T3 reports it running, checked live rather than from Clawban's cache.
final class SettleRunningGuardTests: XCTestCase {
    func testUnreadableStateDefersToT3() {
        // No readable state database: don't block, let T3 decide.
        XCTAssertNil(T3Server.runningRefusal(threadID: "t", dbPath: "/nonexistent/statev2.sqlite"))
    }
}
