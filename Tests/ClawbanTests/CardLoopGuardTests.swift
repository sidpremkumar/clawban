import XCTest
@testable import Clawban

@MainActor
final class CardLoopGuardTests: XCTestCase {
    private var dir: URL!

    override func setUpWithError() throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-loop-guard-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: dir)
    }

    private func makeStoreAndCard(
        withMate: Bool = true,
        withMinion: Bool = false,
        status: AgentStatus = .completed,
        prURL: String? = "https://github.com/demo/repo/pull/34",
        prNumber: Int = 34
    ) throws -> (AppStore, Board, Card) {
        let store = AppStore(fileURL: dir.appendingPathComponent("\(UUID().uuidString).json"))
        var b = Board(name: "Trailhead", columns: Board.projectColumns())
        b.t3 = T3Link(projectID: "p1", projectTitle: "trailhead", workspaceRoot: "/tmp/trailhead", baseBranch: "main")
        if withMate { b.mate = MateLink(threadID: "mate-thread-1") }
        if withMinion { b.minion = MateLink(threadID: "minion-thread-1") }
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: .review)).id
        let card = try XCTUnwrap(store.addCard(title: "Fix search filters", boardID: board.id, columnID: col))
        let prs = prURL.map { [PullRequestRef(number: prNumber, url: $0, state: "open")] } ?? []
        store.setAgent(
            CardAgent(
                threadID: "agent-thread-1",
                status: status,
                branch: "clawban/trl-15",
                pullRequests: prs,
                startedAt: Date().addingTimeInterval(-3600),
                updatedAt: Date().addingTimeInterval(-1800),
                lastFinishedAt: status == .completed ? Date().addingTimeInterval(-1800) : nil,
                failedAt: status == .failed ? Date().addingTimeInterval(-1800) : nil,
                launchedByClawban: true
            ),
            for: card.id
        )
        return (store, try XCTUnwrap(store.board(board.id)), try XCTUnwrap(store.card(card.id)))
    }

    private func snapshot(_ id: String, status: AgentStatus = .completed) -> T3ThreadSnapshot {
        T3ThreadSnapshot(
            threadID: id,
            link: nil,
            status: status,
            pendingRequestCount: 0,
            branch: nil,
            worktreePath: nil,
            pullRequests: [],
            lastAssistantMessage: nil,
            updatedAt: nil
        )
    }

    private func prDetails(
        url: String = "https://github.com/demo/repo/pull/34",
        number: Int = 34,
        state: String = "open",
        isDraft: Bool = false,
        review: PRReview = .reviewRequired,
        checks: PRChecks,
        headSHA: String?
    ) -> PRDetails {
        PRDetails(
            url: url,
            number: number,
            title: "Search: filter by distance and difficulty",
            state: state,
            isDraft: isDraft,
            review: review,
            checks: checks,
            headRefName: "clawban/trl-15",
            headSHA: headSHA
        )
    }

    // MARK: 1. Failure classification & signature normalization

    func testFailureClassifierDetectsEnvironmentalAndLoopKinds() {
        XCTAssertEqual(CardLoopGuard.classify(text: "Please run `gh auth login` to refresh", defaultKind: .steerLoop), .authExpired)
        XCTAssertEqual(CardLoopGuard.classify(text: "HTTP 401 Unauthorized from GitHub API", defaultKind: .ciLoop), .authExpired)
        XCTAssertEqual(CardLoopGuard.classify(text: "OAuth token expired for workspace", defaultKind: .steerLoop), .authExpired)

        XCTAssertEqual(CardLoopGuard.classify(text: "zsh: xcodegen: command not found", defaultKind: .steerLoop), .missingExe)
        XCTAssertEqual(CardLoopGuard.classify(text: "env: node: No such file or directory", defaultKind: .steerLoop), .missingExe)

        XCTAssertEqual(CardLoopGuard.classify(text: "Error: unknown flag: --foo", defaultKind: .steerLoop), .badArgs)
        XCTAssertEqual(CardLoopGuard.classify(text: "git: invalid option -- 'Z'", defaultKind: .steerLoop), .badArgs)

        XCTAssertEqual(CardLoopGuard.classify(text: "ios-tests failed on line 14012", defaultKind: .ciLoop), .ciLoop)
        XCTAssertEqual(CardLoopGuard.classify(text: "Unit test assertion failed", defaultKind: .steerLoop), .steerLoop)
        XCTAssertEqual(CardLoopGuard.classify(text: nil, defaultKind: .ciLoop), .ciLoop)
    }

    func testSignatureNormalizationCollapsesVolatileTokens() {
        let a = CardLoopGuard.normalizeSignature(
            "2026-12-20T18:10:01Z Failed commit a1b2c3d4 in 4m12s for 12345678-1234-1234-1234-1234567890ab",
            fallback: "ci_loop"
        )
        let b = CardLoopGuard.normalizeSignature(
            "2026-12-20T19:45:59Z   Failed   commit f9e8d7c6 in 12.4s for abcdefab-cdef-abcd-efab-cdefabcdefab",
            fallback: "ci_loop"
        )
        XCTAssertEqual(a, b)
    }

    // MARK: 2. Repeated polls deduplicate; ordinary steers count zero

    func testRepeatedPollsOfSameFailureCountOnce() throws {
        let (store, _, card) = try makeStoreAndCard()
        let monitor = AgentMonitor(store: store)
        let failing = prDetails(checks: .failing, headSHA: "aaa1111")

        // Three polls of the exact same failing commit/SHA must count as 1, not 3.
        monitor.prDetailsChanged(old: nil, new: failing)
        monitor.prDetailsChanged(old: failing, new: failing)
        monitor.prDetailsChanged(old: failing, new: failing)

        let updated = try XCTUnwrap(store.card(card.id))
        let loop = try XCTUnwrap(updated.agent?.loopState)
        XCTAssertEqual(loop.kind, .ciLoop)
        XCTAssertEqual(loop.bounceCount, 1)
        XCTAssertEqual(loop.seenAttemptKeys.count, 1)
        XCTAssertFalse(loop.isPaused)
        XCTAssertNil(loop.inboxItemID)
        XCTAssertTrue(store.board(card.boardID)?.openInbox.isEmpty == true)
    }

    func testOrdinaryCoordinatorSteersWithoutFailureCountZero() async throws {
        let (store, board, card) = try makeStoreAndCard()
        let router = ToolRouter(store: store, linear: nil, agents: nil)
        var sentCount = 0
        router.t3Conversation = { id, _ in
            (self.snapshot(id), [])
        }
        router.t3Send = { _, _ in sentCount += 1 }
        let mateCtx = ToolContext(t3ThreadID: board.mate?.threadID)

        for i in 1...4 {
            let res = await router.call(
                name: "clawban_send_to_agent",
                arguments: ["card": card.id.uuidString, "message": "Status check \(i)?"],
                context: mateCtx
            )
            XCTAssertFalse(res.isError, res.text)
        }

        XCTAssertEqual(sentCount, 4)
        XCTAssertNil(store.card(card.id)?.agent?.loopState, "Ordinary steers with no failure must count as 0")
    }

    // MARK: 3. 3-bounce pause & deduplicated Inbox escalation

    func testThreeDistinctBouncesAutoPauseAndDeduplicateInboxItem() throws {
        let (store, board, card) = try makeStoreAndCard(withMate: true, withMinion: true)
        let monitor = AgentMonitor(store: store)

        let f1 = prDetails(checks: .failing, headSHA: "111aaaa")
        let f2 = prDetails(checks: .failing, headSHA: "222bbbb")
        let f3 = prDetails(checks: .failing, headSHA: "333cccc")
        let f4 = prDetails(checks: .failing, headSHA: "444dddd")

        monitor.prDetailsChanged(old: nil, new: f1)
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.bounceCount, 1)
        XCTAssertFalse(store.card(card.id)?.agent?.isLoopPaused == true)

        monitor.prDetailsChanged(old: f1, new: f2)
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.bounceCount, 2)
        XCTAssertFalse(store.card(card.id)?.agent?.isLoopPaused == true)

        monitor.prDetailsChanged(old: f2, new: f3)
        let pausedCard = try XCTUnwrap(store.card(card.id))
        let pausedLoop = try XCTUnwrap(pausedCard.agent?.loopState)
        XCTAssertEqual(pausedLoop.bounceCount, 3)
        XCTAssertTrue(pausedLoop.isPaused)
        XCTAssertEqual(pausedLoop.badgeLabel, "Loop paused · 3x CI")
        let inboxID = try XCTUnwrap(pausedLoop.inboxItemID)

        let openItemsAfter3 = try XCTUnwrap(store.board(board.id)).openInbox
        XCTAssertEqual(openItemsAfter3.count, 1)
        XCTAssertEqual(openItemsAfter3.first?.id, inboxID)
        XCTAssertEqual(openItemsAfter3.first?.kind, .action)
        XCTAssertEqual(openItemsAfter3.first?.cardID, card.id)
        XCTAssertTrue(try XCTUnwrap(store.board(board.id)).inboxItemNeedsUser(openItemsAfter3[0]))

        // A 4th distinct failing commit increments bounceCount but must NOT file a duplicate Inbox item.
        monitor.prDetailsChanged(old: f3, new: f4)
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.bounceCount, 4)
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.inboxItemID, inboxID)
        XCTAssertEqual(store.board(board.id)?.openInbox.count, 1)
    }

    // MARK: 4. Clean resets: passing checks (independent of review readiness), human messages, explicit reset

    func testPassingChecksResetEvenOnDraftAndApprovedPRs() throws {
        let (store, board, card) = try makeStoreAndCard()
        let monitor = AgentMonitor(store: store)

        // Trip 3x CI loop.
        for sha in ["aaa1111", "bbb2222", "ccc3333"] {
            monitor.prDetailsChanged(old: nil, new: prDetails(checks: .failing, headSHA: sha))
        }
        let inboxID = try XCTUnwrap(store.card(card.id)?.agent?.loopState?.inboxItemID)
        XCTAssertTrue(store.card(card.id)?.agent?.isLoopPaused == true)
        XCTAssertEqual(store.board(board.id)?.openInbox.count, 1)

        // Draft PR with passing checks is NOT `PRTransition.isReady`, yet MUST reset the loop & resolve Inbox!
        let draftPassing = prDetails(isDraft: true, review: .none, checks: .passing, headSHA: "ddd4444")
        XCTAssertFalse(PRTransition.isReady(draftPassing))
        monitor.prDetailsChanged(old: prDetails(checks: .failing, headSHA: "ccc3333"), new: draftPassing)

        XCTAssertNil(store.card(card.id)?.agent?.loopState)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)
        XCTAssertEqual(store.board(board.id)?.resolvedInbox.first?.id, inboxID)

        // Trip again and verify approved PR (also not `PRTransition.isReady`) resets on passing checks.
        for sha in ["eee5555", "fff6666", "0007777"] {
            monitor.prDetailsChanged(old: nil, new: prDetails(checks: .failing, headSHA: sha))
        }
        XCTAssertTrue(store.card(card.id)?.agent?.isLoopPaused == true)
        let approvedPassing = prDetails(isDraft: false, review: .approved, checks: .passing, headSHA: "1118888")
        XCTAssertFalse(PRTransition.isReady(approvedPassing))
        monitor.prDetailsChanged(old: nil, new: approvedPassing)

        XCTAssertNil(store.card(card.id)?.agent?.loopState)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)
    }

    func testHumanMessageViaT3UserMessagesResetsLoopAndResolvesInbox() async throws {
        let (store, board, card) = try makeStoreAndCard(withMate: false)
        let monitor = AgentMonitor(store: store)
        let threadID = try XCTUnwrap(card.agent?.threadID)

        for sha in ["aaa1111", "bbb2222", "ccc3333"] {
            monitor.prDetailsChanged(old: nil, new: prDetails(checks: .failing, headSHA: sha))
        }
        let inboxID = try XCTUnwrap(store.card(card.id)?.agent?.loopState?.inboxItemID)
        XCTAssertTrue(store.card(card.id)?.agent?.isLoopPaused == true)

        // First poll establishes baseline message (must not reset).
        nonisolated(unsafe) var currentMessage = T3UserMessages.Message(id: "turn-1", text: "Initial note")
        monitor.userMessages = { ids in
            ids.contains(threadID) ? [threadID: currentMessage] : [:]
        }
        await monitor.reportUserMessages()
        XCTAssertTrue(store.card(card.id)?.agent?.isLoopPaused == true)

        // New genuine human message in T3 resets the loop and resolves its Inbox item.
        currentMessage = T3UserMessages.Message(id: "turn-2", text: "I fixed the test fixture, try again")
        await monitor.reportUserMessages()
        XCTAssertNil(store.card(card.id)?.agent?.loopState)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)
        XCTAssertEqual(store.board(board.id)?.resolvedInbox.first?.id, inboxID)
    }

    // MARK: 5. MCP sendToAgent gate, reset_loop: true, and TOCTOU pre-send recheck

    func testSendToAgentRefusesAutomatedCallWhenPausedAndAllowsResetLoop() async throws {
        let (store, board, card) = try makeStoreAndCard(withMate: true, withMinion: true)
        let router = ToolRouter(store: store, linear: nil, agents: nil)
        var sentMessages: [String] = []
        router.t3Conversation = { id, _ in
            (self.snapshot(id), [])
        }
        router.t3Send = { _, msg in sentMessages.append(msg) }

        for i in 1...3 {
            CardLoopGuard.recordFailure(
                cardID: card.id,
                runOrHeadID: "run:\(i)",
                failureText: "gh auth login required",
                defaultKind: .steerLoop,
                in: store
            )
        }
        let inboxID = try XCTUnwrap(store.card(card.id)?.agent?.loopState?.inboxItemID)
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.kind, .authExpired)
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.badgeLabel, "Auth expired")

        // Automated captain call refused.
        let mateRes = await router.call(
            name: "clawban_send_to_agent",
            arguments: ["card": card.id.uuidString, "message": "Try again"],
            context: ToolContext(t3ThreadID: board.mate?.threadID)
        )
        XCTAssertTrue(mateRes.isError)
        XCTAssertTrue(mateRes.text.contains("Automated steering is paused"))
        XCTAssertTrue(sentMessages.isEmpty)

        // Automated minion call refused.
        let minionRes = await router.call(
            name: "clawban_send_to_agent",
            arguments: ["card": card.id.uuidString, "message": "Try again"],
            context: ToolContext(t3ThreadID: board.minion?.threadID)
        )
        XCTAssertTrue(minionRes.isError)
        XCTAssertTrue(sentMessages.isEmpty)

        // Passing `reset_loop: true` clears the loop state, resolves Inbox, and sends.
        let resetRes = await router.call(
            name: "clawban_send_to_agent",
            arguments: ["card": card.id.uuidString, "message": "Auth refreshed, resume", "reset_loop": true],
            context: ToolContext(t3ThreadID: board.mate?.threadID)
        )
        XCTAssertFalse(resetRes.isError, resetRes.text)
        XCTAssertEqual(sentMessages, ["Auth refreshed, resume"])
        XCTAssertNil(store.card(card.id)?.agent?.loopState)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)
        XCTAssertEqual(store.board(board.id)?.resolvedInbox.first?.id, inboxID)
    }

    func testPreSendRecheckCatchesTOCTOUPauseDuringAsyncLookup() async throws {
        let (store, board, card) = try makeStoreAndCard(withMate: true)
        let router = ToolRouter(store: store, linear: nil, agents: nil)
        var sentCount = 0

        // Card starts with 2 bounces (NOT paused yet).
        CardLoopGuard.recordFailure(cardID: card.id, runOrHeadID: "sha-1", failureText: "CI failed", defaultKind: .ciLoop, in: store)
        CardLoopGuard.recordFailure(cardID: card.id, runOrHeadID: "sha-2", failureText: "CI failed", defaultKind: .ciLoop, in: store)
        XCTAssertFalse(store.card(card.id)?.agent?.isLoopPaused == true)

        // During the async T3 conversation lookup, the 3rd distinct failure trips the circuit breaker.
        router.t3Conversation = { id, _ in
            await MainActor.run {
                CardLoopGuard.recordFailure(cardID: card.id, runOrHeadID: "sha-3", failureText: "CI failed", defaultKind: .ciLoop, in: store)
            }
            return (self.snapshot(id), [])
        }
        router.t3Send = { _, _ in sentCount += 1 }

        let res = await router.call(
            name: "clawban_send_to_agent",
            arguments: ["card": card.id.uuidString, "message": "Retry CI"],
            context: ToolContext(t3ThreadID: board.mate?.threadID)
        )
        XCTAssertTrue(res.isError, "Pre-send TOCTOU recheck must refuse automated send after pause landed during async lookup")
        XCTAssertEqual(sentCount, 0)
    }

    // MARK: 6. Nudger suppression & backward-compatible persistence

    func testNudgerSuppressedWhileLoopPaused() throws {
        let (store, _, card) = try makeStoreAndCard(withMate: true, status: .completed, prURL: nil)
        let now = Date()

        // Without loop pause, Nudger considers this card waiting & due (after firstAfter).
        let unpausedBoard = try XCTUnwrap(store.board(card.boardID))
        let unpausedCard = try XCTUnwrap(store.card(card.id))
        XCTAssertTrue(Nudger.mateHasIt(unpausedCard, on: unpausedBoard, now: now))
        XCTAssertNotNil(Nudger.due(unpausedCard, on: unpausedBoard, now: now))

        // Pause the card's loop circuit breaker. Even if its Inbox item is absent, Nudger must suppress nudges.
        var agent = try XCTUnwrap(unpausedCard.agent)
        agent.loopState = CardLoopState(
            kind: .steerLoop,
            bounceCount: 3,
            seenAttemptKeys: ["r1|e", "r2|e", "r3|e"],
            lastFailureSignature: "e",
            pausedAt: now,
            inboxItemID: nil,
            summary: "3 distinct failures"
        )
        store.setAgent(agent, for: card.id)

        let pausedBoard = try XCTUnwrap(store.board(card.boardID))
        let pausedCard = try XCTUnwrap(store.card(card.id))
        XCTAssertFalse(Nudger.mateHasIt(pausedCard, on: pausedBoard, now: now))
        XCTAssertNil(Nudger.due(pausedCard, on: pausedBoard, now: now))
    }

    func testBackwardCompatibleCardAgentDecodingWithoutLoopState() throws {
        let legacyJSON = """
        {
          "threadID": "legacy-thread",
          "status": "completed",
          "pendingRequestCount": 0,
          "pullRequests": [],
          "startedAt": 0
        }
        """.data(using: .utf8)!
        let decoded = try JSONDecoder().decode(CardAgent.self, from: legacyJSON)
        XCTAssertNil(decoded.loopState)
        XCTAssertFalse(decoded.isLoopPaused)
    }

    // MARK: 7. Hands-off suppression & nil-timestamp dedup

    func testHandsOffCardsNeverTripAgentOrPRLoopBreakerOrFileInbox() throws {
        let (store, board, card) = try makeStoreAndCard(withMate: true, status: .failed)
        let monitor = AgentMonitor(store: store)
        store.setHandsOff(true, cardID: card.id)

        // PR failures via both single and batch handlers must be ignored while hands-off is ON.
        for sha in ["111aaaa", "222bbbb", "333cccc"] {
            monitor.prDetailsChanged(old: nil, new: prDetails(checks: .failing, headSHA: sha))
        }
        monitor.prDetailsBatchChanged([(old: nil, new: prDetails(checks: .failing, headSHA: "444dddd"))])
        XCTAssertNil(store.card(card.id)?.agent?.loopState)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)

        // Agent failure polls with distinct timestamps must also be ignored while hands-off is ON.
        let base = Date(timeIntervalSince1970: 2_000_000)
        for i in 0..<4 {
            var agent = try XCTUnwrap(store.card(card.id)?.agent)
            agent.status = .failed
            agent.failure = "Build failed"
            agent.failedAt = base.addingTimeInterval(Double(i * 60))
            monitor.recordAgentFailureLoop(cardID: card.id, agent: agent, at: base.addingTimeInterval(Double(i * 60)))
        }
        XCTAssertNil(store.card(card.id)?.agent?.loopState)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)

        // Once hands-off is turned OFF, 3 distinct failing SHAs trip normally.
        store.setHandsOff(false, cardID: card.id)
        for sha in ["555eeee", "666ffff", "7770000"] {
            monitor.prDetailsChanged(old: nil, new: prDetails(checks: .failing, headSHA: sha))
        }
        XCTAssertTrue(store.card(card.id)?.agent?.isLoopPaused == true)
        XCTAssertEqual(store.board(board.id)?.openInbox.count, 1)
    }

    func testHandsOffGateCoversDirectRecordFailureCallers() throws {
        let (store, board, card) = try makeStoreAndCard(withMate: true)
        store.setHandsOff(true, cardID: card.id)

        for i in 1...4 {
            let outcome = CardLoopGuard.recordFailure(
                cardID: card.id, runOrHeadID: "sha-\(i)", failureText: "CI failed", defaultKind: .ciLoop, in: store
            )
            XCTAssertNil(outcome)
        }
        XCTAssertNil(store.card(card.id)?.agent?.loopState)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)
    }

    func testPRResetsStillClearAPausedCardWhileHandsOff() throws {
        for resolving in [prDetails(checks: .passing, headSHA: "999aaaa"),
                          prDetails(state: "merged", checks: .passing, headSHA: "999aaaa")] {
            let (store, board, card) = try makeStoreAndCard(withMate: true)
            let monitor = AgentMonitor(store: store)
            for sha in ["111aaaa", "222bbbb", "333cccc"] {
                monitor.prDetailsChanged(old: nil, new: prDetails(checks: .failing, headSHA: sha))
            }
            XCTAssertTrue(store.card(card.id)?.agent?.isLoopPaused == true)

            // Someone takes the paused card over by hand, then the PR goes green or merges.
            store.setHandsOff(true, cardID: card.id)
            monitor.prDetailsChanged(old: nil, new: resolving)
            XCTAssertNil(store.card(card.id)?.agent?.loopState, "state: \(resolving.state)")
            XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)
        }
    }

    func testLegacyAgentFailureWithoutTimestampsDeduplicatesAcrossConsecutivePolls() throws {
        let (store, board, card) = try makeStoreAndCard(withMate: true, status: .failed, prURL: nil)
        let monitor = AgentMonitor(store: store)
        var legacyAgent = try XCTUnwrap(store.card(card.id)?.agent)
        legacyAgent.status = .failed
        legacyAgent.failure = "Exit code 1"
        legacyAgent.failedAt = nil
        legacyAgent.updatedAt = nil
        store.setAgent(legacyAgent, for: card.id)

        // Polling the same timestamp-less failure at 5 different wall-clock times must count ONCE, never trip.
        let t0 = Date(timeIntervalSince1970: 2_000_000)
        for step in 0..<5 {
            monitor.recordAgentFailureLoop(cardID: card.id, agent: legacyAgent, at: t0.addingTimeInterval(Double(step * 15)))
        }
        let afterLegacyPolls = try XCTUnwrap(store.card(card.id)?.agent?.loopState)
        XCTAssertEqual(afterLegacyPolls.bounceCount, 1)
        XCTAssertFalse(afterLegacyPolls.isPaused)
        XCTAssertTrue(store.board(board.id)?.openInbox.isEmpty == true)

        // Two subsequent distinct timestamped failures do advance bounceCount to 3 and pause.
        var retry2 = legacyAgent
        retry2.failedAt = t0.addingTimeInterval(300)
        monitor.recordAgentFailureLoop(cardID: card.id, agent: retry2, at: t0.addingTimeInterval(300))
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.bounceCount, 2)
        XCTAssertFalse(store.card(card.id)?.agent?.isLoopPaused == true)

        var retry3 = legacyAgent
        retry3.failedAt = t0.addingTimeInterval(600)
        monitor.recordAgentFailureLoop(cardID: card.id, agent: retry3, at: t0.addingTimeInterval(600))
        XCTAssertEqual(store.card(card.id)?.agent?.loopState?.bounceCount, 3)
        XCTAssertTrue(store.card(card.id)?.agent?.isLoopPaused == true)
        XCTAssertEqual(store.board(board.id)?.openInbox.count, 1)
    }
}
