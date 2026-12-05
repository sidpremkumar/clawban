import XCTest
@testable import Clawban

@MainActor
final class LinearImportTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-import-\(UUID()).json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private func issue(id: String = "issue-1", identifier: String = "ENG-42", title: String = "Fix the login bug",
                       description: String? = "Steps to reproduce", priority: Int = 2, team: String = "t",
                       state: String = "s-prog", project: String? = nil, comments: [(String, String, String?)]? = nil) -> LinearIssueDetail {
        var json: [String: Any] = [
            "id": id, "identifier": identifier, "title": title, "priority": priority,
            "url": "https://linear.app/acme/issue/\(identifier)/slug", "updatedAt": "2026-12-01T10:00:00.000Z",
            "state": ["id": state, "name": "In Progress", "type": "started"],
            "team": ["id": team, "key": "ENG", "name": team == "t" ? "Eng" : "Design"],
            "labels": ["nodes": [["name": "bug"], ["name": "auth"]]],
        ]
        if let description { json["description"] = description }
        if let project { json["project"] = ["id": project] }
        if let comments {
            json["comments"] = ["nodes": comments.map { body, created, user -> [String: Any] in
                var c: [String: Any] = ["body": body, "createdAt": created]
                if let user { c["user"] = ["name": user] }
                return c
            }]
        }
        let data = try! JSONSerialization.data(withJSONObject: json)
        return try! JSONDecoder().decode(LinearIssueDetail.self, from: data)
    }

    private let states = [
        LinearState(id: "s-todo", name: "Todo", type: "unstarted", position: 1, color: nil),
        LinearState(id: "s-prog", name: "In Progress", type: "started", position: 2, color: nil),
        LinearState(id: "s-done", name: "Done", type: "completed", position: 3, color: nil),
    ]

    private func linearBoard(_ store: AppStore, projectID: String? = nil) -> Board {
        let sync = LinearSync(store: store)
        let b = store.addBoard(Board(name: "Eng", columns: [],
                                     linear: LinearLink(teamID: "t", teamKey: "ENG", teamName: "Eng",
                                                        projectID: projectID, projectName: projectID.map { _ in "Auth" })))
        sync.reconcileColumns(boardID: b.id, states: states)
        return store.board(b.id)!
    }

    private func personalBoard(_ store: AppStore) -> Board {
        store.addBoard(Board(name: "Home", columns: Board.personalColumns()))
    }

    // MARK: Reference parsing

    func testParseReference() {
        XCTAssertEqual(LinearImport.parseReference("ENG-123"), "ENG-123")
        XCTAssertEqual(LinearImport.parseReference("  eng-7 \n"), "ENG-7")
        XCTAssertEqual(LinearImport.parseReference("https://linear.app/acme/issue/PLA-1548/explore-mythos-thing"), "PLA-1548")
        XCTAssertEqual(LinearImport.parseReference("https://linear.app/acme/issue/ENG-9"), "ENG-9")
        XCTAssertEqual(LinearImport.parseReference("linear.app/acme/issue/eng-10/slug?foo=bar#c"), "ENG-10")
        XCTAssertNil(LinearImport.parseReference(""))
        XCTAssertNil(LinearImport.parseReference("login bug"))
        XCTAssertNil(LinearImport.parseReference("ENG-"))
        XCTAssertNil(LinearImport.parseReference("123"))
        XCTAssertNil(LinearImport.parseReference("https://example.com/acme/issue/ENG-1"))
        XCTAssertNil(LinearImport.parseReference("https://linear.app/acme/project/foo"))
    }

    // MARK: Issue → card

    func testLocalBoardMapping() throws {
        let store = AppStore(fileURL: fileURL)
        let board = personalBoard(store)
        let long = String(repeating: "word ", count: 2000)
        let card = try LinearImport.card(from: issue(description: long), board: board, columnID: nil, sortOrder: 3)
        XCTAssertEqual(card.title, "Fix the login bug")
        XCTAssertEqual(card.priority, .high)
        XCTAssertEqual(card.labels, ["bug", "auth"])
        XCTAssertEqual(card.columnID, board.column(for: .todo)?.id)
        XCTAssertEqual(card.sortOrder, 3)
        XCTAssertNil(card.linear)
        XCTAssertEqual(card.importedFrom?.identifier, "ENG-42")
        XCTAssertEqual(card.linearIssue?.issueID, "issue-1")
        XCTAssertFalse(card.dirty)
        XCTAssertLessThan(card.notes.count, LinearImport.notesLimit + 200)
        XCTAssertTrue(card.notes.contains("full description is in Linear: https://linear.app/acme/issue/ENG-42/slug"))

        let review = try XCTUnwrap(board.column(for: .done))
        let placed = try LinearImport.card(from: issue(), board: board, columnID: review.id, sortOrder: 0)
        XCTAssertEqual(placed.columnID, review.id)
        XCTAssertEqual(placed.notes, "Steps to reproduce")
    }

    func testNotesKeepShortTextWhole() {
        XCTAssertEqual(LinearImport.notes("  short  ", url: "u"), "short")
        XCTAssertEqual(LinearImport.notes(nil, url: "u"), "")
        let cut = LinearImport.notes(String(repeating: "a", count: 50), url: "u", limit: 10)
        XCTAssertTrue(cut.hasPrefix("aaaaaaaaaa\n\n…"))
    }

    func testLinearBoardMapping() throws {
        let store = AppStore(fileURL: fileURL)
        let board = linearBoard(store)
        let long = String(repeating: "word ", count: 2000)
        let todo = try XCTUnwrap(board.column(for: .todo))
        let card = try LinearImport.card(from: issue(description: long), board: board, columnID: todo.id, sortOrder: 0)
        XCTAssertEqual(card.linear?.identifier, "ENG-42")
        XCTAssertNil(card.importedFrom)
        XCTAssertFalse(card.dirty)
        XCTAssertEqual(card.columnID, board.columns.first { $0.linearStateID == "s-prog" }?.id, "Goes to the issue state's column")
        XCTAssertEqual(card.notes, long, "Linear boards keep the full description")
        XCTAssertEqual(card.priority, .high)
    }

    func testWrongTeamAndProjectAreRefused() {
        let store = AppStore(fileURL: fileURL)
        let board = linearBoard(store)
        XCTAssertThrowsError(try LinearImport.card(from: issue(team: "other"), board: board, columnID: nil, sortOrder: 0)) {
            XCTAssertTrue($0.localizedDescription.contains("team Design"), $0.localizedDescription)
        }
        let scoped = linearBoard(store, projectID: "p1")
        XCTAssertThrowsError(try LinearImport.card(from: issue(project: "p2"), board: scoped, columnID: nil, sortOrder: 0)) {
            XCTAssertTrue($0.localizedDescription.contains("project"), $0.localizedDescription)
        }
        XCTAssertNoThrow(try LinearImport.card(from: issue(project: "p1"), board: scoped, columnID: nil, sortOrder: 0))
        XCTAssertThrowsError(try store.importLinearIssue(issue(team: "other"), boardID: board.id))
        XCTAssertTrue(store.cards(in: board.id).isEmpty)
    }

    // MARK: Store

    func testImportOnPersonalBoardStaysLocal() throws {
        let store = AppStore(fileURL: fileURL)
        let board = personalBoard(store)
        var changes = 0
        store.onLocalLinearChange = { changes += 1 }
        let outcome = try store.importLinearIssue(issue(), boardID: board.id)
        guard case .added(let card) = outcome else { return XCTFail("Expected a new card") }
        XCTAssertEqual(store.selectedCardID, card.id)
        XCTAssertFalse(store.card(card.id)!.dirty)
        XCTAssertEqual(changes, 0)

        store.deleteCard(card.id)
        XCTAssertNil(store.card(card.id), "Deleting an imported card removes it outright: no pendingArchive")
        XCTAssertEqual(changes, 0, "and never asks the sync engine to archive the issue")
    }

    func testDuplicateImportSelectsExistingCard() throws {
        let store = AppStore(fileURL: fileURL)
        let board = personalBoard(store)
        let first = try store.importLinearIssue(issue(), boardID: board.id).card
        store.selectedCardID = nil
        let again = try store.importLinearIssue(issue(title: "Renamed"), boardID: board.id)
        guard case .existing(let existing) = again else { return XCTFail("Expected the existing card") }
        XCTAssertEqual(existing.id, first.id)
        XCTAssertEqual(store.selectedCardID, first.id)
        XCTAssertEqual(store.cards(in: board.id).count, 1)

        // Another personal board gets its own copy.
        let other = store.addBoard(Board(name: "Other", columns: Board.personalColumns()))
        guard case .added = try store.importLinearIssue(issue(), boardID: other.id) else { return XCTFail("Expected a new card") }
    }

    func testImportOnLinearBoardSyncsButIsNotDirty() throws {
        let store = AppStore(fileURL: fileURL)
        let board = linearBoard(store)
        var changes = 0
        store.onLocalLinearChange = { changes += 1 }
        let card = try store.importLinearIssue(issue(), boardID: board.id).card
        XCTAssertEqual(store.card(card.id)?.linear?.issueID, "issue-1")
        XCTAssertFalse(store.card(card.id)!.dirty)
        XCTAssertEqual(changes, 0)

        // Deleting it archives in Linear; importing again before that sync is refused.
        store.deleteCard(card.id)
        XCTAssertTrue(store.data.cards.first { $0.id == card.id }?.pendingArchive == true)
        XCTAssertThrowsError(try store.importLinearIssue(issue(), boardID: board.id)) {
            XCTAssertTrue($0.localizedDescription.contains("archived"), $0.localizedDescription)
        }
    }

    func testOldCardJSONWithoutImportedFromDecodes() throws {
        let card = Card(boardID: UUID(), columnID: UUID(), title: "Old")
        var object = try XCTUnwrap(JSONSerialization.jsonObject(with: AppStore.encoder.encode(card)) as? [String: Any])
        object.removeValue(forKey: "importedFrom")
        let decoded = try AppStore.decoder.decode(Card.self, from: JSONSerialization.data(withJSONObject: object))
        XCTAssertEqual(decoded.title, "Old")
        XCTAssertNil(decoded.importedFrom)
        XCTAssertNil(decoded.linearIssue)

        var imported = card
        imported.importedFrom = CardLinear(issueID: "i", identifier: "ENG-1", url: "u")
        let roundTrip = try AppStore.decoder.decode(Card.self, from: AppStore.encoder.encode(imported))
        XCTAssertEqual(roundTrip.linearIssue?.identifier, "ENG-1")
    }

    // MARK: Agent prompts

    func testTicketPrompt() {
        let comments = (1...10).map { i in
            ("Comment \(i)", String(format: "2026-11-%02dT09:00:00.000Z", i), i == 10 ? nil : "Ana")
        }
        let p = AgentMonitor.ticketPrompt(issue(comments: comments), extra: "Keep it small.")
        XCTAssertTrue(p.hasPrefix("# ENG-42 Fix the login bug\n\nhttps://linear.app/acme/issue/ENG-42/slug\n\nSteps to reproduce\n\n"), p)
        XCTAssertFalse(p.contains("Comment 2\n"), "Only the latest comments")
        XCTAssertTrue(p.contains("**Ana, 2026-11-03**:\nComment 3"), p)
        XCTAssertTrue(p.contains("**2026-11-10**:\nComment 10"), p)
        XCTAssertEqual(p.components(separatedBy: "Comment ").count - 1, AgentMonitor.ticketPromptComments)
        XCTAssertTrue(p.contains("Keep it small.\n\n---"))
        XCTAssertTrue(p.hasSuffix(AgentMonitor.promptFooter(identifier: "ENG-42")))
        XCTAssertTrue(p.contains("mentions ENG-42"))

        let bare = AgentMonitor.ticketPrompt(issue(description: nil), extra: "  ")
        XCTAssertFalse(bare.contains("## Comments"))
        XCTAssertEqual(bare, "# ENG-42 Fix the login bug\n\nhttps://linear.app/acme/issue/ENG-42/slug\n\n"
                       + AgentMonitor.promptFooter(identifier: "ENG-42"))
    }

    func testImportedCardPromptAndBranchUseIdentifier() throws {
        let store = AppStore(fileURL: fileURL)
        let board = personalBoard(store)
        let card = try store.importLinearIssue(issue(), boardID: board.id).card
        XCTAssertTrue(AgentMonitor.branchName(for: card).hasPrefix("clawban/eng-42-"))
        let p = AgentMonitor.prompt(for: card, board: board, extra: "")
        XCTAssertTrue(p.contains("Linear issue: ENG-42 (https://linear.app/acme/issue/ENG-42/slug)"))
        XCTAssertTrue(p.hasSuffix(AgentMonitor.promptFooter(identifier: "ENG-42")))
    }

    // MARK: MCP

    func testMCPImportTool() async throws {
        let store = AppStore(fileURL: fileURL)
        let board = personalBoard(store)
        let router = ToolRouter(store: store, linear: nil, agents: nil)
        router.opener = { _ in true }
        var fetched: [String] = []
        router.fetchLinearIssue = { id in
            fetched.append(id)
            return self.issue(identifier: id)
        }

        let first = await router.call(name: "clawban_import_linear_issue",
                                      arguments: ["issue": "https://linear.app/acme/issue/eng-42/slug", "board": "Home",
                                                  "column": "in progress"])
        XCTAssertFalse(first.isError, first.text)
        XCTAssertEqual(fetched, ["ENG-42"])
        let data = try XCTUnwrap(first.data as? [String: Any])
        XCTAssertEqual(data["added"] as? Bool, true)
        let card = try XCTUnwrap(store.cards(in: board.id).first)
        XCTAssertEqual(card.columnID, board.column(for: .inProgress)?.id)
        let info = try XCTUnwrap(data["card"] as? [String: Any])
        XCTAssertEqual((info["imported_from"] as? [String: Any])?["identifier"] as? String, "ENG-42")
        XCTAssertNil(info["linear"])

        // Default board: the one open in the app. A duplicate adds nothing.
        store.selectedBoardID = board.id
        let again = await router.call(name: "clawban_import_linear_issue", arguments: ["issue": "ENG-42"])
        XCTAssertFalse(again.isError, again.text)
        XCTAssertEqual((again.data as? [String: Any])?["added"] as? Bool, false)
        XCTAssertEqual(store.cards(in: board.id).count, 1)

        // The card resolves by its imported identifier in other tools.
        XCTAssertEqual(try router.resolveCard("eng-42").id, card.id)

        let junk = await router.call(name: "clawban_import_linear_issue", arguments: ["issue": "login bug", "board": "Home"])
        XCTAssertTrue(junk.isError)
        let badColumn = await router.call(name: "clawban_import_linear_issue",
                                          arguments: ["issue": "ENG-1", "board": "Home", "column": "Nope"])
        XCTAssertTrue(badColumn.isError)
        XCTAssertEqual(fetched.count, 2, "Bad input is refused before fetching from Linear")
    }

    func testMCPImportWithoutLinearKeyErrors() async {
        let store = AppStore(fileURL: fileURL)
        _ = personalBoard(store)
        let router = ToolRouter(store: store, linear: nil, agents: nil)
        let r = await router.call(name: "clawban_import_linear_issue", arguments: ["issue": "ENG-1", "board": "Home"])
        XCTAssertTrue(r.isError)
        XCTAssertTrue(r.text.contains("Linear isn't connected"), r.text)
    }
}
