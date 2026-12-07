import XCTest
@testable import Clawban

/// "Link Linear Ticket…": attaching an existing issue to a card that has none. No network: issues are built here.
@MainActor
final class LinkLinearIssueTests: XCTestCase {
    private var fileURL: URL!
    private var store: AppStore!

    override func setUp() async throws {
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-link-\(UUID()).json")
        store = AppStore(fileURL: fileURL)
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: fileURL)
    }

    private func issue(id: String = "issue-1", identifier: String = "PLA-1745", title: String = "Ticket title",
                       description: String? = "From Linear", team: String = "t", state: String = "s-prog",
                       project: String? = nil, dueDate: String? = nil) -> LinearIssueDetail {
        var json: [String: Any] = [
            "id": id, "identifier": identifier, "title": title, "priority": 2,
            "url": "https://linear.app/acme/issue/\(identifier)/slug", "updatedAt": "2026-12-01T10:00:00.000Z",
            "state": ["id": state, "name": "In Progress", "type": "started"],
            "team": ["id": team, "key": "PLA", "name": team == "t" ? "Platform" : "Design"],
            "labels": ["nodes": [["name": "bug"]]],
        ]
        if let description { json["description"] = description }
        if let project { json["project"] = ["id": project] }
        if let dueDate { json["dueDate"] = dueDate }
        let data = try! JSONSerialization.data(withJSONObject: json)
        return try! JSONDecoder().decode(LinearIssueDetail.self, from: data)
    }

    private let states = [
        LinearState(id: "s-todo", name: "Todo", type: "unstarted", position: 1, color: nil),
        LinearState(id: "s-prog", name: "In Progress", type: "started", position: 2, color: nil),
        LinearState(id: "s-done", name: "Done", type: "completed", position: 3, color: nil),
    ]

    private func linearBoard(_ name: String = "Platform", projectID: String? = nil) -> Board {
        let sync = LinearSync(store: store)
        let b = store.addBoard(Board(name: name, columns: [],
                                     linear: LinearLink(teamID: "t", teamKey: "PLA", teamName: "Platform",
                                                        projectID: projectID, projectName: projectID.map { _ in "Infra" })))
        sync.reconcileColumns(boardID: b.id, states: states)
        return store.board(b.id)!
    }

    /// A local-only card in To Do, like a T3 session started with "Create Linear ticket" off.
    private func localCard(on board: Board, title: String = "My session", notes: String = "the prompt") throws -> Card {
        let col = try XCTUnwrap(board.columns.first { $0.linearStateID == "s-todo" }).id
        var c = try XCTUnwrap(store.addCard(title: title, boardID: board.id, columnID: col, notes: notes, localOnly: true))
        c.titleFollowsThread = true
        store.updateCard(c)
        return try XCTUnwrap(store.card(c.id))
    }

    private func assertRefused(_ body: () throws -> Void, containing text: String,
                               file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertThrowsError(try body(), file: file, line: line) { error in
            XCTAssertTrue(error.localizedDescription.contains(text),
                          "\"\(error.localizedDescription)\" should mention \"\(text)\"", file: file, line: line)
        }
    }

    // MARK: Linking

    func testLinkSetsIssueClearsLocalOnlyAndStaysClean() throws {
        let board = linearBoard()
        let card = try localCard(on: board)
        XCTAssertTrue(card.isLocalOnly)
        XCTAssertFalse(card.dirty)

        try store.linkLinearIssue(cardID: card.id, issue: issue(dueDate: "2026-12-31"), useTicketTitle: true)
        let linked = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(linked.linear?.issueID, "issue-1")
        XCTAssertEqual(linked.linear?.identifier, "PLA-1745")
        XCTAssertEqual(linked.linear?.url, "https://linear.app/acme/issue/PLA-1745/slug")
        XCTAssertEqual(linked.linear?.remoteUpdatedAt, LinearDates.parse("2026-12-01T10:00:00.000Z"))
        XCTAssertFalse(linked.isLocalOnly)
        XCTAssertNil(linked.localOnly)
        XCTAssertFalse(linked.dirty, "Linking pushes nothing")
        XCTAssertTrue(AppStore.syncs(linked, board))
        // The card mirrors the issue, so a later push doesn't overwrite Linear with stale local fields.
        XCTAssertEqual(linked.notes, "From Linear")
        XCTAssertEqual(linked.priority, Priority(rawValue: 2))
        XCTAssertEqual(linked.labels, ["bug"])
        XCTAssertEqual(linked.dueDate, LinearDates.fromDay("2026-12-31"))
        XCTAssertEqual(linked.columnID, board.columns.first { $0.linearStateID == "s-prog" }?.id, "Moves to the issue's status")
        XCTAssertEqual(store.cards(in: board.id).count, 1)
    }

    func testPullAfterLinkDoesNotAddASecondCard() throws {
        let board = linearBoard()
        let card = try localCard(on: board)
        try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: false)
        let remote = LinearIssue(id: "issue-1", identifier: "PLA-1745", title: "Ticket title", description: "From Linear",
                                 priority: 2, url: "https://linear.app/acme/issue/PLA-1745/slug",
                                 updatedAt: "2026-12-01T10:00:00.000Z", state: .init(id: "s-prog"))
        LinearSync(store: store).pull(boardID: board.id, issues: [remote])
        XCTAssertEqual(store.cards(in: board.id).count, 1)
        XCTAssertEqual(store.card(card.id)?.title, "My session", "Unchanged issue: the pull leaves the kept title alone")
    }

    func testUseTicketTitle() throws {
        let board = linearBoard()
        let card = try localCard(on: board)
        try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: true)
        let linked = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(linked.title, "Ticket title")
        XCTAssertNil(linked.titleFollowsThread, "The thread's title mustn't replace (and push over) the ticket's")
        XCTAssertFalse(linked.dirty)
    }

    func testKeepCardTitle() throws {
        let board = linearBoard()
        let card = try localCard(on: board)
        try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: false)
        let linked = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(linked.title, "My session")
        XCTAssertEqual(linked.titleFollowsThread, true)
        XCTAssertFalse(linked.dirty, "The kept title isn't pushed")
    }

    // MARK: Refusals

    func testDuplicateOnSameBoardRefused() throws {
        let board = linearBoard()
        let first = try localCard(on: board, title: "First")
        let second = try localCard(on: board, title: "Second")
        try store.linkLinearIssue(cardID: first.id, issue: issue(), useTicketTitle: false)
        assertRefused({ try store.linkLinearIssue(cardID: second.id, issue: issue(), useTicketTitle: false) },
                      containing: "already on this board")
        XCTAssertNil(store.card(second.id)?.linear)
        XCTAssertTrue(store.card(second.id)?.isLocalOnly == true)
    }

    func testDuplicateOnAnotherBoardRefused() throws {
        let other = linearBoard("Other")
        let synced = try localCard(on: other, title: "Elsewhere")
        try store.linkLinearIssue(cardID: synced.id, issue: issue(), useTicketTitle: false)
        let board = linearBoard()
        let card = try localCard(on: board)
        assertRefused({ try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: false) },
                      containing: "already syncs on \"Other\"")
        XCTAssertNil(store.card(card.id)?.linear)
    }

    func testNonLinearBoardRefused() throws {
        let board = store.addBoard(Board(name: "Home", columns: Board.personalColumns()))
        let col = try XCTUnwrap(board.columns.first).id
        let card = try XCTUnwrap(store.addCard(title: "Chores", boardID: board.id, columnID: col))
        assertRefused({ try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: true) },
                      containing: "Only cards on a Linear board")
        XCTAssertNil(store.card(card.id)?.linear)
        XCTAssertEqual(store.card(card.id)?.title, "Chores")
    }

    func testCardWithIssueRefused() throws {
        let board = linearBoard()
        let card = try localCard(on: board)
        try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: false)
        assertRefused({
            try store.linkLinearIssue(cardID: card.id, issue: issue(id: "issue-2", identifier: "PLA-2"), useTicketTitle: true)
        }, containing: "already linked to PLA-1745")
        XCTAssertEqual(store.card(card.id)?.linear?.issueID, "issue-1")
    }

    func testWrongTeamRefused() throws {
        let board = linearBoard()
        let card = try localCard(on: board)
        assertRefused({ try store.linkLinearIssue(cardID: card.id, issue: issue(team: "design"), useTicketTitle: true) },
                      containing: "is in team Design")
        let unchanged = try XCTUnwrap(store.card(card.id))
        XCTAssertNil(unchanged.linear)
        XCTAssertTrue(unchanged.isLocalOnly)
        XCTAssertEqual(unchanged.title, "My session")
    }

    func testWrongProjectRefused() throws {
        let board = linearBoard(projectID: "p1")
        let card = try localCard(on: board)
        assertRefused({ try store.linkLinearIssue(cardID: card.id, issue: issue(project: "p2"), useTicketTitle: true) },
                      containing: "isn't in this board's project")
        XCTAssertNoThrow(try store.linkLinearIssue(cardID: card.id, issue: issue(project: "p1"), useTicketTitle: true))
    }

    func testSearchHitScope() {
        let link = LinearLink(teamID: "t", teamKey: "PLA", teamName: "Platform", projectID: "p1", projectName: "Infra")
        func hit(team: String?, project: String?) -> LinearIssueHit {
            LinearIssueHit(id: "i", identifier: "PLA-1", title: "x", state: nil,
                           team: team.map { .init(id: $0) }, project: project.map { .init(id: $0) })
        }
        XCTAssertTrue(LinearImport.inScope(hit(team: "t", project: "p1"), link))
        XCTAssertFalse(LinearImport.inScope(hit(team: "other", project: "p1"), link))
        XCTAssertFalse(LinearImport.inScope(hit(team: "t", project: "p2"), link))
        XCTAssertFalse(LinearImport.inScope(hit(team: "t", project: nil), link))
        XCTAssertTrue(LinearImport.inScope(hit(team: nil, project: nil), link), "No scope info: checked again on link")
    }

    // MARK: Parsing

    func testParserHandlesIdentifierAndURL() {
        XCTAssertEqual(LinearImport.parseReference("PLA-1745"), "PLA-1745")
        XCTAssertEqual(LinearImport.parseReference("pla-1745"), "PLA-1745")
        XCTAssertEqual(LinearImport.parseReference("https://linear.app/acme/issue/PLA-1745/link-the-card"), "PLA-1745")
        XCTAssertNil(LinearImport.parseReference("link the card"))
    }
}
