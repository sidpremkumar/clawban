import XCTest
@testable import Clawban

/// The sidebar's Agents list: running, background-working, or waiting on the user.
@MainActor
final class AgentsInFlightTests: XCTestCase {
    func testBackgroundWorkingAgentIsListed() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-inflight-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        let board = store.addBoard(Board(name: "Work", columns: Board.projectColumns()))
        let col = try XCTUnwrap(board.column(for: .inProgress)).id
        func card(_ title: String, _ agent: CardAgent) throws -> Card {
            let c = try XCTUnwrap(store.addCard(title: title, boardID: board.id, columnID: col))
            store.setAgent(agent, for: c.id)
            return c
        }
        let running = try card("Running", CardAgent(threadID: "t-1", status: .running))
        var held = CardAgent(threadID: "t-2", status: .completed)
        held.backgroundWork = "Wait until the pilot session exits"
        let background = try card("Background", held)
        let asking = try card("Asking", CardAgent(threadID: "t-3", status: .waiting))
        let failed = try card("Failed", CardAgent(threadID: "t-4", status: .failed))

        let ids = Set(store.agentCardsInFlight.map(\.id))
        XCTAssertTrue(ids.contains(running.id))
        XCTAssertTrue(ids.contains(background.id), "Held by T3 for background work: still in flight")
        XCTAssertTrue(ids.contains(asking.id))
        XCTAssertFalse(ids.contains(failed.id))
        XCTAssertEqual(held.symbol, "hourglass")

        let groups = store.agentCardsByGroup
        XCTAssertEqual(groups.map(\.group), [.needsInput, .running, .background], "Urgent first; empty groups left out")
        XCTAssertEqual(groups.first { $0.group == .background }?.cards.map(\.id), [background.id])
        XCTAssertNil(store.agentGroup(failed))
    }
}
