import XCTest
@testable import Clawban

@MainActor
final class SyncTests: XCTestCase {
    private func tempStore() -> AppStore {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-\(UUID()).json")
        return AppStore(fileURL: url)
    }

    private func issue(_ id: String, title: String, state: String, updated: String, priority: Int = 0) -> LinearIssue {
        let json = """
        {"id":"\(id)","identifier":"ENG-\(id)","title":"\(title)","description":null,"priority":\(priority),
         "url":"https://linear.app/acme/issue/ENG-\(id)/x","updatedAt":"\(updated)","dueDate":"2026-12-25",
         "sortOrder":1,"archivedAt":null,"state":{"id":"\(state)"},"project":null,"labels":{"nodes":[{"name":"bug"}]}}
        """
        return try! JSONDecoder().decode(LinearIssue.self, from: Data(json.utf8))
    }

    private let states = [
        LinearState(id: "s-todo", name: "Todo", type: "unstarted", position: 1, color: "#aaaaaa"),
        LinearState(id: "s-prog", name: "In Progress", type: "started", position: 2, color: "#ffcc00"),
        LinearState(id: "s-rev", name: "In Review", type: "started", position: 3, color: "#00ccff"),
        LinearState(id: "s-done", name: "Done", type: "completed", position: 4, color: "#5e6ad2"),
        LinearState(id: "s-cxl", name: "Canceled", type: "canceled", position: 5, color: "#999999"),
    ]

    private func linearBoard(_ store: AppStore, _ sync: LinearSync) -> Board {
        let b = store.addBoard(Board(name: "Eng", columns: [],
                                     linear: LinearLink(teamID: "t", teamKey: "ENG", teamName: "Eng")))
        sync.reconcileColumns(boardID: b.id, states: states)
        return store.board(b.id)!
    }

