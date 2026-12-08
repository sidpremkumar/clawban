import XCTest
@testable import Clawban

final class AliveBoardsTests: XCTestCase {
    private let a = UUID(), b = UUID(), c = UUID(), d = UUID()

    func testVisitKeepsStableSlotOrder() {
        var alive = AliveBoards()
        alive.visit(a); alive.visit(b); alive.visit(c)
        alive.visit(a)
        XCTAssertEqual(alive.ids, [a, b, c])
    }

    func testEvictsLeastRecentlyVisitedPastCapacity() {
        var alive = AliveBoards()
        alive.capacity = 3
        alive.visit(a); alive.visit(b); alive.visit(c)
        alive.visit(a)          // b is now the oldest
        alive.visit(d)
        XCTAssertEqual(alive.ids, [a, c, d])
    }

    func testCapacityOneKeepsOnlySelected() {
        var alive = AliveBoards()
        alive.capacity = 1
        alive.visit(a); alive.visit(b)
        XCTAssertEqual(alive.ids, [b])
    }

    func testPruneDropsDeletedBoards() {
        var alive = AliveBoards()
        alive.visit(a); alive.visit(b); alive.visit(c)
        alive.prune(keeping: [a, c])
        XCTAssertEqual(alive.ids, [a, c])
        alive.capacity = 2
        alive.visit(d)  // b is gone from recency too, so the oldest of a/c goes
        XCTAssertEqual(alive.ids, [c, d])
    }

    func testRenderedIncludesSelectedBeforeItIsRecorded() {
        var alive = AliveBoards()
        XCTAssertEqual(alive.rendered(selected: a), [a])
        alive.visit(a)
        XCTAssertEqual(alive.rendered(selected: a), [a])
        XCTAssertEqual(alive.rendered(selected: b), [a, b])
        XCTAssertEqual(alive.rendered(selected: nil), [a])
    }

    func testFilterResetsOnAnotherBoard() {
        let f = BoardFilter(boardID: a, search: "foo", showDone: false)
        XCTAssertEqual(f.resolved(for: a), f)
        XCTAssertEqual(f.resolved(for: b), BoardFilter(boardID: b))
        XCTAssertEqual(BoardFilter().resolved(for: a).search, "")
    }
}
