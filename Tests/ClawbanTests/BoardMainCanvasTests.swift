import XCTest
@testable import Clawban

/// The board chat keeps the board's own canvas beside it (the way a mission shows its plan): which canvas that is,
/// what the captain is asked for it, and that the choice to hide it is remembered.
@MainActor
final class BoardMainCanvasTests: XCTestCase {
    private func canvas(_ id: String, favorite: Bool? = nil, age: TimeInterval) -> MateCanvas {
        MateCanvas(id: id, title: id.uppercased(), version: 1, updatedAt: Date(timeIntervalSince1970: 1_000_000 - age),
                   queries: nil, summary: nil, favorite: favorite)
    }

    func testMainCanvasIsTheNewestFavoriteElseTheNewest() {
        var board = Board(name: "Eng", columns: Board.personalColumns())
        XCTAssertNil(board.mainCanvas)
        board.localCanvases = [canvas("old", age: 500), canvas("new", age: 10)]
        XCTAssertEqual(board.mainCanvas?.id, "new")
        board.localCanvases = [canvas("old", favorite: true, age: 500), canvas("new", age: 10)]
        XCTAssertEqual(board.mainCanvas?.id, "old", "a favorite outranks a newer sketch")
    }

    func testMissionCanvasesNeverBecomeTheBoardsCanvas() {
        var board = Board(name: "Eng", columns: Board.personalColumns())
        var mission = Mission(title: "Offline", goal: "Work offline")
        mission.canvasID = "plan"
        board.missions = [mission]
        board.localCanvases = [canvas("plan", favorite: true, age: 1), canvas("status", age: 900)]
        XCTAssertEqual(board.mainCanvas?.id, "status")
        board.localCanvases = [canvas("plan", favorite: true, age: 1)]
        XCTAssertNil(board.mainCanvas, "a board whose only canvas is a mission's plan still has none of its own")
    }

    func testRequestsNameTheCanvasToReuse() {
        var board = Board(name: "Eng", columns: Board.personalColumns())
        let make = Missions.boardCanvasRequest(board, refresh: false)
        XCTAssertTrue(make.hasPrefix("[Clawban]"))
        XCTAssertTrue(make.contains("favorite: true"))
        XCTAssertFalse(make.contains("id: \""), "nothing to reuse yet")

        board.localCanvases = [canvas("status", age: 10)]
        let refresh = Missions.boardCanvasRequest(board, refresh: true)
        XCTAssertTrue(refresh.contains("id: \"status\""))
        XCTAssertTrue(refresh.contains("clawban_canvas_get"))
        XCTAssertTrue(Missions.boardCanvasRequest(board, refresh: false).contains("id: \"status\""),
                      "asking to make one when it exists updates it in place")
    }

    func testMatesAreToldTheCanvasSitsBesideTheChat() {
        let board = Board(name: "Eng", columns: Board.personalColumns())
        XCTAssertGreaterThanOrEqual(MateUpdates.currentVersion, 23)
        XCTAssertTrue(MateSession.prompt(for: board).contains("sits beside the chat"))
        for role in [MateSession.Role.mate, .mateWithMinion] {
            let msg = MateUpdates.message(since: 22, board: board, role: role)
            XCTAssertTrue(msg?.contains("sits beside the chat") == true)
        }
        XCTAssertTrue(MateUpdates.pending(since: 22, board: board, role: .minion).allSatisfy { $0.version > 23 }, "Only the v24 rename reaches a minion")
        XCTAssertTrue(MateUpdates.pending(since: 22, board: board, role: .missionMate(UUID())).allSatisfy { $0.version > 23 }, "Only the v24 rename reaches a mission mate")
    }

    func testHidingTheCanvasIsRememberedAndOldStateStillLoads() throws {
        var state = MatePanelState()
        XCTAssertFalse(state.boardCanvasHidden)
        state.boardCanvasHidden = true
        let back = try JSONDecoder().decode(MatePanelState.self, from: JSONEncoder().encode(state))
        XCTAssertTrue(back.boardCanvasHidden)
        let old = try JSONDecoder().decode(MatePanelState.self, from: Data(#"{"isOpen":true,"tab":"Chat"}"#.utf8))
        XCTAssertFalse(old.boardCanvasHidden)
    }
}