    func testColumnsMirrorStates() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        XCTAssertEqual(board.columns.map(\.name), ["Todo", "In Progress", "In Review", "Done", "Canceled"])
        XCTAssertEqual(board.columns.map(\.role), [.todo, .inProgress, .review, .done, .canceled])
        XCTAssertTrue(board.columns.last!.hidden)
        // Renaming a state keeps the column id.
        let before = board.columns[0].id
        var renamed = states
        renamed[0].name = "To do"
        sync.reconcileColumns(boardID: board.id, states: renamed)
        XCTAssertEqual(store.board(board.id)!.columns[0].id, before)
        XCTAssertEqual(store.board(board.id)!.columns[0].name, "To do")
    }

    func testPullInsertsUpdatesAndRemoves() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)

        sync.pull(boardID: board.id, issues: [
            issue("1", title: "First", state: "s-todo", updated: "2026-12-01T10:00:00.000Z", priority: 2),
            issue("2", title: "Second", state: "s-prog", updated: "2026-12-01T10:00:00.000Z"),
        ])
        var cards = store.cards(in: board.id)
        XCTAssertEqual(cards.count, 2)
        let first = cards.first { $0.linear?.identifier == "ENG-1" }!
        XCTAssertEqual(first.priority, .high)
        XCTAssertEqual(first.labels, ["bug"])
        XCTAssertEqual(first.columnID, board.columns[0].id)
        XCTAssertEqual(LinearDates.day(first.dueDate), "2026-12-25")

        // Newer remote edit moves the card; issue 2 disappeared from scope.
        sync.pull(boardID: board.id, issues: [
            issue("1", title: "First (renamed)", state: "s-done", updated: "2026-12-02T10:00:00.000Z"),
        ])
        cards = store.cards(in: board.id)
        XCTAssertEqual(cards.count, 1)
        XCTAssertEqual(cards[0].title, "First (renamed)")
        XCTAssertEqual(cards[0].columnID, board.columns[3].id)
    }

    func testDirtyCardsAreNotOverwritten() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "Remote", state: "s-todo", updated: "2026-12-01T10:00:00.000Z")])
        var card = store.cards(in: board.id)[0]
        card.title = "Local edit"
        store.updateCard(card)
        XCTAssertTrue(store.card(card.id)!.dirty)

        sync.pull(boardID: board.id, issues: [issue("1", title: "Remote 2", state: "s-todo", updated: "2026-12-03T10:00:00.000Z")])
        XCTAssertEqual(store.card(card.id)!.title, "Local edit")
    }

    func testMoveAndDeleteMarkLinearCards() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-todo", updated: "2026-12-01T10:00:00.000Z")])
        let card = store.cards(in: board.id)[0]
        store.moveCard(card.id, toColumn: board.columns[1].id)
        XCTAssertTrue(store.card(card.id)!.dirty)
        store.deleteCard(card.id)
        XCTAssertTrue(store.card(card.id)!.pendingArchive)
        XCTAssertTrue(store.cards(in: board.id).isEmpty)
    }

    func testPersonalBoardOrdering() {
        let store = tempStore()
        let b = store.addBoard(Board(name: "Home", columns: Board.personalColumns()))
        let col = b.columns[0].id
        let a = store.addCard(title: "a", boardID: b.id, columnID: col)!
        let c = store.addCard(title: "c", boardID: b.id, columnID: col)!
        let bb = store.addCard(title: "b", boardID: b.id, columnID: col)!
        store.moveCard(bb.id, toColumn: col, before: c.id)
        XCTAssertEqual(store.cards(in: b.id, column: col).map(\.title), ["a", "b", "c"])
        XCTAssertFalse(store.card(a.id)!.dirty)
    }

    func testBranchNameUsesLinearIdentifier() {
        var card = Card(boardID: UUID(), columnID: UUID(), title: "Fix the Login page!")
        card.linear = CardLinear(issueID: "x", identifier: "ENG-42", url: "")
        XCTAssertEqual(AgentMonitor.branchName(for: card), "clawban/eng-42-fix-the-login-page")
    }

    // MARK: Column order

    private func names(_ store: AppStore, _ id: UUID) -> [String] { store.board(id)!.columns.map(\.name) }

    func testReorderedColumnsSurviveReconcile() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        // Put In Review after Done.
        store.moveColumns(boardID: board.id, from: [2], to: 4)
        XCTAssertEqual(names(store, board.id), ["Todo", "In Progress", "Done", "In Review", "Canceled"])
        let ids = store.board(board.id)!.columns.map(\.id)
        var recolored = states
        recolored[2].color = "#123456"
        sync.reconcileColumns(boardID: board.id, states: recolored)
        XCTAssertEqual(names(store, board.id), ["Todo", "In Progress", "Done", "In Review", "Canceled"])
        XCTAssertEqual(store.board(board.id)!.columns.map(\.id), ids)
        XCTAssertEqual(store.board(board.id)!.columns[3].colorHex, "#123456")
    }

    func testNewStateGoesAfterItsLinearPredecessor() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        // User order: Todo, Done, In Progress, In Review, Canceled.
        store.moveColumns(boardID: board.id, from: [3], to: 1)
        XCTAssertEqual(names(store, board.id), ["Todo", "Done", "In Progress", "In Review", "Canceled"])
        var more = states
        more.insert(LinearState(id: "s-qa", name: "QA", type: "started", position: 3.5, color: "#00ff00"), at: 3)
        more.insert(LinearState(id: "s-tri", name: "Triage", type: "triage", position: 0, color: "#ff0000"), at: 0)
        more.insert(LinearState(id: "s-merge", name: "Merging", type: "started", position: 3.7, color: "#0000ff"), at: 5)
        sync.reconcileColumns(boardID: board.id, states: more)
        XCTAssertEqual(names(store, board.id),
                       ["Triage", "Todo", "Done", "In Progress", "In Review", "QA", "Merging", "Canceled"])
    }

    func testRemovedStateIsDropped() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        store.moveColumns(boardID: board.id, from: [2], to: 0)
        let review = store.board(board.id)!.columns[0].id
        let card = store.addCard(title: "R", boardID: board.id, columnID: review)!
        sync.reconcileColumns(boardID: board.id, states: states.filter { $0.id != "s-rev" })
        XCTAssertEqual(names(store, board.id), ["Todo", "In Progress", "Done", "Canceled"])
        XCTAssertEqual(store.card(card.id)!.columnID, store.board(board.id)!.columns[0].id)
    }

    func testMoveColumnSkipsHiddenAndStopsAtEnds() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        let cols = board.columns
        let (todo, review, done, canceled) = (cols[0].id, cols[2].id, cols[3].id, cols[4].id)
        // Canceled is hidden, so Done is the last shown column.
        XCTAssertFalse(store.canMoveColumn(boardID: board.id, columnID: done, by: 1))
        XCTAssertFalse(store.moveColumn(boardID: board.id, columnID: done, by: 1))
        XCTAssertFalse(store.moveColumn(boardID: board.id, columnID: todo, by: -1))
        XCTAssertFalse(store.moveColumn(boardID: board.id, columnID: canceled, by: -1))
        XCTAssertEqual(names(store, board.id), ["Todo", "In Progress", "In Review", "Done", "Canceled"])

        XCTAssertTrue(store.moveColumn(boardID: board.id, columnID: review, by: 1))
        XCTAssertEqual(names(store, board.id), ["Todo", "In Progress", "Done", "In Review", "Canceled"])
        XCTAssertTrue(store.moveColumn(boardID: board.id, columnID: todo, by: 1))
        XCTAssertEqual(names(store, board.id), ["In Progress", "Todo", "Done", "In Review", "Canceled"])
        XCTAssertTrue(store.moveColumn(boardID: board.id, columnID: review, by: -3))
        XCTAssertEqual(names(store, board.id), ["In Review", "In Progress", "Todo", "Done", "Canceled"])

        // With Done also off screen, moving Todo right steps past it to the end.
        store.moveColumns(boardID: board.id, from: [0], to: 5)
        XCTAssertEqual(names(store, board.id), ["In Progress", "Todo", "Done", "Canceled", "In Review"])
        let shown = Set(store.board(board.id)!.columns.filter { $0.id != done && !$0.hidden }.map(\.id))
        XCTAssertTrue(store.moveColumn(boardID: board.id, columnID: todo, by: 1, among: shown))
        XCTAssertEqual(names(store, board.id), ["In Progress", "Done", "Canceled", "In Review", "Todo"])
        XCTAssertFalse(store.canMoveColumn(boardID: board.id, columnID: todo, by: 1, among: shown))
    }

    func testColumnMovesDoNotDirtyCardsOrTriggerSync() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-todo", updated: "2026-12-01T10:00:00.000Z")])
        var pinged = false
        store.onLocalLinearChange = { pinged = true }
        store.moveColumn(boardID: board.id, columnID: board.columns[0].id, by: 1)
        store.moveColumns(boardID: board.id, from: [3], to: 0)
        XCTAssertFalse(pinged)
        XCTAssertTrue(store.cards(in: board.id).allSatisfy { !$0.dirty })
    }

    func testColumnOrderMapsShownIndexToFullList() {
        let (a, b, h, c, d) = (UUID(), UUID(), UUID(), UUID(), UUID())
        let all = [a, b, h, c, d]          // h is hidden
        let shown = [a, b, c, d]
        func apply(_ m: (from: Int, to: Int)?) -> [UUID] {
            var x = all
            if let m { x.move(fromOffsets: [m.from], toOffset: m.to) }
            return x
        }
        // Right: lands just after the shown column it passes, before the hidden one.
        XCTAssertEqual(apply(ColumnOrder.moveOffsets(all: all, shown: shown, moving: a, to: 1)), [b, a, h, c, d])
        // Right past the hidden one's neighbour: hidden stays between b and c.
        XCTAssertEqual(apply(ColumnOrder.moveOffsets(all: all, shown: shown, moving: a, to: 2)), [b, h, c, a, d])
        XCTAssertEqual(apply(ColumnOrder.moveOffsets(all: all, shown: shown, moving: a, to: 3)), [b, h, c, d, a])
        // Left: lands just before the shown column it passes.
        XCTAssertEqual(apply(ColumnOrder.moveOffsets(all: all, shown: shown, moving: d, to: 2)), [a, b, h, d, c])
        XCTAssertEqual(apply(ColumnOrder.moveOffsets(all: all, shown: shown, moving: c, to: 1)), [a, c, b, h, d])
        XCTAssertEqual(apply(ColumnOrder.moveOffsets(all: all, shown: shown, moving: d, to: 0)), [d, a, b, h, c])
        // Out of range clamps; no move and unshown columns give nil.
        XCTAssertEqual(apply(ColumnOrder.moveOffsets(all: all, shown: shown, moving: b, to: 99)), [a, h, c, d, b])
        XCTAssertNil(ColumnOrder.moveOffsets(all: all, shown: shown, moving: b, to: 1))
        XCTAssertNil(ColumnOrder.moveOffsets(all: all, shown: shown, moving: a, to: -5))
        XCTAssertNil(ColumnOrder.moveOffsets(all: all, shown: shown, moving: h, to: 0))
        XCTAssertNil(ColumnOrder.moveOffsets(all: all, shown: [a], moving: a, to: 1))
    }

    func testMoveColumnToShownIndex() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        let cols = board.columns
        // "Show Done" off: Done and (hidden) Canceled are off screen.
        let shown = Set(cols.filter { $0.role != .done && $0.role != .canceled }.map(\.id))
        XCTAssertTrue(store.moveColumn(boardID: board.id, columnID: cols[0].id, toShownIndex: 2, among: shown))
        XCTAssertEqual(names(store, board.id), ["In Progress", "In Review", "Todo", "Done", "Canceled"])
        XCTAssertFalse(store.moveColumn(boardID: board.id, columnID: cols[0].id, toShownIndex: 2, among: shown))
        XCTAssertTrue(store.moveColumn(boardID: board.id, columnID: cols[2].id, toShownIndex: 0, among: shown))
        XCTAssertEqual(names(store, board.id), ["In Review", "In Progress", "Todo", "Done", "Canceled"])
    }
}

