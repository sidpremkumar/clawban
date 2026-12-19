import XCTest
@testable import Clawban

/// The captain asks a card's agent something for the user while the board's events go to the minion: the agent's answer
/// comes back to the captain, so it can tell the user, instead of stopping at the minion as a "Noted".
@MainActor
final class MateAskedRepliesTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-asked-\(UUID()).json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private final class Thread: @unchecked Sendable {
        private let lock = NSLock()
        private var _snap = T3ThreadSnapshot(threadID: "t-1", status: .completed, pendingRequestCount: 0, pullRequests: [])
        var snap: T3ThreadSnapshot { get { lock.withLock { _snap } } set { lock.withLock { _snap = newValue } } }
    }

    private final class Sent: @unchecked Sendable {
        private let lock = NSLock()
        private var _items: [(thread: String, text: String)] = []
        var items: [(thread: String, text: String)] { lock.withLock { _items } }
        func add(_ t: String, _ m: String) { lock.withLock { _items.append((t, m)) } }
        func to(_ t: String) -> [String] { items.filter { $0.thread == t }.map(\.text) }
    }

    private func setUp(minion: Bool = true) throws -> (ToolRouter, AgentMonitor, Thread, Sent, Card) {
        let store = AppStore(fileURL: fileURL)
        var b = Board(name: "Work", columns: Board.projectColumns())
        b.t3 = T3Link(projectID: "p-1", projectTitle: "repo", workspaceRoot: "/nonexistent/repo")
        b.mate = MateLink(threadID: "mate-1")
        if minion { b.minion = MateLink(threadID: "minion-1") }
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: .inProgress))
        let card = try XCTUnwrap(store.addCard(title: "Studio bot spend", boardID: board.id, columnID: col.id))
        store.setAgent(CardAgent(threadID: "t-1", status: .completed), for: card.id)

        let monitor = AgentMonitor(store: store)
        let thread = Thread()
        let sent = Sent()
        monitor.showThread = { _ in thread.snap }
        monitor.waitingRequests = { _ in nil }
        monitor.backgroundWork = { _ in nil }
        monitor.failureDetail = { _ in nil }
        monitor.canRetitle = { false }
        monitor.mateBatchDelay = .milliseconds(1)
        monitor.postNotification = { _, _, _, _, _ in }
        monitor.sendToThread = { t, text in sent.add(t, text) }

        let r = ToolRouter(store: store, linear: nil, agents: monitor)
        r.opener = { _ in true }
        r.t3Send = { t, m in sent.add(t, m) }
        r.t3Conversation = { id, _ in (thread.snap, []) }
        return (r, monitor, thread, sent, try XCTUnwrap(store.card(card.id)))
    }

    /// Lets the outbox flush (`mateBatchDelay`) and the detached sends land.
    private func settle(_ monitor: AgentMonitor) async {
        try? await Task.sleep(for: .milliseconds(50))
        monitor.flushMateOutbox()
        try? await Task.sleep(for: .milliseconds(50))
    }

    func testTheAgentsAnswerToTheMatesQuestionGoesBackToTheMate() async throws {
        let (r, monitor, thread, sent, card) = try setUp()
        await monitor.refresh(cardID: card.id) // baseline

        let res = await r.call(name: "clawban_send_to_agent",
                               arguments: ["card": card.id.uuidString, "message": "Why didn't Rounds run on #27018?"],
                               context: ToolContext(t3ThreadID: "mate-1"))
        XCTAssertFalse(res.isError, res.text)
        XCTAssertEqual(monitor.awaitingReply["t-1"]?.asker, "mate-1")

        thread.snap.status = .running
        await monitor.refresh(cardID: card.id)
        thread.snap.status = .completed
        thread.snap.lastAssistantMessage = "Rounds did run on the PR's last commit, and it found nothing."
        await monitor.refresh(cardID: card.id)
        await settle(monitor)

        let toMate = sent.to("mate-1").joined(separator: "\n")
        XCTAssertTrue(toMate.contains("agent answered the message you sent it"), toMate)
        XCTAssertTrue(toMate.contains("Rounds did run on the PR's last commit"), toMate)
        XCTAssertTrue(toMate.contains("bring the answer to the user"), toMate)

        let toMinion = sent.to("minion-1").joined(separator: "\n")
        XCTAssertTrue(toMinion.contains("agent finished"), "The minion still runs the board: \(toMinion)")
        XCTAssertTrue(toMinion.contains("don't put it in the Inbox"), toMinion)
        XCTAssertNil(monitor.awaitingReply["t-1"], "Told once")

        // The agent's next run, nobody asked for: only the minion hears it.
        thread.snap.status = .running
        await monitor.refresh(cardID: card.id)
        thread.snap.status = .completed
        thread.snap.lastAssistantMessage = "Also tidied the dashboard."
        await monitor.refresh(cardID: card.id)
        await settle(monitor)
        XCTAssertFalse(sent.to("mate-1").joined().contains("tidied"))
        XCTAssertTrue(sent.to("minion-1").joined().contains("tidied"))
    }

    func testAStoppedRunTellsTheMateItDidntAnswer() async throws {
        let (r, monitor, thread, sent, card) = try setUp()
        await monitor.refresh(cardID: card.id)
        _ = await r.call(name: "clawban_send_to_agent", arguments: ["card": card.id.uuidString, "message": "Check X"],
                         context: ToolContext(t3ThreadID: "mate-1"))
        thread.snap.status = .running
        await monitor.refresh(cardID: card.id)
        thread.snap.status = .interrupted
        await monitor.refresh(cardID: card.id)
        await settle(monitor)
        let toMate = sent.to("mate-1").joined(separator: "\n")
        XCTAssertTrue(toMate.contains("didn't answer"), toMate)
    }

    func testWithoutAMinionTheMateAlreadyGetsTheEventOnce() async throws {
        let (r, monitor, thread, sent, card) = try setUp(minion: false)
        await monitor.refresh(cardID: card.id)
        _ = await r.call(name: "clawban_send_to_agent", arguments: ["card": card.id.uuidString, "message": "Check X"],
                         context: ToolContext(t3ThreadID: "mate-1"))
        XCTAssertNil(monitor.awaitingReply["t-1"], "The captain gets the agent's events itself")
        thread.snap.status = .running
        await monitor.refresh(cardID: card.id)
        thread.snap.status = .completed
        thread.snap.lastAssistantMessage = "Done."
        await monitor.refresh(cardID: card.id)
        await settle(monitor)
        let toMate = sent.to("mate-1").filter { $0.contains("[Clawban]") }
        XCTAssertEqual(toMate.count, 1, "\(toMate)")
        XCTAssertTrue(toMate[0].contains("agent finished"))
    }

    func testTheMinionsOwnMessagesWaitOnNothing() async throws {
        let (r, monitor, _, _, card) = try setUp()
        _ = await r.call(name: "clawban_send_to_agent", arguments: ["card": card.id.uuidString, "message": "Go on"],
                         context: ToolContext(t3ThreadID: "minion-1"))
        XCTAssertNil(monitor.awaitingReply["t-1"], "The minion gets the events anyway")
    }

    func testInstructionsTellTheMateAndTheMinion() {
        var board = Board(name: "B", columns: Board.personalColumns())
        board.minion = MateLink(threadID: "minion-1")
        XCTAssertTrue(MateSession.prompt(for: board).contains(MateSession.answersToYourMessages))
        XCTAssertTrue(MateSession.prompt(for: board, role: .minion).contains(MateSession.minionLeavesMateAnswers))
        let mate = MateUpdates.message(since: 20, board: board, role: .mateWithMinion) ?? ""
        XCTAssertTrue(mate.contains("Answers to what you ask agents come back to you"), mate)
        let minion = MateUpdates.message(since: 20, board: board, role: .minion) ?? ""
        XCTAssertTrue(minion.contains("The captain's own questions"), minion)
    }
}
