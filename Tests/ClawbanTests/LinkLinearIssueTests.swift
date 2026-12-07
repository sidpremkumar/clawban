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

    // MARK: Personal boards

    /// A card on a personal board ("Misc"), in Doing, with an agent working in the board's T3 project.
    private func personalCard(boardT3: T3Link? = nil) throws -> (Board, Card) {
        var b = Board(name: "Misc", columns: Board.personalColumns())
        b.t3 = boardT3
        let board = store.addBoard(b)
        let doing = try XCTUnwrap(board.column(for: .inProgress)).id
        var c = try XCTUnwrap(store.addCard(title: "Chores", boardID: board.id, columnID: doing, notes: "my notes",
                                            priority: .high))
        c.labels = ["home"]
        c.agent = CardAgent(threadID: "thread-1", status: .running)
        c.prLabels = ["agent"]
        store.updateCard(c)
        return (board, try XCTUnwrap(store.card(c.id)))
    }

    func testPersonalBoardLinkAddsReferenceAndKeepsDetails() throws {
        let (board, card) = try personalCard()
        XCTAssertTrue(card.canLinkLinearIssue)
        try store.linkLinearIssue(cardID: card.id, issue: issue(dueDate: "2026-12-31"), useTicketTitle: false)
        let linked = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(linked.importedFrom?.issueID, "issue-1")
        XCTAssertEqual(linked.linearIssue?.identifier, "PLA-1745", "Chip, Open/Copy and ⌘K use linearIssue")
        XCTAssertEqual(linked.linearIssue?.url, "https://linear.app/acme/issue/PLA-1745/slug")
        XCTAssertNil(linked.linear, "Nothing syncs on a personal board")
        XCTAssertFalse(linked.dirty)
        XCTAssertFalse(AppStore.syncs(linked, board))
        XCTAssertFalse(linked.canLinkLinearIssue)
        XCTAssertEqual(linked.boardID, board.id)
        XCTAssertEqual(linked.columnID, card.columnID, "Keeps its column")
        XCTAssertEqual(linked.notes, "my notes")
        XCTAssertEqual(linked.priority, .high)
        XCTAssertEqual(linked.labels, ["home"])
        XCTAssertNil(linked.dueDate)
        XCTAssertEqual(linked.title, "Chores")
        XCTAssertEqual(linked.agent?.threadID, "thread-1")
    }

    func testPersonalBoardTitleFollowsCheckbox() throws {
        let (_, card) = try personalCard()
        var c = card
        c.titleFollowsThread = true
        store.updateCard(c)
        try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: true)
        let linked = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(linked.title, "Ticket title")
        XCTAssertNil(linked.titleFollowsThread)
        XCTAssertEqual(linked.notes, "my notes")
    }

    func testPersonalBoardDuplicates() throws {
        // A synced copy elsewhere doesn't block a reference here.
        let platform = linearBoard()
        let synced = try localCard(on: platform)
        try store.linkLinearIssue(cardID: synced.id, issue: issue(), useTicketTitle: false)
        let (board, card) = try personalCard()
        XCTAssertNoThrow(try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: false))
        // A second reference on the same personal board is refused.
        let col = try XCTUnwrap(board.columns.first).id
        let second = try XCTUnwrap(store.addCard(title: "Second", boardID: board.id, columnID: col))
        assertRefused({ try store.linkLinearIssue(cardID: second.id, issue: issue(), useTicketTitle: true) },
                      containing: "already on this board")
        XCTAssertNil(store.card(second.id)?.linearIssue)
        XCTAssertEqual(store.card(second.id)?.title, "Second")
    }

    func testMoveToLinearBoardSyncsAndKeepsAgent() throws {
        let project = T3Link(projectID: "p-misc", projectTitle: "misc", workspaceRoot: "/nonexistent/misc")
        let (personal, card) = try personalCard(boardT3: project)
        let platform = linearBoard()
        // A personal copy of the issue elsewhere doesn't block the move.
        let other = store.addBoard(Board(name: "Notes", columns: Board.personalColumns()))
        _ = try store.importLinearIssue(issue(), boardID: other.id)

        try store.linkLinearIssue(cardID: card.id, issue: issue(dueDate: "2026-12-31"), useTicketTitle: false,
                                  moveTo: platform.id)
        let moved = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(moved.boardID, platform.id)
        XCTAssertEqual(moved.columnID, platform.columns.first { $0.linearStateID == "s-prog" }?.id, "The issue's status column")
        XCTAssertEqual(moved.linear?.issueID, "issue-1")
        XCTAssertNil(moved.importedFrom)
        XCTAssertFalse(moved.dirty, "Linking pushes nothing")
        XCTAssertFalse(moved.isLocalOnly)
        XCTAssertTrue(AppStore.syncs(moved, store.board(platform.id)))
        XCTAssertEqual(moved.notes, "From Linear")
        XCTAssertEqual(moved.priority, Priority(rawValue: 2))
        XCTAssertEqual(moved.labels, ["bug"])
        XCTAssertEqual(moved.dueDate, LinearDates.fromDay("2026-12-31"))
        XCTAssertEqual(moved.title, "Chores")
        XCTAssertEqual(moved.agent?.threadID, "thread-1")
        XCTAssertEqual(moved.agent?.status, .running)
        XCTAssertEqual(moved.prLabels, ["agent"])
        XCTAssertEqual(moved.t3, project, "The agent keeps the project it was started in")
        XCTAssertTrue(store.cards(in: personal.id).isEmpty)
        XCTAssertEqual(store.cards(in: platform.id).map(\.id), [card.id])
    }

    func testMoveRefusesIssueSyncedOnTargetBoard() throws {
        let platform = linearBoard()
        let synced = try localCard(on: platform, title: "Already here")
        try store.linkLinearIssue(cardID: synced.id, issue: issue(), useTicketTitle: false)
        let (personal, card) = try personalCard()
        XCTAssertEqual(store.cardSyncing(issueID: "issue-1", except: card.id)?.id, synced.id)
        assertRefused({ try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: true, moveTo: platform.id) },
                      containing: "already on \"Platform\"")
        let unchanged = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(unchanged.boardID, personal.id)
        XCTAssertEqual(unchanged.columnID, card.columnID)
        XCTAssertNil(unchanged.linearIssue)
        XCTAssertEqual(unchanged.title, "Chores")
        XCTAssertEqual(unchanged.notes, "my notes")
    }

    func testMoveRefusesNonLinearTarget() throws {
        let (_, card) = try personalCard()
        let other = store.addBoard(Board(name: "Home", columns: Board.personalColumns()))
        assertRefused({ try store.linkLinearIssue(cardID: card.id, issue: issue(), useTicketTitle: true, moveTo: other.id) },
                      containing: "isn't a Linear board")
        XCTAssertNil(store.card(card.id)?.linearIssue)
    }

    func testSyncingBoardLookup() {
        func board(_ name: String, team: String, project: String? = nil) -> Board {
            Board(name: name, columns: [], linear: LinearLink(teamID: team, teamKey: "K", teamName: team, projectID: project))
        }
        let personal = Board(name: "Misc", columns: Board.personalColumns())
        let design = board("Design", team: "design")
        let platform = board("Platform", team: "t")
        let infra = board("Infra", team: "t", project: "p1")
        let other = board("Other", team: "t", project: "p2")
        let boards = [personal, design, platform, infra, other]
        XCTAssertEqual(AppStore.syncingBoard(for: issue(), in: boards)?.name, "Platform", "Team-wide board; not other projects")
        XCTAssertEqual(AppStore.syncingBoard(for: issue(project: "p1"), in: boards)?.name, "Infra", "The project's board wins")
        XCTAssertEqual(AppStore.syncingBoard(for: issue(project: "p3"), in: boards)?.name, "Platform")
        XCTAssertEqual(AppStore.syncingBoard(for: issue(project: "p2"), in: [personal, other])?.name, "Other")
        XCTAssertNil(AppStore.syncingBoard(for: issue(project: "p1"), in: [personal, other]), "Wrong project")
        XCTAssertNil(AppStore.syncingBoard(for: issue(team: "nope"), in: boards), "No board of the team")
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
