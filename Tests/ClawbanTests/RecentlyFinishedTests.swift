import XCTest
@testable import Clawban

/// The sidebar's "Recently Finished" group: runs that ended in the last 12 hours that the user hasn't opened.
@MainActor
final class RecentlyFinishedTests: XCTestCase {
    private func store() -> AppStore {
        AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("claw-recent-\(UUID()).json"))
    }

    private func settledCard(_ store: AppStore, thread: String) throws -> Card {
        let board = store.addBoard(Board(name: "Work", columns: Board.projectColumns()))
        let col = try XCTUnwrap(board.column(for: .done)).id
        let c = try XCTUnwrap(store.addCard(title: "Done thing", boardID: board.id, columnID: col))
        var a = CardAgent(threadID: thread, status: .completed)
        a.settled = true
        a.turnDismissed = true
        store.setAgent(a, for: c.id)
        return c
    }

    func testUnreadFinishRules() {
        let now = Date()
        var a = CardAgent(threadID: "t", status: .completed)
        XCTAssertFalse(a.hasUnreadFinish(now: now), "never finished")
        a.lastFinishedAt = now.addingTimeInterval(-600)
        XCTAssertTrue(a.hasUnreadFinish(now: now), "never visited")
        a.lastVisitedAt = now.addingTimeInterval(-1200)
        XCTAssertTrue(a.hasUnreadFinish(now: now), "visited before it finished")
        a.lastVisitedAt = a.lastFinishedAt
        XCTAssertTrue(a.hasUnreadFinish(now: now), "T3 stamps a visit at the finish itself; that isn't the user")
        a.lastVisitedAt = a.lastFinishedAt!.addingTimeInterval(2)
        XCTAssertTrue(a.hasUnreadFinish(now: now), "still T3's own stamp")
        a.lastVisitedAt = now.addingTimeInterval(-60)
        XCTAssertFalse(a.hasUnreadFinish(now: now), "opened in T3 since")
        a.lastVisitedAt = nil
        a.finishAckedAt = now.addingTimeInterval(-60)
        XCTAssertFalse(a.hasUnreadFinish(now: now), "marked read in Clawban")
        a.finishAckedAt = nil
        a.lastFinishedAt = now.addingTimeInterval(-13 * 3600)
        XCTAssertFalse(a.hasUnreadFinish(now: now), "older than 12 hours")
        a.lastFinishedAt = now.addingTimeInterval(-600)
        a.status = .running
        XCTAssertFalse(a.hasUnreadFinish(now: now), "running again")
    }

    func testUnreadFinishedCardIsGroupedThenClearedOnRead() throws {
        let store = store()
        let card = try settledCard(store, thread: "t-9")
        XCTAssertNil(store.agentGroup(store.card(card.id)!))

        store.applyT3Visits(["t-9": .init(finishedAt: Date().addingTimeInterval(-300), visitedAt: nil),
                             "other": .init(finishedAt: .now, visitedAt: nil)])
        XCTAssertEqual(store.agentGroup(store.card(card.id)!), .recentlyFinished)
        XCTAssertEqual(store.agentCardsByGroup.map(\.group), [.recentlyFinished])

        store.markFinishRead(cardID: card.id)
        XCTAssertNil(store.agentGroup(store.card(card.id)!))
        XCTAssertTrue(store.agentCardsByGroup.isEmpty)
    }

    func testVisitInT3ClearsIt() throws {
        let store = store()
        let card = try settledCard(store, thread: "t-9")
        let finished = Date().addingTimeInterval(-300)
        store.applyT3Visits(["t-9": .init(finishedAt: finished, visitedAt: nil)])
        store.applyT3Visits(["t-9": .init(finishedAt: finished, visitedAt: .now)])
        XCTAssertNil(store.agentGroup(store.card(card.id)!))
    }

    func testOtherGroupsWin() throws {
        let store = store()
        let board = store.addBoard(Board(name: "Work", columns: Board.projectColumns()))
        let c = try XCTUnwrap(store.addCard(title: "Asking", boardID: board.id,
                                            columnID: XCTUnwrap(board.column(for: .inProgress)).id))
        var a = CardAgent(threadID: "t-1", status: .waiting)
        a.lastFinishedAt = Date().addingTimeInterval(-60)
        store.setAgent(a, for: c.id)
        XCTAssertEqual(store.agentGroup(store.card(c.id)!), .needsInput)
    }

    func testParsesT3Timestamps() {
        XCTAssertNotNil(T3Visits.parse("2026-12-07T17:05:54.746Z"))
        XCTAssertNotNil(T3Visits.parse("2026-12-07T17:05:54Z"))
        XCTAssertNil(T3Visits.parse("nope"))
    }
}