final class T3WaitingRequestsTests: XCTestCase {
    func testSecretRequestTitle() {
        let row = #"{"type":"secret_request","status":"waiting","title":"Red Team login: open, approve, then type \"done\""}"#
        let w = T3WaitingRequests.summarize([row])
        XCTAssertEqual(w.count, 1)
        XCTAssertEqual(w.title, "Red Team login: open, approve, then type \"done\"")
    }

    func testQuestionFallsBackToFirstQuestion() {
        let row = #"{"type":"user_input_request","title":null,"questions":[{"question":"Which env?"}]}"#
        XCTAssertEqual(T3WaitingRequests.summarize([row]).title, "Which env?")
    }

    func testNothingWaiting() {
        XCTAssertEqual(T3WaitingRequests.summarize([]), T3WaitingRequests.Waiting(count: 0, title: nil))
    }
}

/// A card with auto-move off stays where the user put it when Linear's status changes.
extension SyncTests {
    func testPinnedCardIgnoresLinearStatus() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-prog", updated: "2026-12-01T10:00:00.000Z")])
        let card = store.cards(in: board.id)[0]
        store.setAutoMove(false, cardID: card.id)

        // Linear's GitHub integration marks it Done on merge: the card stays, with the hint.
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-done", updated: "2026-12-02T10:00:00.000Z")])
        var c = store.card(card.id)!
        XCTAssertEqual(c.columnID, board.columns[1].id)
        XCTAssertEqual(c.linear?.pinnedStateID, "s-done")
        XCTAssertEqual(store.pinnedLinearColumn(c)?.name, "Done")
        XCTAssertFalse(c.dirty, "pinning doesn't push the card's column back to Linear on its own")

