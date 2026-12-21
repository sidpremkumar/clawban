import Foundation
import XCTest
@testable import Clawban

/// S2: Verifies the centralized per-card automation gate (`CardAutomationGate`) and atomic `AppStore.setHandsOff`:
/// turning `hands-off` ON suppresses auto-move (`advance`, `returnToReview`, `reopen`), `settleDoneCards`
/// (T3 + Rex worktree removal), `Nudger`, card-bound `PRWatches`, and card-bound queued outbox lines without
/// disturbing unrelated watches or cards, and records audit lines to `moves.log`.
@MainActor
final class HandsOffLockTests: XCTestCase {
    private var tempDir: URL!
    private var auditLines: [String] = []

    override func setUpWithError() throws {
        try super.setUpWithError()
        tempDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("clawban-s2-handsoff-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
        auditLines = []
        CardAutomationGate.logSink = { [weak self] line in self?.auditLines.append(line) }
    }

    override func tearDown() {
        CardAutomationGate.logSink = nil
        try? FileManager.default.removeItem(at: tempDir)
        super.tearDown()
    }

    private let t3Project = T3Link(projectID: "p-1", projectTitle: "repo", workspaceRoot: "/nonexistent/repo")
    private let openPR1 = PullRequestRef(number: 101, url: "https://github.com/o/r/pull/101", state: "open")
    private let mergedPR1 = PullRequestRef(number: 101, url: "https://github.com/o/r/pull/101", state: "merged")
    private let openPR2 = PullRequestRef(number: 102, url: "https://github.com/o/r/pull/102", state: "open")

    private func makeRig(column: ColumnRole = .todo, agent: CardAgent? = nil) throws -> (AppStore, AgentMonitor, Board, Card) {
        let store = AppStore(fileURL: tempDir.appendingPathComponent("store.json"))
        var b = Board(name: "Release", columns: Board.projectColumns())
        b.t3 = t3Project
        b.mate = MateLink(threadID: "mate-1")
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: column))
        let card = try XCTUnwrap(store.addCard(title: "DB migration", boardID: board.id, columnID: col.id))
        if let agent { store.setAgent(agent, for: card.id) }
        let monitor = AgentMonitor(store: store)
        monitor.postNotification = { _, _, _, _, _ in }
        monitor.waitingRequests = { _ in nil }
        monitor.backgroundWork = { _ in nil }
        monitor.visits = { [:] }
        monitor.unsettledThreads = { [] }
        monitor.sendToThread = { _, _ in }
        monitor.settleThread = { _, _ in }
        monitor.canSettle = { true }
        monitor.canMessageThreads = { true }
        monitor.latestRun = { _ in InboxActions.LatestRun(active: false, endedAt: .distantPast) }
        return (store, monitor, store.board(board.id)!, store.card(card.id)!)
    }

    private func role(of cardID: UUID, in store: AppStore) -> ColumnRole? {
        guard let c = store.card(cardID), let b = store.board(c.boardID) else { return nil }
        return b.columns.first { $0.id == c.columnID }?.role
    }

    // MARK: - Auto-move (advance, returnToReview, reopen)

    func testHandsOffBlocksAdvanceReturnToReviewAndReopen() async throws {
        let (store, monitor, board, card) = try makeRig(
            column: .todo,
            agent: CardAgent(threadID: "t-1", status: .idle)
        )
        var fakeStatus: AgentStatus = .idle
        var fakePRs: [PullRequestRef] = []
        var fakeSettled = false
        monitor.showThread = { id in
            T3ThreadSnapshot(threadID: id, status: fakeStatus, pendingRequestCount: 0,
                             pullRequests: fakePRs, settled: fakeSettled)
        }

        // Turn hands-off ON via unified setter.
        store.setHandsOff(true, cardID: card.id)
        XCTAssertEqual(store.card(card.id)?.isHandsOff, true)
        XCTAssertTrue(auditLines.contains { $0.contains("hands-off ON") }, "Audit log must record hands-off ON")

        // 1. advance to In Progress blocked when agent starts running.
        fakeStatus = .running
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(role(of: card.id, in: store), .todo, "advance to In Progress must be blocked")

        // 2. advance to Review / Done blocked when PR opens / merges.
        fakeStatus = .completed
        fakePRs = [openPR1]
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(role(of: card.id, in: store), .todo, "advance to Review must be blocked")

        fakePRs = [mergedPR1]
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(role(of: card.id, in: store), .todo, "advance to Done must be blocked")

        // 3. returnToReview blocked when card is in Done with merged PR and opens a new PR.
        let doneCol = try XCTUnwrap(board.column(for: .done))
        store.moveCard(card.id, toColumn: doneCol.id)
        var settledMerged = CardAgent(threadID: "t-1", status: .completed, pullRequests: [mergedPR1])
        settledMerged.settled = true
        store.setAgent(settledMerged, for: card.id)

        fakePRs = [mergedPR1, openPR2]
        fakeSettled = true
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(role(of: card.id, in: store), .done, "returnToReview must be blocked while hands-off")

        // 4. reopen blocked when thread is unsettled in T3.
        fakeSettled = false
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(role(of: card.id, in: store), .done, "reopen must be blocked while hands-off")

        // Turning hands-off OFF logs OFF and restores auto-move.
        store.setHandsOff(false, cardID: card.id)
        XCTAssertTrue(auditLines.contains { $0.contains("hands-off OFF") })
        store.moveCard(card.id, toColumn: try XCTUnwrap(board.column(for: .review)).id)
        var openAgent = CardAgent(threadID: "t-1", status: .completed, pullRequests: [openPR1])
        openAgent.settled = false
        store.setAgent(openAgent, for: card.id)
        fakePRs = [mergedPR1]
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(role(of: card.id, in: store), .done, "Auto-move resumes once hands-off is OFF")
    }

    // MARK: - Auto-settle + Rex worktree removal

    func testHandsOffBlocksAutoSettleForBothT3AndRex() async throws {
        // T3 card in Done
        let (store, monitor, board, t3Card) = try makeRig(
            column: .done,
            agent: CardAgent(threadID: "t-done", status: .completed, pullRequests: [mergedPR1])
        )
        var settledT3: [String] = []
        monitor.settleThread = { id, _ in settledT3.append(id) }
        store.setHandsOff(true, cardID: t3Card.id)

        await monitor.settleDoneCards()
        XCTAssertEqual(settledT3, [], "Hands-off T3 card in Done must NOT be auto-settled")
        XCTAssertTrue(auditLines.contains { $0.contains("suppressed auto-settle") })

        // Rex card in Done with autoRemovesCleanWorktree = true
        let spyRex = SpyRexRuntime()
        let runtimes = RuntimeRegistry(runtimes: [T3Runtime(), spyRex], rexEnabledChecker: { true })
        let rexMonitor = AgentMonitor(store: store, runtimes: runtimes)
        rexMonitor.canSettle = { true }
        var rexBoard = Board(name: "RexOps", columns: Board.projectColumns(),
                             rex: RexWorkspaceLink(repoPath: "/tmp/rex", repoTitle: "rex", autoRemoveCleanWorktree: true))
        rexBoard = store.addBoard(rexBoard)
        let rexDone = try XCTUnwrap(rexBoard.column(for: .done))
        let rexCard = try XCTUnwrap(store.addCard(title: "Rex task", boardID: rexBoard.id, columnID: rexDone.id))
        let ref = RexAgentRef(
            agentID: "cb_44444444444444444444444444444444",
            sessionID: "session:01a2726e-b61e-7e66-9b31-597c4e9d9d77",
            windowID: "window:01a2726e-b62f-72e9-a4b5-76d02c01e3ab",
            blockID: "block:01a2726e-b61e-7f43-9f7e-50d7a73c0099",
            cli: .claude,
            worktreeKind: .clove
        )
        store.setAgent(CardAgent(threadID: "rex:\(ref.blockID)", status: .completed, runtime: .rex, rex: ref), for: rexCard.id)
        store.setHandsOff(true, cardID: rexCard.id)

        await rexMonitor.settleDoneCards()
        XCTAssertEqual(spyRex.settleCalls.count, 0, "Hands-off Rex card must NOT be auto-settled or have its worktree removed")

        // Unrelated non-hands-off card in same Done column still settles cleanly.
        let normalDone = try XCTUnwrap(store.addCard(title: "Normal done", boardID: board.id,
                                                     columnID: try XCTUnwrap(board.column(for: .done)).id))
        store.setAgent(CardAgent(threadID: "t-normal", status: .completed, pullRequests: [mergedPR1]), for: normalDone.id)
        await monitor.settleDoneCards()
        XCTAssertEqual(settledT3, ["t-normal"])
    }

    // MARK: - Nudger & Outbox suppression (card-scoped only)

    func testHandsOffSuppressesOnlyThatCardsNudgesAndOutboxLines() async throws {
        let now = Date(timeIntervalSince1970: 2_000_000)
        let (store, monitor, board, cardA) = try makeRig(
            column: .inProgress,
            agent: CardAgent(threadID: "t-a", status: .completed, lastFinishedAt: now - 20 * 60)
        )
        let cardB = try XCTUnwrap(store.addCard(title: "Other card", boardID: board.id,
                                                columnID: try XCTUnwrap(board.column(for: .inProgress)).id))
        store.setAgent(CardAgent(threadID: "t-b", status: .completed, lastFinishedAt: now - 20 * 60), for: cardB.id)

        monitor.now = { now }
        monitor.mateBatchDelay = .seconds(60)
        let sent = SentBox()
        monitor.sendToThread = { thread, text in sent.append(thread, text) }

        // Trigger nudges for BOTH cards -> queued into mateOutbox.
        monitor.sendNudges()
        XCTAssertNotNil(store.card(cardA.id)?.agent?.nudge)
        XCTAssertNotNil(store.card(cardB.id)?.agent?.nudge)

        // Toggle hands-off ON for cardA ONLY before flush!
        store.setHandsOff(true, cardID: cardA.id)
        XCTAssertNil(store.card(cardA.id)?.agent?.nudge, "Card A's nudge state should be cleared")
        XCTAssertNotNil(store.card(cardB.id)?.agent?.nudge, "Card B's nudge state must stay intact")
        XCTAssertTrue(auditLines.contains { $0.contains("suppressed 1 queued message(s)") })

        // Also verify Nudger.due refuses cardA while allowing cardB.
        XCTAssertNil(Nudger.due(try XCTUnwrap(store.card(cardA.id)), on: board, now: now + 3 * 3600))
        XCTAssertNotNil(Nudger.due(try XCTUnwrap(store.card(cardB.id)), on: board, now: now + 3 * 3600))

        // Flush outbox -> ONLY cardB's nudge goes out!
        monitor.flushMateOutbox()
        try await Task.sleep(for: .milliseconds(80))
        XCTAssertEqual(sent.items.count, 1)
        let delivered = try XCTUnwrap(sent.items.first?.text)
        XCTAssertFalse(delivered.contains("DB migration"), "Card A's queued nudge must be suppressed")
        XCTAssertTrue(delivered.contains("Other card"), "Card B's queued nudge must still be delivered")
    }

    func testHandsOffSuppressesRetryingOutboxBatchForOnlyThatCard() throws {
        let now = Date(timeIntervalSince1970: 2_000_000)
        let cardA = UUID()
        let cardB = UUID()
        var outbox = CoordinatorOutbox()
        outbox.enqueue("[Clawban] A line", for: "mate-1", cardID: cardA)
        outbox.enqueue("[Clawban] B line", for: "mate-1", cardID: cardB)
        let batches = outbox.takeDue(now: now)
        XCTAssertEqual(batches.count, 1)
        _ = outbox.failed(batches[0].id, error: "timeout", now: now)

        let dropped = outbox.drop(cardID: cardA)
        XCTAssertEqual(dropped.removedLines, 1)
        XCTAssertEqual(outbox.retrying.count, 1)
        XCTAssertEqual(outbox.retrying[0].lines, ["[Clawban] B line"])
    }

    // MARK: - PRWatches card provenance & hands-off suppression

    func testHandsOffClearsOnlyCardBoundPRWatchesAndLeavesUnrelatedWatchesIntact() async throws {
        let now = Date(timeIntervalSince1970: 2_000_000)
        let (store, monitor, board, cardA) = try makeRig(
            column: .review,
            agent: CardAgent(threadID: "t-a", status: .completed, pullRequests: [openPR1])
        )
        let cardB = try XCTUnwrap(store.addCard(title: "Keep watching", boardID: board.id,
                                                columnID: try XCTUnwrap(board.column(for: .review)).id))
        store.setAgent(CardAgent(threadID: "t-b", status: .completed, pullRequests: [openPR2]), for: cardB.id)

        let standaloneURL = "https://github.com/o/r/pull/999"
        let router = ToolRouter(store: store, linear: nil, agents: monitor)
        let mateCtx = ToolContext(t3ThreadID: "mate-1")

        // Watch PR for cardA, PR for cardB, and an unrelated standalone PR.
        let r1 = await router.call(name: "clawban_watch_pr", arguments: ["pr": openPR1.url], context: mateCtx)
        let r2 = await router.call(name: "clawban_watch_pr", arguments: ["pr": openPR2.url], context: mateCtx)
        let r3 = await router.call(name: "clawban_watch_pr", arguments: ["pr": standaloneURL], context: mateCtx)
        XCTAssertFalse(r1.isError, r1.text)
        XCTAssertFalse(r2.isError, r2.text)
        XCTAssertFalse(r3.isError, r3.text)

        let watchesBefore = try XCTUnwrap(store.board(board.id)?.prWatches)
        XCTAssertEqual(watchesBefore.first { $0.url == openPR1.url }?.cardID, cardA.id)
        XCTAssertEqual(watchesBefore.first { $0.url == openPR2.url }?.cardID, cardB.id)
        XCTAssertNil(watchesBefore.first { $0.url == standaloneURL }?.cardID)

        // Toggle hands-off ON for cardA -> clears ONLY cardA's PR watch!
        store.setHandsOff(true, cardID: cardA.id)
        let watchesAfter = try XCTUnwrap(store.board(board.id)?.prWatches)
        XCTAssertEqual(Set(watchesAfter.map(\.url)), [openPR2.url, standaloneURL])
        XCTAssertTrue(auditLines.contains { $0.contains("cleared 1 PR watch(es)") })

        // Attempting to re-watch cardA's PR while hands-off is refused.
        let refused = await router.call(name: "clawban_watch_pr", arguments: ["pr": openPR1.url], context: mateCtx)
        XCTAssertTrue(refused.isError)
        XCTAssertTrue(refused.text.contains("hands-off"))

        // Even if a watch for cardA was injected directly (bypassing setHandsOff), deliverWatchedPRs still gates it.
        store.updatePRWatches(boardID: board.id) { list in
            list.append(PRWatch(url: openPR1.url, number: 101, threadID: "mate-1", since: now - 300, cardID: cardA.id))
        }
        monitor.now = { now }
        monitor.prs.seed([
            PRDetails(url: openPR1.url, number: 101, title: "Card A PR", state: "merged", isDraft: false,
                      review: .approved, checks: .passing, inMergeQueue: false, mergeable: .mergeable),
            PRDetails(url: openPR2.url, number: 102, title: "Card B PR", state: "merged", isDraft: false,
                      review: .approved, checks: .passing, inMergeQueue: false, mergeable: .mergeable),
            PRDetails(url: standaloneURL, number: 999, title: "Standalone PR", state: "merged", isDraft: false,
                      review: .approved, checks: .passing, inMergeQueue: false, mergeable: .mergeable),
        ])
        let sent = SentBox()
        monitor.sendToThread = { thread, text in sent.append(thread, text) }
        await monitor.deliverWatchedPRs()

        XCTAssertEqual(sent.items.count, 1)
        let msg = try XCTUnwrap(sent.items.first?.text)
        XCTAssertFalse(msg.contains("#101"), "Hands-off card's PR watch must NOT deliver")
        XCTAssertTrue(msg.contains("#102"), "Unrelated card's PR watch must deliver")
        XCTAssertTrue(msg.contains("#999"), "Standalone PR watch must deliver")
    }
}

