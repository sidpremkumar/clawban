import XCTest
@testable import Clawban

final class RunSignatureTests: XCTestCase {
    private let t0 = Date(timeIntervalSince1970: 1_000_000)

    func testNeverRefreshedAlwaysRefreshes() {
        XCTAssertTrue(T3RunSignatures.needsRefresh(lastRefresh: nil, now: t0, signature: "1:running",
                                                   lastSignature: "1:running", interval: 20))
    }

    func testSameRunWithinIntervalIsSkipped() {
        XCTAssertFalse(T3RunSignatures.needsRefresh(lastRefresh: t0, now: t0 + 10, signature: "1:running",
                                                    lastSignature: "1:running", interval: 20))
    }

    func testChangedRunRefreshesAtOnce() {
        XCTAssertTrue(T3RunSignatures.needsRefresh(lastRefresh: t0, now: t0 + 2, signature: "1:completed",
                                                   lastSignature: "1:running", interval: 20))
        XCTAssertTrue(T3RunSignatures.needsRefresh(lastRefresh: t0, now: t0 + 2, signature: "2:running",
                                                   lastSignature: "1:completed", interval: 20))
    }

    func testIntervalCatchesPRAndBranchChanges() {
        XCTAssertTrue(T3RunSignatures.needsRefresh(lastRefresh: t0, now: t0 + 20, signature: "1:running",
                                                   lastSignature: "1:running", interval: 20))
    }

    func testMissingDatabaseReadsEmpty() {
        XCTAssertTrue(T3RunSignatures.latest(dbPath: "/nonexistent/statev2.sqlite").isEmpty)
    }
}
