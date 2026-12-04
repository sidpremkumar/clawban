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
}
