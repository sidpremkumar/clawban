import AppKit
import SwiftUI
import XCTest
@testable import Clawban

/// The Shipping Yard's "Up next" and mission order (docs/missions.md, "Shipping Yard").
@MainActor
final class ShippingYardTests: XCTestCase {
    private func store() -> AppStore {
        AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("claw-yard-\(UUID()).json"))
    }

    private func mission(_ title: String, _ phase: MissionPhase, questions: Int = 0) -> Mission {
        var m = Mission(title: title, goal: title)
        m.phase = phase
        m.questions = (0..<questions).map { MissionQuestion(question: "Q\($0)") }
        return m
    }

    func testQuestionsThenApprovalsThenCards() throws {
        let store = store()
        var b = Board(name: "Work", columns: Board.projectColumns())   // no captain: a finished card is the user's turn
        b.missions = [mission("Search", .build), mission("Sharing", .approve), mission("Offline", .planning, questions: 2),
                      mission("Idea", .proposed, questions: 1), mission("Shipped", .done)]
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: .inProgress)).id
        let c = try XCTUnwrap(store.addCard(title: "Fix the mini", boardID: board.id, columnID: col))
        store.setAgent(CardAgent(threadID: "agent-1", status: .completed, lastFinishedAt: .now.addingTimeInterval(-60)),
                       for: c.id)
        let saved = try XCTUnwrap(store.board(board.id))

        let steps = ShippingYard.nextSteps(board: saved, cards: store.cards(in: board.id))
        XCTAssertEqual(steps.map(\.action), ["Answer 2 questions", "Approve the plan", "Agent finished, your turn"])
        XCTAssertEqual(steps.map(\.subject), ["Offline", "Sharing", "Fix the mini"], "proposed and done missions aren't in the yard")
    }

    func testNothingWaitingIsEmpty() {
        var b = Board(name: "Work", columns: Board.projectColumns())
        b.missions = [mission("Search", .build), mission("Checks", .checks)]
        XCTAssertTrue(ShippingYard.nextSteps(board: b, cards: []).isEmpty)
    }

    func testInboxDecisionsWaitOnYouButFYIsDoNot() {
        var b = Board(name: "Work", columns: Board.projectColumns())   // no captain: nothing awaits review
        b.inbox = [InboxItem(kind: .decision, summary: "Which table?", detail: ""),
                   InboxItem(kind: .action, summary: "Rotate keys", detail: ""),
                   InboxItem(kind: .fyi, summary: "Merged", detail: "")]
        let steps = ShippingYard.nextSteps(board: b, cards: [])
        XCTAssertEqual(steps.map(\.action), ["Decide 2 inbox items"])
        XCTAssertEqual(steps, [.inbox(count: b.inboxNeedsUserCount)], "the yard and the inbox badge agree")
    }

    func testMissionsWaitingOnYouComeFirstInBoardOrder() {
        var b = Board(name: "Work", columns: Board.projectColumns())
        b.missions = [mission("A build", .build), mission("B approve", .approve), mission("C checks", .checks),
                      mission("D replan", .build, questions: 1), mission("E proposed", .proposed)]
        XCTAssertEqual(ShippingYard.orderedMissions(board: b, cards: []).map(\.title),
                       ["B approve", "D replan", "A build", "C checks"])
    }

    func testOneQuestionReadsSingular() {
        XCTAssertEqual(ShippingYard.Step.answer(missionID: UUID(), title: "X", count: 1).action, "Answer 1 question")
    }

    func testOnlyInMotionAndFinishedSectionsStartFolded() {
        for g in AppStore.AgentGroup.allCases {
            let folded = [.withMate, .running, .background, .recentlyFinished].contains(g)
            XCTAssertEqual(ShippingYard.foldedSections.contains(g.title), folded, g.title)
        }
        XCTAssertTrue(ShippingYard.foldedSections.contains("Recently done"))
    }

    func testSectionOpenness() {
        // Folded by default, opened by a toggle; open by default, folded by a toggle.
        XCTAssertFalse(ShippingYard.isSectionOpen("Running", toggled: [], holdsSelection: false))
        XCTAssertTrue(ShippingYard.isSectionOpen("Running", toggled: ["Running"], holdsSelection: false))
        XCTAssertTrue(ShippingYard.isSectionOpen("Your Turn", toggled: [], holdsSelection: false))
        XCTAssertFalse(ShippingYard.isSectionOpen("Your Turn", toggled: ["Your Turn"], holdsSelection: false))
        // The chat on show is never hidden.
        XCTAssertTrue(ShippingYard.isSectionOpen("Running", toggled: [], holdsSelection: true))
        XCTAssertTrue(ShippingYard.isSectionOpen("Your Turn", toggled: ["Your Turn"], holdsSelection: true))
    }

    func testPublicInitSignaturesAndLayoutSmoke() throws {
        let store = store()
        let agents = AgentMonitor(store: store)
        var b = Board(name: "Yard", columns: Board.projectColumns())
        b.mate = MateLink(threadID: "mate-yard")
        b.missions = [mission("Rollout", .planning, questions: 1)]
        let saved = store.addBoard(b)

        let root = UIZoomContainer {
            VStack(spacing: 0) {
                ShippingYardToolbarLabel(board: saved, isOpen: false)
                ShippingYardView(board: saved)
            }
            .environment(store)
            .environment(agents)
            .frame(width: 1000, height: 640)
        }
        let host = NSHostingView(rootView: root)
        host.layoutSubtreeIfNeeded()
        XCTAssertGreaterThan(host.fittingSize.width, 0)
        XCTAssertGreaterThan(host.fittingSize.height, 0)
    }
}
