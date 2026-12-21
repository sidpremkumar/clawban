import XCTest
@testable import Clawban

final class InboxTrayTests: XCTestCase {
    private func item(_ kind: InboxItem.Kind, age: TimeInterval = 0, resolved: Bool = false) -> InboxItem {
        InboxItem(kind: kind, summary: "s", detail: "d", createdAt: Date(timeIntervalSince1970: 1000 - age),
                  resolvedAt: resolved ? Date(timeIntervalSince1970: 1000 - age) : nil)
    }

    func testSplitCountsNeedYouAndFYI() {
        let items = [item(.decision), item(.action), item(.fyi), item(.decision, resolved: true)]
        let s = InboxTray.split(items)
        XCTAssertEqual(s.needYou, 2)
        XCTAssertEqual(s.fyi, 1)
    }

    func testCountsText() {
        XCTAssertNil(InboxTray.countsText([]))
        XCTAssertNil(InboxTray.countsText([item(.fyi, resolved: true)]))
        XCTAssertEqual(InboxTray.countsText([item(.decision)]), "1 need you")
        XCTAssertEqual(InboxTray.countsText([item(.fyi)]), "1 fyi")
        XCTAssertEqual(InboxTray.countsText([item(.decision), item(.action), item(.fyi)]), "2 need you · 1 fyi")
    }

    func testSortedNewestFirstAndOpenOnly() {
        let old = item(.fyi, age: 100), new = item(.action, age: 1), done = item(.decision, resolved: true)
        XCTAssertEqual(InboxTray.sorted([old, done, new]).map(\.id), [new.id, old.id])
    }

    func testVisibility() {
        XCTAssertFalse(InboxTray.isVisible(hasMinion: false, itemCount: 0))
        XCTAssertTrue(InboxTray.isVisible(hasMinion: true, itemCount: 0))
        XCTAssertTrue(InboxTray.isVisible(hasMinion: false, itemCount: 1))
    }

    func testRecentResolvedLimitsAndOrders() {
        let items = (0..<15).map { item(.fyi, age: Double($0), resolved: true) } + [item(.fyi)]
        let r = InboxTray.recentResolved(items, limit: 10)
        XCTAssertEqual(r.count, 10)
        XCTAssertEqual(r.first?.id, items[0].id)
    }

    func testUnreviewedItemsStayOutOfTrayCountsWhileAwaitingMateReview() {
        let unreviewed = item(.decision)
        let unreviewedFYI = item(.fyi)
        var reviewed = item(.action)
        reviewed.reviewedAt = Date(timeIntervalSince1970: 1010)
        var held = item(.decision)
        held.discussedAt = Date(timeIntervalSince1970: 1005)

        XCTAssertNil(InboxTray.countsText([unreviewed, unreviewedFYI], awaitingMateReview: true))
        XCTAssertNil(InboxTray.barText([unreviewed], waiting: 0, awaitingMateReview: true))
        XCTAssertEqual(InboxTray.barText([unreviewed], waiting: 1, awaitingMateReview: true), "1 agent waiting")
        XCTAssertTrue(InboxTray.visible([unreviewed, unreviewedFYI], awaitingMateReview: true).isEmpty)

        XCTAssertEqual(InboxTray.countsText([unreviewed, reviewed, held], awaitingMateReview: true), "1 need you · 1 with captain")
        XCTAssertEqual(InboxTray.visible([unreviewed, reviewed, held], awaitingMateReview: true).map(\.id), [reviewed.id, held.id])
    }

    func testHasBlockingItemsDistinguishesBlockingFromFYIAndHeld() {
        let fyi = item(.fyi)
        let resolvedDecision = item(.decision, resolved: true)
        var heldDecision = item(.decision)
        heldDecision.discussedAt = Date(timeIntervalSince1970: 1005)
        let unreviewedDecision = item(.decision)
        var reviewedDecision = item(.decision)
        reviewedDecision.reviewedAt = Date(timeIntervalSince1970: 1010)

        XCTAssertFalse(InboxTray.hasBlockingItems([], waitingCount: 0))
        XCTAssertFalse(InboxTray.hasBlockingItems([fyi, resolvedDecision, heldDecision], waitingCount: 0))
        XCTAssertFalse(InboxTray.hasBlockingItems([unreviewedDecision], waitingCount: 0, awaitingMateReview: true))

        XCTAssertTrue(InboxTray.hasBlockingItems([fyi], waitingCount: 1))
        XCTAssertTrue(InboxTray.hasBlockingItems([unreviewedDecision], waitingCount: 0, awaitingMateReview: false))
        XCTAssertTrue(InboxTray.hasBlockingItems([reviewedDecision], waitingCount: 0, awaitingMateReview: true))
    }

    func testCollapsedBarHeightScalesWithUIZoom() {
        XCTAssertEqual(InboxTray.collapsedBarHeight(scale: 1.0), 28, accuracy: 0.001)
        XCTAssertEqual(InboxTray.collapsedBarHeight(scale: 1.5), 42, accuracy: 0.001)
    }
}
