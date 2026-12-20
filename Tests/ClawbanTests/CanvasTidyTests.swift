import XCTest
@testable import Clawban

/// Mates tidy a board's canvases: who may delete which, deleting several at once, and the nudge once there are many.
@MainActor
final class CanvasTidyTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-canvas-tidy-\(UUID())/store.json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    private struct Fixture {
        var store: AppStore
        var board: Board
        var router: ToolRouter
        var mission: Mission
    }

    /// A board with a captain ("mate-1") and an open mission run by its own mate ("mission-mate-1").
    private func make() -> Fixture {
        let store = AppStore(fileURL: fileURL)
        var board = Board(name: "Plans", columns: Board.personalColumns())
        board.mate = MateLink(threadID: "mate-1")
        board = store.addBoard(board)
        var mission = Mission(title: "S2S", goal: "Services authenticate to each other")
        mission.phase = .build
        mission.mate = MateLink(threadID: "mission-mate-1")
        store.updateMissions(boardID: board.id) { $0.append(mission) }
        let r = ToolRouter(store: store, linear: nil, agents: nil)
        r.opener = { _ in true }
        r.grafana = { GrafanaClient() }
        return Fixture(store: store, board: board, router: r, mission: mission)
    }

    private let captain = ToolContext(t3ThreadID: "mate-1")
    private let missionMate = ToolContext(t3ThreadID: "mission-mate-1")

    @discardableResult
    private func publish(_ f: Fixture, _ title: String, as context: ToolContext? = nil, extra: [String: Any] = [:]) async throws -> String {
        var args: [String: Any] = ["board": f.board.id.uuidString, "title": title, "description": title, "html": "<p>\(title)</p>"]
        args.merge(extra) { $1 }
        let res = await f.router.call(name: "clawban_canvas_publish", arguments: args, context: context ?? captain)
        XCTAssertFalse(res.isError, res.text)
        return try XCTUnwrap((res.data as? [String: Any])?["id"] as? String)
    }

    private func ids(_ f: Fixture) -> Set<String> { Set(f.store.board(f.board.id)?.boardCanvases.map(\.id) ?? []) }

    // MARK: Deleting

    func testCaptainDeletesSeveralAtOnceAndIsToldWhatWasKept() async throws {
        let f = make()
        let main = try await publish(f, "Status", extra: ["favorite": true])
        let a = try await publish(f, "Sketch A"), b = try await publish(f, "Sketch B")
        let res = await f.router.call(name: "clawban_canvas_delete",
                                      arguments: ["board": f.board.id.uuidString, "ids": [a, b, main, "nope"]], context: captain)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertEqual(ids(f), [main], "The favorite stays without include_favorites")
        XCTAssertTrue(res.text.contains("Deleted 2 canvases"), res.text)
        XCTAssertTrue(res.text.contains("favorite"), res.text)
        XCTAssertTrue(res.text.contains("nope: no such canvas"), res.text)
        XCTAssertNil(f.store.canvasHTML(id: a), "Its page is gone too")

        let fav = await f.router.call(name: "clawban_canvas_delete",
                                      arguments: ["board": f.board.id.uuidString, "id": main, "include_favorites": true],
                                      context: captain)
        XCTAssertFalse(fav.isError, fav.text)
        XCTAssertTrue(ids(f).isEmpty)
    }

    func testDeletingNothingIsAnError() async throws {
        let f = make()
        let main = try await publish(f, "Status", extra: ["favorite": true])
        let res = await f.router.call(name: "clawban_canvas_delete", arguments: ["board": f.board.id.uuidString, "id": main],
                                      context: captain)
        XCTAssertTrue(res.isError)
        XCTAssertEqual(ids(f), [main])
        let none = await f.router.call(name: "clawban_canvas_delete", arguments: ["board": f.board.id.uuidString], context: captain)
        XCTAssertTrue(none.isError)
    }

    func testMissionMateTidiesOnlyItsOwnMissionsCanvases() async throws {
        let f = make()
        let boards = try await publish(f, "Board sketch")
        let plan = try await publish(f, "S2S plan", as: missionMate, extra: ["mission": f.mission.id.uuidString])
        let draft = try await publish(f, "S2S draft", as: missionMate)
        let stored = f.store.board(f.board.id)?.boardCanvases.first { $0.id == draft }
        XCTAssertEqual(stored?.missionID, f.mission.id, "A mission mate's canvas belongs to its mission")

        let res = await f.router.call(name: "clawban_canvas_delete",
                                      arguments: ["board": f.board.id.uuidString, "ids": [boards, plan, draft]], context: missionMate)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertEqual(ids(f), [boards, plan], "Not the board's canvas, and not the open mission's plan")
        XCTAssertTrue(res.text.contains("the board's, not your mission's"), res.text)
        XCTAssertTrue(res.text.contains("still open"), res.text)
    }

    func testCaptainLeavesAnOpenMissionsCanvasesToItsMateThenTidiesThemOnceItIsDone() async throws {
        let f = make()
        let plan = try await publish(f, "S2S plan", as: missionMate, extra: ["mission": f.mission.id.uuidString])
        let draft = try await publish(f, "S2S draft", as: missionMate)
        let refused = await f.router.call(name: "clawban_canvas_delete",
                                          arguments: ["board": f.board.id.uuidString, "ids": [plan, draft]], context: captain)
        XCTAssertTrue(refused.isError)
        XCTAssertEqual(ids(f), [plan, draft])

        f.store.updateMissions(boardID: f.board.id) { $0[0].phase = .done }
        let res = await f.router.call(name: "clawban_canvas_delete",
                                      arguments: ["board": f.board.id.uuidString, "ids": [plan, draft]], context: captain)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertTrue(ids(f).isEmpty)
        XCTAssertNil(f.store.board(f.board.id)?.allMissions.first?.canvasID, "The finished mission no longer points at it")
    }

    // MARK: The nudge

    func testPublishingPastTheThresholdAsksForATidyNamingTheOldestFirst() async throws {
        let f = make()
        try await publish(f, "Status", extra: ["favorite": true])
        var first = ""
        for n in 1..<CanvasTidy.threshold {
            let id = try await publish(f, "Sketch \(n)")
            if n == 1 { first = id }
        }
        XCTAssertEqual(ids(f).count, CanvasTidy.threshold)
        // Updating one in place doesn't grow the pile, so it doesn't nag.
        let update = await f.router.call(name: "clawban_canvas_publish",
                                         arguments: ["board": f.board.id.uuidString, "id": first, "html": "<p>again</p>"],
                                         context: captain)
        XCTAssertFalse(update.text.contains("Tidy up"), update.text)

        let res = await f.router.call(name: "clawban_canvas_publish",
                                      arguments: ["board": f.board.id.uuidString, "title": "One more", "description": "x",
                                                  "html": "<p>x</p>"], context: captain)
        XCTAssertTrue(res.text.contains("Tidy up"), res.text)
        XCTAssertTrue(res.text.contains("clawban_canvas_delete {ids"), res.text)
        XCTAssertFalse(res.text.contains("Status —"), "Favorites aren't offered up")
        XCTAssertFalse(res.text.contains("One more —"), "Nor the canvas just drawn")
        let list = await f.router.call(name: "clawban_canvas_list", arguments: ["board": f.board.id.uuidString], context: captain)
        XCTAssertTrue(list.text.contains("updated"), list.text)
        XCTAssertTrue(list.text.contains("Tidy up"), list.text)
    }

    func testAnOpenMissionsCanvasesDontCountAgainstTheCaptain() {
        let f = make()
        var board = f.store.board(f.board.id)!
        board.localCanvases = (0...CanvasTidy.threshold).map {
            MateCanvas(id: "m\($0)", title: "M\($0)", missionID: f.mission.id)
        }
        XCTAssertNil(CanvasTidy.nudge(board: board, callerMission: nil))
        XCTAssertNotNil(CanvasTidy.nudge(board: board, callerMission: f.mission.id))
    }

    // MARK: Storage and wording

    func testCanvasMissionIsStoredAndOldJSONStillDecodes() throws {
        let id = UUID()
        let c = MateCanvas(id: "abc", title: "Plan", missionID: id)
        let json = try XCTUnwrap(JSONSerialization.jsonObject(with: JSONEncoder().encode(c)) as? [String: Any])
        XCTAssertEqual(json["mission"] as? String, id.uuidString)
        XCTAssertEqual(try JSONDecoder().decode(MateCanvas.self, from: JSONEncoder().encode(c)), c)
        let old = try JSONDecoder().decode(MateCanvas.self, from: Data(#"{"id":"abc","title":"Status","version":3,"updatedAt":700000000}"#.utf8))
        XCTAssertNil(old.missionID)
    }

    func testAge() {
        let now = Date(timeIntervalSince1970: 1_000_000)
        XCTAssertEqual(CanvasTidy.age(now, now: now), "1m ago")
        XCTAssertEqual(CanvasTidy.age(now.addingTimeInterval(-7200), now: now), "2h ago")
        XCTAssertEqual(CanvasTidy.age(now.addingTimeInterval(-3 * 86400), now: now), "3d ago")
    }

    func testEveryMateIsToldToTidy() {
        let f = make()
        let board = f.store.board(f.board.id)!
        XCTAssertTrue(MateSession.prompt(for: board).contains("Tidy your canvases"))
        for role in [MateSession.Role.mate, .mateWithMinion, .minion, .missionMate(f.mission.id)] {
            XCTAssertTrue(MateUpdates.message(since: 24, board: board, role: role)?.contains("Tidy your canvases") == true, "\(role)")
        }
        XCTAssertFalse(CanvasGuide.deleteDescription.contains("only when the user asks"))
    }
}
