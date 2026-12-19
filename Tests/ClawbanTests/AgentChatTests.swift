import XCTest
@testable import Clawban

/// An agent's chat in its board's captain panel.
@MainActor
final class AgentChatTests: XCTestCase {
    private func makeStore(mate: Bool = true, agent: CardAgent? = CardAgent(threadID: "t", status: .running)) -> (AppStore, Board, Card) {
        let store = AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("agent-chat-\(UUID()).json"))
        var board = Board(name: "B", columns: Board.projectColumns())
        if mate { board.mate = MateLink(threadID: "captain") }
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
        XCTAssertTrue(bare.matePanel(for: b1.id).isOpen, "no captain: there is no Shipping Yard to show it in")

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
            ("a captain link", { _ = Navigator.open(.mate(board.id), store: store) }),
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

    func testOpensOnCardsBoardFromAnotherBoard() {
        let store = AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("agent-chat-board-\(UUID()).json"))
        let otherBoard = Board(name: "Other", columns: Board.projectColumns())
        let prBoard = Board(name: "PR Board", columns: Board.projectColumns())
        var agent = CardAgent(threadID: "t-pr", link: "t3://thread/t-pr", status: .completed)
        agent.pullRequests = [PullRequestRef(number: 42, url: "https://github.com/o/r/pull/42", state: "open")]
        let prCard = Card(boardID: prBoard.id, columnID: prBoard.columns[0].id, title: "PR Card", agent: agent)
        store.syncMutate { $0.boards = [otherBoard, prBoard]; $0.cards = [prCard] }
        store.selectedBoardID = otherBoard.id

        XCTAssertTrue(store.openAgentChat(cardID: prCard.id))
        XCTAssertEqual(store.selectedBoardID, prBoard.id)
        XCTAssertTrue(store.matePanelOpen)
        XCTAssertEqual(store.agentChatCard(for: prBoard.id)?.id, prCard.id)
        XCTAssertFalse(store.matePanel(for: otherBoard.id).isOpen)
    }

    func testSidebarPRRowTrailingActionUsesChatButton() {
        let t3Agent = CardAgent(threadID: "t-1", link: "t3://thread/t-1", status: .completed)
        XCTAssertEqual(AgentRow.trailingAction(agent: t3Agent, hasReviewablePRs: true, hovering: false), .chat)
        XCTAssertEqual(AgentRow.trailingAction(agent: t3Agent, hasReviewablePRs: true, hovering: true), .chat)
        XCTAssertNil(AgentRow.trailingAction(agent: t3Agent, hasReviewablePRs: false, hovering: false))
        XCTAssertEqual(AgentRow.trailingAction(agent: t3Agent, hasReviewablePRs: false, hovering: true), .openApp(.t3))

        let rexRef = RexAgentRef(agentID: "a", sessionID: "s", windowID: "w", blockID: "b", cli: .claude, model: nil, worktreeKind: .none)
        let rexAgent = CardAgent(threadID: "rex:b", status: .completed, runtime: .rex, rex: rexRef)
        XCTAssertEqual(AgentRow.trailingAction(agent: rexAgent, hasReviewablePRs: true, hovering: false), .chat)
        XCTAssertEqual(AgentRow.trailingAction(agent: rexAgent, hasReviewablePRs: false, hovering: true), .openApp(.rex))

        let unchattable = CardAgent(threadID: "t-2", link: "t3://thread/t-2", status: .missing)
        XCTAssertEqual(AgentRow.trailingAction(agent: unchattable, hasReviewablePRs: true, hovering: false), .openApp(.t3))

        let unopenable = CardAgent(threadID: "", status: .completed)
        XCTAssertNil(AgentRow.trailingAction(agent: unopenable, hasReviewablePRs: true, hovering: false))
        XCTAssertNil(AgentRow.trailingAction(agent: nil, hasReviewablePRs: true, hovering: true))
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