private final class SentBox: @unchecked Sendable {
    private let lock = NSLock()
    private var _items: [(thread: String, text: String)] = []
    var items: [(thread: String, text: String)] { lock.withLock { _items } }
    func append(_ thread: String, _ text: String) { lock.withLock { _items.append((thread, text)) } }
}

private final class SpyRexRuntime: AgentRuntime, @unchecked Sendable {
    let kind: AgentRuntimeKind = .rex
    let capabilities: RuntimeCapabilities = []
    let isInstalled: Bool = true
    private let lock = NSLock()
    private var _settleCalls: [(String, Bool)] = []
    var settleCalls: [(String, Bool)] { lock.withLock { _settleCalls } }

    func start(_ request: AgentStartRequest) async throws -> AgentStartResult {
        throw T3Error(message: "not used")
    }
    func send(to agent: CardAgent, message: String, automated: Bool) async throws {}
    func snapshot(for agent: CardAgent) async throws -> AgentSnapshot {
        AgentSnapshot(threadID: agent.threadID, runtime: .rex, status: .completed)
    }
    func settle(agent: CardAgent, settled: Bool, removeWorktree: Bool) async throws {
        lock.withLock { _settleCalls.append((agent.threadID, removeWorktree)) }
    }
    func open(agent: CardAgent) async -> String? { nil }
}
