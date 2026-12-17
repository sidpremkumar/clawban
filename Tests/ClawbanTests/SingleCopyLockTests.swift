import XCTest
@testable import Clawban

/// Only one running copy may own the store: a second one must find the lock held.
final class SingleCopyLockTests: XCTestCase {
    private var dir: URL!

    override func setUpWithError() throws {
        SingleCopyLock.releaseForTesting()
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("single-copy-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        SingleCopyLock.releaseForTesting()
        try? FileManager.default.removeItem(at: dir)
    }

    func testTheFirstCopyTakesTheLock() {
        XCTAssertTrue(SingleCopyLock.acquire(at: dir.appendingPathComponent("store.lock")))
    }

    func testAnotherHolderBlocksTheLock() throws {
        let url = dir.appendingPathComponent("store.lock")
        // Another process's descriptor on the same file: flock conflicts across open file descriptions.
        let other = open(url.path, O_CREAT | O_RDWR, 0o600)
        XCTAssertGreaterThanOrEqual(other, 0)
        XCTAssertEqual(flock(other, LOCK_EX | LOCK_NB), 0)
        XCTAssertFalse(SingleCopyLock.acquire(at: url), "a second copy must not get the lock")

        close(other)
        XCTAssertTrue(SingleCopyLock.acquire(at: url), "once the first copy is gone the lock is free again")
    }

    func testTakingItAgainInTheSameProcessIsFine() {
        let url = dir.appendingPathComponent("store.lock")
        XCTAssertTrue(SingleCopyLock.acquire(at: url))
        XCTAssertTrue(SingleCopyLock.acquire(at: url))
    }

    func testAnUnopenableLockRefusesRatherThanRisksTwoWriters() {
        let url = dir.appendingPathComponent("missing-dir/store.lock")
        XCTAssertFalse(SingleCopyLock.acquire(at: url))
    }
}