        // Linear agrees again: the hint goes.
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-prog", updated: "2026-12-03T10:00:00.000Z")])
        c = store.card(card.id)!
        XCTAssertNil(c.linear?.pinnedStateID)
        XCTAssertNil(store.pinnedLinearColumn(c))
    }

    func testTurningAutoMoveBackOnFollowsLinear() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-prog", updated: "2026-12-01T10:00:00.000Z")])
        let card = store.cards(in: board.id)[0]
        store.setAutoMove(false, cardID: card.id)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-done", updated: "2026-12-02T10:00:00.000Z")])

        store.setAutoMove(true, cardID: card.id)
        let c = store.card(card.id)!
        XCTAssertEqual(c.columnID, board.columns[3].id)
        XCTAssertNil(c.linear?.pinnedStateID)
        XCTAssertTrue(c.movesWithAgent)
    }

    func testUserMoveClearsPinHint() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-prog", updated: "2026-12-01T10:00:00.000Z")])
        let card = store.cards(in: board.id)[0]
        store.setAutoMove(false, cardID: card.id)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-done", updated: "2026-12-02T10:00:00.000Z")])

        store.moveCard(card.id, toColumn: board.columns[2].id, byUser: true)
        let c = store.card(card.id)!
        XCTAssertNil(c.linear?.pinnedStateID)
        XCTAssertTrue(c.dirty, "the move goes to Linear")
    }

    func testCardsWithAutoMoveOnStillFollowLinear() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-prog", updated: "2026-12-01T10:00:00.000Z")])
        let card = store.cards(in: board.id)[0]
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-done", updated: "2026-12-02T10:00:00.000Z")])
        XCTAssertEqual(store.card(card.id)!.columnID, board.columns[3].id)
    }
}

/// Each column change records what made it.
extension SyncTests {
    func testMovesRecordWhatMadeThem() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = linearBoard(store, sync)
        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-todo", updated: "2026-12-01T10:00:00.000Z")])
        let card = store.cards(in: board.id)[0]
        XCTAssertNil(card.lastMove, "arriving isn't a move")

        sync.pull(boardID: board.id, issues: [issue("1", title: "A", state: "s-done", updated: "2026-12-02T10:00:00.000Z")])
        var m = store.card(card.id)!.lastMove
        XCTAssertEqual(m?.from, "Todo"); XCTAssertEqual(m?.to, "Done")
        XCTAssertTrue(m?.by.hasPrefix("Linear sync") == true)

        store.moveCard(card.id, toColumn: board.columns[1].id, byUser: true)
        m = store.card(card.id)!.lastMove
        XCTAssertEqual(m?.to, "In Progress"); XCTAssertEqual(m?.by, "you")

        store.moveCard(card.id, toRole: .review, by: "auto-move: its agent opened a PR")
        XCTAssertEqual(store.card(card.id)!.lastMove?.by, "auto-move: its agent opened a PR")
    }
}
