import XCTest
@testable import Clawban

/// A finished card the board's captain (or minion) hears about is the captain's first: it isn't the person's "Your turn"
/// (sidebar, next bar, card) until the captain raises it or stops following up.
@MainActor
final class MateHasItTests: XCTestCase {
    private func store() -> AppStore {
        AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("claw-matehasit-\(UUID()).json"))
    }

    private func finishedCard(mate: Bool) throws -> (AppStore, Board, Card) {
        let store = store()
        var b = Board(name: "Work", columns: Board.projectColumns())
        if mate { b.mate = MateLink(threadID: "mate-1") }
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: .inProgress)).id
        let c = try XCTUnwrap(store.addCard(title: "Fix the mini", boardID: board.id, columnID: col))
        store.setAgent(CardAgent(threadID: "agent-1", status: .completed, lastFinishedAt: Date().addingTimeInterval(-3600)),
                       for: c.id)
        return (store, try XCTUnwrap(store.board(board.id)), try XCTUnwrap(store.card(c.id)))
    }

    func testWithAMateTheCardIsTheMatesNotTheUsers() throws {
        let (store, board, card) = try finishedCard(mate: true)
        XCTAssertFalse(store.awaitsUser(card))
        XCTAssertEqual(store.agentGroup(card), .withMate)
        XCTAssertEqual(store.agentCardsByGroup.map(\.group), [.withMate])
        XCTAssertEqual(store.agentGroups.map(\.group), [.withMate])
        XCTAssertFalse(store.needingUserIDs.contains(card.id))
        XCTAssertTrue(store.cardsNeedingUser.isEmpty)
        XCTAssertTrue(board.cardsNeedingUser([card]).isEmpty)
        XCTAssertNil(NeedsYou.of(card, on: board))
    }

    func testTheMatesAskMakesItTheUsersTurn() throws {
        var (store, board, card) = try finishedCard(mate: true)
        board.inbox = [InboxItem(kind: .decision, summary: "Pick", detail: "", cardID: card.id, createdAt: .now)]
        store.updateBoard(board)
        board = try XCTUnwrap(store.board(board.id))
        card = try XCTUnwrap(store.card(card.id))
        XCTAssertTrue(store.awaitsUser(card))
        XCTAssertEqual(store.agentGroup(card), .yourTurn)
        XCTAssertEqual(NeedsYou.of(card, on: board)?.headline, "Agent finished, your turn")
    }

    func testWithoutAMateItIsTheUsersTurn() throws {
        let (store, board, card) = try finishedCard(mate: false)
        XCTAssertTrue(store.awaitsUser(card))
        XCTAssertEqual(store.agentGroups.map(\.group), [.yourTurn])
        XCTAssertEqual(store.cardsNeedingUser.map(\.id), [card.id])
        XCTAssertNotNil(NeedsYou.of(card, on: board))
    }
}
