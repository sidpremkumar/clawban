import XCTest
@testable import Clawban

/// "Your turn": the agent finished and handed the work back without a PR, and the card is still open.
@MainActor
final class YourTurnTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-turn-\(UUID()).json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private let board = Board(name: "Work", columns: Board.projectColumns())

    private func pr(_ state: String?) -> PullRequestRef {
        PullRequestRef(number: 1, url: "https://github.com/o/r/pull/1", state: state)
    }

    private func card(_ role: ColumnRole = .inProgress, _ configure: (inout CardAgent) -> Void = { _ in }) -> Card {
        var a = CardAgent(threadID: "t-1", status: .completed)
        configure(&a)
        var c = Card(boardID: board.id, columnID: board.column(for: role)!.id, title: "Push the branch")
        c.agent = a
        return c
    }

    func testFinishedWithoutPRIsYourTurn() {
        XCTAssertTrue(board.awaitsUser(card()))
        XCTAssertTrue(board.awaitsUser(card { $0.status = .idle }))
        XCTAssertTrue(board.awaitsUser(card(.review)))
        XCTAssertTrue(board.needsUser(card()))
        XCTAssertEqual(card().agent?.displayState(awaitingUser: true), "Your turn")
    }

    func testOpenOrUnknownPRIsNotYourTurn() {
        XCTAssertFalse(board.awaitsUser(card { $0.pullRequests = [self.pr("open")] }))
        XCTAssertFalse(board.awaitsUser(card { $0.pullRequests = [self.pr(nil)] }), "A PR whose state isn't known yet")
    }

    func testMergedPRIsNotYourTurn() {
        XCTAssertFalse(board.awaitsUser(card { $0.pullRequests = [self.pr("merged")] }))
        XCTAssertFalse(board.awaitsUser(card { $0.pullRequests = [self.pr("merged"), self.pr("closed")] }))
    }

    func testOnlyClosedPRsIsYourTurn() {
        XCTAssertTrue(board.awaitsUser(card { $0.pullRequests = [self.pr("closed")] }))
    }

    func testSettledIsNotYourTurn() {
        XCTAssertFalse(board.awaitsUser(card { $0.settled = true }))
    }

    func testRunningOrBackgroundWorkIsNotYourTurn() {
        XCTAssertFalse(board.awaitsUser(card { $0.status = .running }))
        XCTAssertFalse(board.awaitsUser(card { $0.status = .starting }))
        XCTAssertFalse(board.awaitsUser(card { $0.backgroundWork = "Watching PR #1" }))
    }

    func testFailedOrStoppedKeepTheirStates() {
        for s: AgentStatus in [.failed, .interrupted, .cancelled, .rolledBack, .missing, .unknown] {
            XCTAssertFalse(board.awaitsUser(card { $0.status = s }), "\(s)")
        }
    }

    func testDoneOrCanceledColumnIsNotYourTurn() {
        XCTAssertFalse(board.awaitsUser(card(.done)))
        var b = board
        b.columns.append(BoardColumn(name: "Canceled", role: .canceled))
        var c = card()
        c.columnID = b.column(for: .canceled)!.id
        XCTAssertFalse(b.awaitsUser(c))
    }

    func testNeedsInputTakesPrecedence() {
        let c = card { $0.pendingRequestCount = 1 }
        XCTAssertFalse(board.awaitsUser(c))
        XCTAssertTrue(board.needsUser(c))
        XCTAssertEqual(c.agent?.displayState(awaitingUser: true), "Needs input")
        XCTAssertFalse(board.awaitsUser(card { $0.waitingRequest = "Sign in to GitHub" }))
        XCTAssertFalse(board.awaitsUser(card { $0.status = .waiting }))
    }

    func testNeedsYouCountListsInputFirst() {
        let turn = card()
        let input = card { $0.pendingRequestCount = 1 }
        let running = card { $0.status = .running }
        let done = card(.done)
        let withPR = card { $0.pullRequests = [self.pr("open")] }
        let waiting = board.cardsNeedingUser([turn, running, input, done, withPR])
        XCTAssertEqual(waiting.map(\.id), [input.id, turn.id], "Needs you: input first, then your turn")
    }

    func testStoreCountsYourTurnAcrossBoards() throws {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Work", columns: Board.projectColumns()))
        let doing = try XCTUnwrap(b.column(for: .inProgress))
        let done = try XCTUnwrap(b.column(for: .done))
        let open = try XCTUnwrap(store.addCard(title: "Open", boardID: b.id, columnID: doing.id))
        let closed = try XCTUnwrap(store.addCard(title: "Closed", boardID: b.id, columnID: done.id))
        store.setAgent(CardAgent(threadID: "t-1", status: .completed), for: open.id)
        store.setAgent(CardAgent(threadID: "t-2", status: .completed), for: closed.id)
        XCTAssertTrue(store.awaitsUser(try XCTUnwrap(store.card(open.id))))
        XCTAssertFalse(store.awaitsUser(try XCTUnwrap(store.card(closed.id))))
        XCTAssertEqual(store.cardsNeedingUser.map(\.id), [open.id])
        XCTAssertTrue(store.cardsNeedingInput.isEmpty)
    }
}
