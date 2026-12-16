import XCTest
@testable import Clawban

/// An agent's chat in its board's mate panel.
@MainActor
final class AgentChatTests: XCTestCase {
    private func makeStore(mate: Bool = true, agent: CardAgent? = CardAgent(threadID: "t", status: .running)) -> (AppStore, Board, Card) {
        let store = AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("agent-chat-\(UUID()).json"))
        var board = Board(name: "B", columns: Board.projectColumns())
        if mate { board.mate = MateLink(threadID: "mate") }
        let card = Card(boardID: board.id, columnID: board.columns[0].id, title: "Card", agent: agent)
        store.syncMutate { $0.boards = [board]; $0.cards = [card] }
        return (store, board, card)
    }

    func testOpensInThePanelAndClosesTheCard() {
        let (store, board, card) = makeStore()
        store.selectedCardID = card.id
        XCTAssertTrue(store.openAgentChat(cardID: card.id))
        XCTAssertEqual(store.selectedBoardID, board.id)
        XCTAssertNil(store.selectedCardID)
        XCTAssertTrue(store.matePanelOpen)
        XCTAssertEqual(store.agentChatCard(for: board.id)?.id, card.id)
    }

    func testWorksWithoutAMateAndStaysInTheFullView() {
        let (bare, b1, c1) = makeStore(mate: false)
        bare.updateMatePanel(for: b1.id) { $0.fullView = true }
        bare.openAgentChat(cardID: c1.id)
        XCTAssertTrue(bare.matePanel(for: b1.id).isOpen, "no mate: there is no full view to show it in")

        let (store, b2, c2) = makeStore()
        store.updateMatePanel(for: b2.id) { $0.fullView = true }
        store.openAgentChat(cardID: c2.id)
        XCTAssertFalse(store.matePanel(for: b2.id).isOpen)
        XCTAssertNotNil(store.agentChatCard(for: b2.id))
    }

    func testTheMateComesBack() {
        let (store, board, card) = makeStore()
        let ways: [(String, () -> Void)] = [
            ("closing", { store.matePanelOpen = false }),
            ("a mate link", { _ = Navigator.open(.mate(board.id), store: store) }),
            ("a tab", { store.openMatePanel(for: board.id, tab: .canvas) }),
            ("a mission", { store.updateMatePanel(for: board.id) { $0.select(missionID: UUID()) } }),
            ("the agent is gone", { store.setAgent(nil, for: card.id) }),
        ]
        for (name, act) in ways {
            store.openAgentChat(cardID: card.id)
            XCTAssertNotNil(store.agentChatCard(for: board.id), name)
            act()
            XCTAssertNil(store.agentChatCard(for: board.id), name)
        }
    }

    func testNothingToChatWith() {
        for agent in [nil, CardAgent(threadID: "t", status: .missing), CardAgent(threadID: "")] {
            let (store, board, card) = makeStore(agent: agent)
            XCTAssertFalse(store.openAgentChat(cardID: card.id))
            XCTAssertFalse(store.matePanel(for: board.id).isOpen)
        }
    }

    func testOpeningMarksTheFinishRead() {
        var agent = CardAgent(threadID: "t", status: .completed)
        agent.lastFinishedAt = .now.addingTimeInterval(-60)
        let (store, _, card) = makeStore(agent: agent)
        XCTAssertEqual(store.card(card.id)?.agent?.hasUnreadFinish(), true)
        store.openAgentChat(cardID: card.id)
        XCTAssertEqual(store.card(card.id)?.agent?.hasUnreadFinish(), false)
    }

    func testPanelStateRemembersTheAgent() throws {
        let id = UUID()
        let saved = try JSONEncoder().encode(MatePanelState(isOpen: true, agentCardID: id))
        XCTAssertEqual(try JSONDecoder().decode(MatePanelState.self, from: saved).agentCardID, id)
        XCTAssertNil(try JSONDecoder().decode(MatePanelState.self, from: Data("{}".utf8)).agentCardID)
    }

    func testLongBriefsAreCut() throws {
        XCTAssertNil(MessageBubble.excerpt("Short."))
        let brief = (1...40).map { "Line \($0)" }.joined(separator: "\n")
        let cut = try XCTUnwrap(MessageBubble.excerpt(brief))
        XCTAssertTrue(cut.hasSuffix("Line 12 …"), cut)
        let fenced = "Log:\n```\n" + brief + "\n```"
        XCTAssertEqual(try XCTUnwrap(MessageBubble.excerpt(fenced)).components(separatedBy: "```").count, 3, "the fence is closed")
    }
}
