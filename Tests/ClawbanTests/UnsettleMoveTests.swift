import SQLite3
import XCTest
@testable import Clawban

/// A thread unsettled in T3 moves its card back to In Progress ("Doing"). Fakes only: no real T3, no live Linear.
@MainActor
final class UnsettleMoveTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-unsettle-\(UUID()).json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private let project = T3Link(projectID: "p-1", projectTitle: "repo", workspaceRoot: "/nonexistent/repo")
    private let mergedPR = PullRequestRef(number: 7, url: "https://github.com/o/r/pull/7", state: "merged")

    private struct Rig {
        let store: AppStore
        let monitor: AgentMonitor
        let thread: UnsettleFake
        let board: Board
        let card: Card
    }

    private func rig(column: ColumnRole, agent: CardAgent, columns: [BoardColumn] = Board.personalColumns(),
                     configure: (inout Board) -> Void = { _ in }) throws -> Rig {
        let store = AppStore(fileURL: fileURL)
        var b = Board(name: "Mine", columns: columns)
        b.t3 = project
        configure(&b)
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: column))
        let card = try XCTUnwrap(store.addCard(title: "Fix login", boardID: board.id, columnID: col.id))
        store.setAgent(agent, for: card.id)
        let monitor = AgentMonitor(store: store)
        let thread = UnsettleFake()
        monitor.showThread = { id in thread.show(id) }
        monitor.waitingRequests = { _ in nil }
        monitor.backgroundWork = { _ in nil }
        monitor.visits = { [:] }
        monitor.unsettledThreads = { [] }
        monitor.postNotification = { _, _, _, _ in }
        monitor.sendToThread = { _, _ in }
        monitor.settleThread = { _, _ in }
        monitor.canSettle = { false }
        return Rig(store: store, monitor: monitor, thread: thread, board: board, card: card)
    }

    private func settledAgent(prs: [PullRequestRef] = []) -> CardAgent {
        var a = CardAgent(threadID: "t-1", status: .completed, pullRequests: prs)
        a.settled = true
        return a
    }

    private func role(_ r: Rig) -> ColumnRole? {
        guard let c = r.store.card(r.card.id) else { return nil }
        return r.store.board(c.boardID)?.columns.first { $0.id == c.columnID }?.role
    }

    func testUnsettledInT3MovesCardBackToDoing() async throws {
        var agent = settledAgent()
        agent.doneSettleHandled = true
        let r = try rig(column: .done, agent: agent)
        r.thread.settled = true
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .done, "Still settled")

        r.thread.settled = false
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .inProgress)
        let card = try XCTUnwrap(r.store.card(r.card.id))
        XCTAssertNil(card.agent?.settled)
        XCTAssertEqual(card.lastMove?.from, "Done")
        XCTAssertEqual(card.lastMove?.to, "Doing")
        XCTAssertEqual(card.lastMove?.by, "auto-move: its thread was unsettled in T3")
        XCTAssertNil(card.autoMove, "An auto-move, not the user's: auto-move stays on")

        // Out of Done: re-armed, so Clawban settles it again next time it lands in Done.
        await r.monitor.settleDoneCards()
        XCTAssertNil(r.store.card(r.card.id)?.agent?.doneSettleHandled)
    }

    func testUnsettleMovesBackFromReview() async throws {
        let r = try rig(column: .review, agent: settledAgent(), columns: Board.projectColumns())
        r.thread.settled = false
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .inProgress)
        XCTAssertEqual(r.store.card(r.card.id)?.lastMove?.to, "In Progress")
    }

    func testAlreadyInProgressStays() async throws {
        let r = try rig(column: .inProgress, agent: settledAgent())
        r.thread.settled = false
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .inProgress)
        XCTAssertNil(r.store.card(r.card.id)?.lastMove, "No move recorded")
    }

    func testAutoMoveOffStays() async throws {
        let r = try rig(column: .done, agent: settledAgent())
        r.store.setAutoMove(false, cardID: r.card.id)
        r.thread.settled = false
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .done)
        XCTAssertNil(r.store.card(r.card.id)?.agent?.settled, "Settled state still follows T3")
    }

    func testBoardAutoMoveOffStays() async throws {
        let r = try rig(column: .done, agent: settledAgent()) { $0.t3?.autoMoveCards = false }
        r.thread.settled = false
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .done)
    }

    func testFirstLookWithoutSettledStateDoesNothing() async throws {
        // Never known as settled (e.g. right after launch or import): an unsettled thread isn't a transition.
        let r = try rig(column: .done, agent: CardAgent(threadID: "t-1", status: .completed))
        r.thread.settled = false
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .done)
        r.thread.settled = nil
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .done)
    }

    func testSettlingDoesNotMove() async throws {
        let r = try rig(column: .inProgress, agent: CardAgent(threadID: "t-1", status: .completed))
        r.thread.settled = true
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .inProgress)
        XCTAssertEqual(r.store.card(r.card.id)?.agent?.settled, true)
    }

    func testLinearBoardMoveIsPushed() async throws {
        let r = try rig(column: .done, agent: settledAgent(), columns: Board.projectColumns()) {
            $0.linear = LinearLink(teamID: "t", teamKey: "ENG", teamName: "Eng")
        }
        r.store.syncMutate { data in
            for i in data.cards.indices { data.cards[i].dirty = false }
        }
        r.thread.settled = false
        await r.monitor.refresh(cardID: r.card.id)
        XCTAssertEqual(role(r), .inProgress)
        XCTAssertEqual(r.store.card(r.card.id)?.dirty, true, "Marked for the next Linear push")
    }

    // MARK: Merged cards (not polled otherwise)

    func testPollChecksSettledMergedCardOnlyWhenT3ShowsItUnsettled() async throws {
        let r = try rig(column: .done, agent: settledAgent(prs: [mergedPR]))
        r.thread.prs = [mergedPR]
        r.thread.settled = false
        await r.monitor.pollOnce()
        XCTAssertEqual(r.thread.shows, 0, "Merged and settled: not polled")
        XCTAssertEqual(role(r), .done)

        r.monitor.unsettledThreads = { ["t-1"] }
        await r.monitor.pollOnce()
        XCTAssertEqual(r.thread.shows, 1)
        XCTAssertEqual(role(r), .inProgress)
        XCTAssertNil(r.store.card(r.card.id)?.agent?.settled)
    }

    // MARK: Reading T3's state database

    func testUnsettledThreadIDsFromStateDB() throws {
        let path = FileManager.default.temporaryDirectory.appendingPathComponent("claw-t3-\(UUID()).sqlite").path
        defer { try? FileManager.default.removeItem(atPath: path) }
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(path, &db), SQLITE_OK)
        let sql = """
            CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT PRIMARY KEY, deleted_at TEXT, payload_json TEXT NOT NULL);
            INSERT INTO orchestration_v2_projection_threads VALUES
              ('unsettled', NULL, '{"settledAt":null,"unsettledAt":"2026-12-01T10:00:00.000Z"}'),
              ('resettled', NULL, '{"settledAt":"2026-12-02T10:00:00.000Z","unsettledAt":"2026-12-01T10:00:00.000Z"}'),
              ('unsettled-after', NULL, '{"settledAt":"2026-12-01T10:00:00.000Z","unsettledAt":"2026-12-02T10:00:00.000Z"}'),
              ('settled', NULL, '{"settledOverride":"settled","settledAt":"2026-12-01T10:00:00.000Z","unsettledAt":null}'),
              ('never', NULL, '{"title":"x"}'),
              ('deleted', '2026-12-03T10:00:00.000Z', '{"unsettledAt":"2026-12-01T10:00:00.000Z"}');
            """
        XCTAssertEqual(sqlite3_exec(db, sql, nil, nil, nil), SQLITE_OK)
        sqlite3_close(db)
        XCTAssertEqual(T3Unsettled.threadIDs(dbPath: path), ["unsettled", "unsettled-after"])
        XCTAssertEqual(T3Unsettled.threadIDs(dbPath: path + "-missing"), [])
    }
}

private final class UnsettleFake: @unchecked Sendable {
    private let lock = NSLock()
    private var _settled: Bool?
    private var _prs: [PullRequestRef] = []
    private var _shows = 0

    var settled: Bool? { get { lock.withLock { _settled } } set { lock.withLock { _settled = newValue } } }
    var prs: [PullRequestRef] { get { lock.withLock { _prs } } set { lock.withLock { _prs = newValue } } }
    var shows: Int { lock.withLock { _shows } }

    func show(_ id: String) -> T3ThreadSnapshot {
        lock.withLock {
            _shows += 1
            return T3ThreadSnapshot(threadID: id, status: .completed, pendingRequestCount: 0, pullRequests: _prs,
                                    settled: _settled)
        }
    }
}
