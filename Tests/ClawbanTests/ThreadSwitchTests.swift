import XCTest
@testable import Clawban

/// "Switch Thread…": a card's other T3 threads, and pointing the card at one. Fakes only: no real T3.
@MainActor
final class ThreadSwitchTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-switch-\(UUID()).json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private let title = "[🦞 Security Audit] PLA-1791 Argo CD is prod cluster-admin"

    private func thread(_ id: String, _ status: AgentStatus, title: String? = nil, updated: TimeInterval = 0,
                        settled: Bool? = nil) -> T3ThreadSummary {
        T3ThreadSummary(id: id, title: title ?? self.title, status: status, link: nil,
                        updatedAt: Date(timeIntervalSince1970: 1_000_000 + updated), settled: settled)
    }

    private func setUpCard() throws -> (AppStore, Card) {
        let store = AppStore(fileURL: fileURL)
        var b = Board(name: "Security Audit", columns: Board.projectColumns())
        b.t3 = T3Link(projectID: "p", projectTitle: "repo", workspaceRoot: "/nonexistent")
        let board = store.addBoard(b)
        let card = try XCTUnwrap(store.addCard(title: "Argo CD", boardID: board.id,
                                               columnID: try XCTUnwrap(board.column(for: .review)).id))
        var agent = CardAgent(threadID: "mcp:last", status: .completed)
        agent.threadTitle = title
        agent.settled = true
        agent.titlePrefixed = true
        store.setAgent(agent, for: card.id)
        return (store, try XCTUnwrap(store.card(card.id)))
    }

    func testRememberKeepsOrderDedupesAndDropsCurrent() {
        XCTAssertEqual(ThreadSwitch.remember("a", in: nil, current: "b"), ["a"])
        XCTAssertEqual(ThreadSwitch.remember("a", in: ["mcp:a", "c"], current: "b"), ["c", "a"])
        XCTAssertEqual(ThreadSwitch.remember("a", in: ["b", "c"], current: "mcp:b"), ["c", "a"])
        let many = (0..<30).map(String.init)
        XCTAssertEqual(ThreadSwitch.remember("x", in: many, current: nil).count, ThreadSwitch.historyLimit)
    }

    func testReplacingTheAgentRemembersTheOldThread() throws {
        let (store, card) = try setUpCard()
        store.setAgent(CardAgent(threadID: "mcp:next", status: .starting), for: card.id)
        XCTAssertEqual(store.card(card.id)?.pastThreadIDs, ["mcp:last"])
        // Updates of the same thread and detaching don't.
        store.setAgent(CardAgent(threadID: "mcp:next", status: .running), for: card.id)
        store.setAgent(nil, for: card.id)
        XCTAssertEqual(store.card(card.id)?.pastThreadIDs, ["mcp:last"])
    }

    func testCandidatesSameTitleOrPastRunningFirstNeverOthers() throws {
        let (store, card) = try setUpCard()
        let other = try XCTUnwrap(store.addCard(title: "Other", boardID: card.boardID, columnID: card.columnID))
        store.setAgent(CardAgent(threadID: "theirs", status: .running), for: other.id)
        var c = try XCTUnwrap(store.card(card.id))
        c.pastThreadIDs = ["renamed"]
        store.updateCard(c)
        c = try XCTUnwrap(store.card(card.id))

        let threads = [
            thread("last", .completed, settled: true),                  // the current one
            thread("mcp:failed", .failed, updated: 30),
            thread("mcp:orphan", .running, updated: 10),
            thread("renamed", .completed, title: "Something else", updated: 20),
            thread("theirs", .running, updated: 40),                    // another card's
            thread("unrelated", .running, title: "Fix login", updated: 50),
        ]
        let ids = ThreadSwitch.candidates(for: c, threads: threads, data: store.data).map(\.id)
        XCTAssertEqual(ids, ["mcp:orphan", "mcp:failed", "renamed"])
    }

    func testSwitchLinksTheThreadAndKeepsTheOldOne() async throws {
        let (store, card) = try setUpCard()
        let monitor = AgentMonitor(store: store)
        monitor.showThread = { id in
            T3ThreadSnapshot(threadID: id, status: .running, pendingRequestCount: 0, pullRequests: [], settled: false)
        }
        monitor.waitingRequests = { _ in nil }
        monitor.backgroundWork = { _ in nil }
        monitor.visits = { [:] }
        monitor.unsettledThreads = { [] }
        monitor.postNotification = { _, _, _, _, _ in }
        var sent: [String] = []
        monitor.sendToThread = { _, m in sent.append(m) }
        monitor.settleThread = { _, _ in XCTFail("Nothing is settled") }
        monitor.canSettle = { false }

        await monitor.switchThread(cardID: card.id, to: thread("mcp:orphan", .running))
        let after = try XCTUnwrap(store.card(card.id))
        XCTAssertEqual(after.agent?.threadID, "mcp:orphan")
        XCTAssertEqual(after.agent?.status, .running)
        XCTAssertNil(after.agent?.settled)
        XCTAssertEqual(after.agent?.titlePrefixed, true, "Never renamed")
        XCTAssertEqual(after.pastThreadIDs, ["mcp:last"])
        XCTAssertEqual(after.columnID, card.columnID, "Not moved by the switch")
        XCTAssertTrue(sent.isEmpty)

        // And back.
        await monitor.switchThread(cardID: card.id, to: thread("mcp:last", .completed, settled: true))
        XCTAssertEqual(store.card(card.id)?.agent?.threadID, "mcp:last")
        XCTAssertEqual(store.card(card.id)?.pastThreadIDs, ["mcp:orphan"])
    }
}
