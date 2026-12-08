import XCTest
@testable import Clawban

final class BoardScrollMemoryTests: XCTestCase {
    func testClampKeepsOffsetWithinContent() {
        XCTAssertEqual(BoardScrollOffsets.clamp(300, contentWidth: 2000, viewportWidth: 800), 300)
        XCTAssertEqual(BoardScrollOffsets.clamp(5000, contentWidth: 2000, viewportWidth: 800), 1200)
        XCTAssertEqual(BoardScrollOffsets.clamp(-20, contentWidth: 2000, viewportWidth: 800), 0)
        XCTAssertEqual(BoardScrollOffsets.clamp(300, contentWidth: 500, viewportWidth: 800), 0)
        XCTAssertEqual(BoardScrollOffsets.clamp(.nan, contentWidth: 2000, viewportWidth: 800), 0)
    }

    func testReachableOnlyOnceContentIsWideEnough() {
        XCTAssertFalse(BoardScrollOffsets.isReachable(900, contentWidth: 1000, viewportWidth: 800))
        XCTAssertTrue(BoardScrollOffsets.isReachable(200, contentWidth: 1000, viewportWidth: 800))
    }

    func testEncodeDecodeRoundTripDropsZeroAndGarbage() {
        let a = UUID(), b = UUID()
        let offsets = BoardScrollOffsets(values: [a: 420.5, b: 0])
        let raw = offsets.encoded()
        XCTAssertEqual(raw, [a.uuidString: 420.5])
        XCTAssertEqual(BoardScrollOffsets(decoding: raw).values, [a: 420.5])
        let bad: [String: Any] = ["nope": 10.0, a.uuidString: "x", b.uuidString: -3.0]
        XCTAssertTrue(BoardScrollOffsets(decoding: bad).values.isEmpty)
        XCTAssertTrue(BoardScrollOffsets(decoding: nil).values.isEmpty)
    }

    @MainActor func testStorePersistsOnFlush() {
        let suite = "BoardScrollMemoryTests-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let id = UUID()
        let store = BoardScrollStore(defaults: defaults)
        XCTAssertEqual(store.offset(for: id), 0)
        store.set(640, for: id)
        XCTAssertEqual(store.offset(for: id), 640)
        store.flush()
        XCTAssertEqual(BoardScrollStore(defaults: defaults).offset(for: id), 640)
    }

    @MainActor func testScrollFramesShareOneSaveTimerAndLastValueIsSaved() async throws {
        let suite = "BoardScrollMemoryTests-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let id = UUID()
        let store = BoardScrollStore(defaults: defaults, saveDelay: .milliseconds(80))
        for x in stride(from: 10.0, through: 600, by: 10) { store.set(x, for: id) }
        XCTAssertEqual(store.timersStarted, 1)
        XCTAssertTrue(store.hasPendingSave)
        XCTAssertNil(defaults.dictionary(forKey: BoardScrollStore.key))
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertFalse(store.hasPendingSave)
        XCTAssertEqual(BoardScrollStore(defaults: defaults).offset(for: id), 600)
        store.set(700, for: id)
        XCTAssertEqual(store.timersStarted, 2)
    }

    @MainActor func testFlushSavesImmediatelyAndClearsTimer() {
        let suite = "BoardScrollMemoryTests-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let id = UUID()
        let store = BoardScrollStore(defaults: defaults)
        store.set(5, for: id)
        store.flush()
        XCTAssertFalse(store.hasPendingSave)
        XCTAssertEqual(BoardScrollStore(defaults: defaults).offset(for: id), 5)
    }
}
