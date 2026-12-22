import XCTest
import Observation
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

    func testClearAllMarksEveryRecentlyFinishedCardRead() throws {
        let store = store()
        let a = try settledCard(store, thread: "t-a"), b = try settledCard(store, thread: "t-b")
        let finished = Date().addingTimeInterval(-300)
        store.applyT3Visits(["t-a": .init(finishedAt: finished, visitedAt: nil),
                             "t-b": .init(finishedAt: finished, visitedAt: nil)])
        XCTAssertEqual(store.agentCardsByGroup.first?.cards.count, 2)
        XCTAssertEqual(store.markAllFinishesRead(), 2)
        XCTAssertNil(store.agentGroup(store.card(a.id)!))
        XCTAssertNil(store.agentGroup(store.card(b.id)!))
        XCTAssertTrue(store.agentCardsByGroup.isEmpty)
        XCTAssertEqual(store.markAllFinishesRead(), 0)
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
        var a = CardAgent(threadID: "t-1", status: .waiting, pendingRequestCount: 1)
        a.lastFinishedAt = Date().addingTimeInterval(-60)
        store.setAgent(a, for: c.id)
        XCTAssertEqual(store.agentGroup(store.card(c.id)!), .needsInput)
    }

    func testApplyT3VisitsUpdatesEveryCardSavesAndPublishes() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-recent-saved-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        let a = try settledCard(store, thread: "t-a")
        let b = try settledCard(store, thread: "t-b")
        let signalFired = Flag(), dataFired = Flag()
        withObservationTracking { store.cardSignal(a.id).track() } onChange: { signalFired.on = true }
        withObservationTracking { _ = store.data } onChange: { dataFired.on = true }
        let finished = Date().addingTimeInterval(-300)
        let visited = finished.addingTimeInterval(1)
        store.applyT3Visits(["t-a": .init(finishedAt: finished, visitedAt: visited),
                             "t-b": .init(finishedAt: finished, visitedAt: nil)])
        XCTAssertEqual(store.card(a.id)?.agent?.lastFinishedAt, finished)
        XCTAssertEqual(store.card(a.id)?.agent?.lastVisitedAt, visited)
        XCTAssertEqual(store.card(b.id)?.agent?.lastFinishedAt, finished)
        XCTAssertNil(store.card(b.id)?.agent?.lastVisitedAt)
        XCTAssertTrue(signalFired.on, "the card's signal is bumped")
        XCTAssertTrue(dataFired.on, "data observers are told")
        XCTAssertEqual(store.agentGroups, [.init(group: .recentlyFinished, ids: [a.id, b.id])], "aggregates refreshed")

        // Saved as written.
        store.saveNow()
        let reloaded = AppStore(fileURL: url)
        let saved = try XCTUnwrap(reloaded.data.cards.first { $0.id == a.id }?.agent)
        XCTAssertEqual(saved.lastFinishedAt?.timeIntervalSince1970 ?? 0, finished.timeIntervalSince1970, accuracy: 1)
        XCTAssertEqual(saved.lastVisitedAt?.timeIntervalSince1970 ?? 0, visited.timeIntervalSince1970, accuracy: 1)

        // Nothing new: no notification.
        dataFired.on = false
        withObservationTracking { _ = store.data } onChange: { dataFired.on = true }
        store.applyT3Visits(["t-a": .init(finishedAt: finished, visitedAt: visited)])
        XCTAssertFalse(dataFired.on)
    }

    func testBatchPublishesOnceAtTheEndOfTheOutermost() throws {
        let store = store()
        let card = try settledCard(store, thread: "t-1")
        let before = store.data.cards.count
        let fired = Flag()
        withObservationTracking { store.cardSignal(card.id).track() } onChange: { fired.on = true }
        let setFired = Flag()
        withObservationTracking { store.cardSetSignal.track() } onChange: { setFired.on = true }
        store.batch {
            store.markFinishRead(cardID: card.id)
            XCTAssertNotNil(store.data.cards.first { $0.id == card.id }?.agent?.finishAckedAt, "the write lands right away")
            store.batch {
                var a = store.data.cards.first { $0.id == card.id }!.agent!
                a.lastFinishedAt = Date().addingTimeInterval(-60)
                a.finishAckedAt = nil
                store.setAgent(a, for: card.id)
            }
            XCTAssertFalse(fired.on, "not published while the outer batch is open")
            XCTAssertFalse(setFired.on)
        }
        XCTAssertTrue(fired.on)
        XCTAssertFalse(setFired.on, "no card added or removed")
        XCTAssertEqual(store.data.cards.count, before)
        XCTAssertEqual(store.agentGroups.map(\.group), [.recentlyFinished], "aggregates refreshed after the batch")

        // An empty batch notifies nothing.
        let dataFired = Flag()
        withObservationTracking { _ = store.data } onChange: { dataFired.on = true }
        store.batch {}
        XCTAssertFalse(dataFired.on)
    }

    func testParsesT3Timestamps() {
        XCTAssertNotNil(T3Visits.parse("2026-12-07T17:05:54.746Z"))
        XCTAssertNotNil(T3Visits.parse("2026-12-07T17:05:54Z"))
        XCTAssertNil(T3Visits.parse("nope"))
    }
}

/// Set from an observation `onChange` (a sendable closure).
private final class Flag: @unchecked Sendable { var on = false }
