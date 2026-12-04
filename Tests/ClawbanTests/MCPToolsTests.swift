import XCTest
@testable import Clawban

@MainActor
final class MCPToolsTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-mcp-\(UUID()).json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private func router() -> (ToolRouter, AppStore) {
        let store = AppStore(fileURL: fileURL)
        let router = ToolRouter(store: store, linear: nil, agents: nil)
        router.t3Projects = { [] }
        router.opener = { _ in true }
        return (router, store)
    }

    private func call(_ r: ToolRouter, _ name: String, _ args: [String: Any], thread: String? = nil) async -> ToolResult {
        await r.call(name: name, arguments: args, context: ToolContext(t3ThreadID: thread))
    }

    func testToolDefinitionsAreValidJSON() {
        let tools = ToolRouter.tools
        XCTAssertTrue(JSONSerialization.isValidJSONObject(["tools": tools]))
        let names = tools.compactMap { $0["name"] as? String }
        XCTAssertEqual(Set(names).count, names.count)
        XCTAssertTrue(names.contains("clawban_create_board"))
        XCTAssertTrue(names.contains("clawban_delete_board"))
        for t in tools { XCTAssertEqual((t["inputSchema"] as? [String: Any])?["type"] as? String, "object") }
    }

    func testCreateAddGetStatusFlow() async throws {
        let (r, store) = router()

        let created = await call(r, "clawban_create_board", ["name": "MCP Plan", "kind": "personal"], thread: "thread-123")
        XCTAssertFalse(created.isError, created.text)
        let info = try XCTUnwrap(created.data as? [String: Any])
        let boardID = try XCTUnwrap(UUID(uuidString: info["id"] as? String ?? ""))
        let board = try XCTUnwrap(store.board(boardID))
        XCTAssertEqual(board.name, "MCP Plan")
        XCTAssertFalse(board.isLinear)
        XCTAssertEqual(board.master?.threadID, "thread-123", "The calling thread becomes master by default")
        XCTAssertTrue(created.text.contains("clawban://board/\(boardID.uuidString)"))

        let added = await call(r, "clawban_add_cards", ["board": "mcp plan", "cards": [
            ["title": "Design schema", "notes": "Tables and indexes", "priority": "high"],
            ["title": "Write API", "column": "in progress", "labels": ["blocked"], "due_date": "2020-01-02"],
        ]])
        XCTAssertFalse(added.isError, added.text)
        let cards = store.cards(in: boardID)
        XCTAssertEqual(cards.count, 2)
        let schema = try XCTUnwrap(cards.first { $0.title == "Design schema" })
        XCTAssertEqual(schema.priority, .high)
        XCTAssertEqual(schema.columnID, board.column(for: .todo)?.id, "Cards go to To Do by default")
        let api = try XCTUnwrap(cards.first { $0.title == "Write API" })
        XCTAssertEqual(api.columnID, board.column(for: .inProgress)?.id)
        XCTAssertEqual(api.labels, ["blocked"])

        let got = await call(r, "clawban_get_board", ["board": boardID.uuidString])
        XCTAssertFalse(got.isError, got.text)
        let columns = try XCTUnwrap((got.data as? [String: Any])?["columns"] as? [[String: Any]])
        let allTitles = columns.flatMap { ($0["cards"] as? [[String: Any]] ?? []).compactMap { $0["title"] as? String } }
        XCTAssertEqual(Set(allTitles), ["Design schema", "Write API"])
        XCTAssertEqual(((got.data as? [String: Any])?["master"] as? [String: Any])?["thread_id"] as? String, "thread-123")

        let status = await call(r, "clawban_board_status", ["board": DeepLink.board(boardID).string])
        XCTAssertFalse(status.isError, status.text)
        let sd = try XCTUnwrap(status.data as? [String: Any])
        XCTAssertEqual((sd["counts"] as? [String: Int])?["To Do"], 1)
        XCTAssertEqual((sd["counts"] as? [String: Int])?["In Progress"], 1)
        XCTAssertEqual(sd["blocked"] as? [String], [api.id.uuidString])
        XCTAssertEqual(sd["overdue"] as? [String], [api.id.uuidString])
        XCTAssertTrue(status.text.contains("Master thread: thread-123"))

        // Validation: a bad card rejects the whole batch.
        let bad = await call(r, "clawban_add_cards", ["board": boardID.uuidString, "cards": [["title": "ok"], ["title": "x", "priority": "huge"]]])
        XCTAssertTrue(bad.isError)
        XCTAssertEqual(store.cards(in: boardID).count, 2)
    }

    func testCardLookupByTitleAndLinearIdentifier() async throws {
        let (r, store) = router()
        let board = store.addBoard(Board(name: "Lookup", columns: Board.projectColumns()))
        let todo = try XCTUnwrap(board.column(for: .todo))
        let a = try XCTUnwrap(store.addCard(title: "Fix login bug", boardID: board.id, columnID: todo.id))
        var b = try XCTUnwrap(store.addCard(title: "Ship onboarding", boardID: board.id, columnID: todo.id))
        b.linear = CardLinear(issueID: "issue-1", identifier: "ENG-42", url: "https://linear.app/acme/issue/ENG-42/x")
        store.updateCard(b)

        XCTAssertEqual(try r.resolveCard("fix login bug").id, a.id, "Title match is case-insensitive")
        XCTAssertEqual(try r.resolveCard("eng-42").id, b.id, "Linear identifier match")
        XCTAssertEqual(try r.resolveCard(a.id.uuidString).id, a.id)
        XCTAssertEqual(try r.resolveCard(DeepLink.card(b.id).string).id, b.id)
        XCTAssertThrowsError(try r.resolveCard("nope"))

        let moved = await call(r, "clawban_update_card", ["card": "ENG-42", "column": "review", "priority": "urgent"])
        XCTAssertFalse(moved.isError, moved.text)
        XCTAssertEqual(store.card(b.id)?.columnID, board.column(for: .review)?.id)
        XCTAssertEqual(store.card(b.id)?.priority, .urgent)
    }

    func testDeleteBoardNeedsExactNameAndPersonalBoard() async throws {
        let (r, store) = router()
        let personal = store.addBoard(Board(name: "Scratch", columns: Board.personalColumns()))
        _ = store.addCard(title: "x", boardID: personal.id, columnID: personal.columns[0].id)
        let linear = store.addBoard(Board(name: "Eng", columns: [], linear: LinearLink(teamID: "t", teamKey: "ENG", teamName: "Eng")))

        let wrong = await call(r, "clawban_delete_board", ["board": personal.id.uuidString, "confirm_name": "scratch"])
        XCTAssertTrue(wrong.isError)
        XCTAssertNotNil(store.board(personal.id))

        let refused = await call(r, "clawban_delete_board", ["board": "Eng", "confirm_name": "Eng"])
        XCTAssertTrue(refused.isError)
        XCTAssertNotNil(store.board(linear.id))

        let ok = await call(r, "clawban_delete_board", ["board": "Scratch", "confirm_name": "Scratch"])
        XCTAssertFalse(ok.isError, ok.text)
        XCTAssertNil(store.board(personal.id))
        XCTAssertTrue(store.cards(in: personal.id).isEmpty)
    }

    func testSetMasterUsesCallingThread() async throws {
        let (r, store) = router()
        let board = store.addBoard(Board(name: "M", columns: Board.personalColumns()))
        let noThread = await call(r, "clawban_set_master", ["board": "M"])
        XCTAssertTrue(noThread.isError)
        let set = await call(r, "clawban_set_master", ["board": "M"], thread: "t-9")
        XCTAssertFalse(set.isError, set.text)
        XCTAssertEqual(store.board(board.id)?.master?.threadID, "t-9")
        _ = await call(r, "clawban_set_master", ["board": "M", "clear": true])
        XCTAssertNil(store.board(board.id)?.master)
    }

    func testUnknownToolIsAnError() async {
        let (r, _) = router()
        let res = await call(r, "clawban_nope", [:])
        XCTAssertTrue(res.isError)
        XCTAssertEqual((res.mcpJSON["isError"] as? Bool), true)
    }

    func testOldBoardJSONWithoutMasterDecodes() throws {
        var board = Board(name: "Old", columns: Board.personalColumns())
        board.master = MasterLink(threadID: "x")
        var obj = try XCTUnwrap(JSONSerialization.jsonObject(with: AppStore.encoder.encode(board)) as? [String: Any])
        XCTAssertNotNil(obj["master"])
        obj.removeValue(forKey: "master")
        let old = try JSONSerialization.data(withJSONObject: obj)
        let decoded = try AppStore.decoder.decode(Board.self, from: old)
        XCTAssertEqual(decoded.name, "Old")
        XCTAssertNil(decoded.master)

        // A whole store file from before the master feature loads without falling back to a fresh store.
        let data = AppData(boards: [decoded], cards: [])
        var storeObj = try XCTUnwrap(JSONSerialization.jsonObject(with: AppStore.encoder.encode(data)) as? [String: Any])
        storeObj["boards"] = [obj]
        try JSONSerialization.data(withJSONObject: storeObj).write(to: fileURL)
        let store = AppStore(fileURL: fileURL)
        XCTAssertEqual(store.boards.map(\.name), ["Old"])
    }

    func testDeepLinkRoundTrip() {
        let id = UUID()
        for link in [DeepLink.board(id), .master(id), .card(id)] {
            XCTAssertEqual(DeepLink(url: link.url), link, link.string)
        }
        XCTAssertEqual(DeepLink.board(id).string, "clawban://board/\(id.uuidString)")
        XCTAssertEqual(DeepLink.master(id).string, "clawban://board/\(id.uuidString)/master")
        XCTAssertEqual(DeepLink(url: URL(string: "CLAWBAN://card/\(id.uuidString.lowercased())")!), .card(id))
        XCTAssertNil(DeepLink(url: URL(string: "clawban://board/not-a-uuid")!))
        XCTAssertNil(DeepLink(url: URL(string: "https://board/\(id.uuidString)")!))
        XCTAssertNil(DeepLink(url: URL(string: "clawban://elsewhere/\(id.uuidString)")!))
        XCTAssertTrue(DeepLink.card(id).markdown.contains("(clawban://card/"))
    }
}
