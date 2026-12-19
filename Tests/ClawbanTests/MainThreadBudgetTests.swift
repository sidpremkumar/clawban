import XCTest
@testable import Clawban

/// Times main-actor paths against a large store (many boards, thousands of cards, hundreds of PRs), to catch work
/// that grows with the user's data and stalls the main thread on a slower Mac.
@MainActor
final class MainThreadBudgetTests: XCTestCase {
    struct Big {
        var store: AppStore
        var fileURL: URL
        var agentCardIDs: [UUID]
        var prURLs: [String]
    }

    /// 40 boards × 75 cards (3,000), two thirds with agents, ~500 PR refs, a captain and minion per board and a
    /// long inbox history on each.
    static func bigStore(boards nBoards: Int = 40, cardsPerBoard: Int = 75) -> Big {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("budget-\(UUID().uuidString).json")
        let store = AppStore(fileURL: url)
        var boards: [Board] = []
        var cards: [Card] = []
        var agentIDs: [UUID] = []
        var prs: [String] = []
        let statuses: [AgentStatus] = [.running, .waiting, .completed, .failed, .completed, .completed]
        for b in 0..<nBoards {
            var board = Board(name: "Board \(b)", columns: Board.projectColumns())
            board.t3 = T3Link(projectID: "p-\(b)", projectTitle: "p\(b)", workspaceRoot: "/tmp/p\(b)", baseBranch: "main")
            board.mate = MateLink(threadID: "mate-\(b)", instructionsVersion: MateUpdates.currentVersion)
            board.minion = MateLink(threadID: "minion-\(b)", instructionsVersion: MateUpdates.currentVersion)
            board.sortOrder = Double(b)
            var inbox: [InboxItem] = []
            for i in 0..<60 {
                let created: Date = Date.now.addingTimeInterval(Double(-i * 600))
                let resolved: Date? = i > 5 ? Date.now.addingTimeInterval(Double(-i * 300)) : nil
                let detail = String(repeating: "detail ", count: 30)
                inbox.append(InboxItem(kind: .fyi, summary: "Item \(i) on board \(b)", detail: detail,
                                       createdAt: created, resolvedAt: resolved))
            }
            board.inbox = inbox
            for i in 0..<cardsPerBoard {
                let col = board.columns[i % board.columns.count].id
                var agent: CardAgent?
                if i % 3 != 0 {
                    let n = b * 1000 + i
                    let refs = i % 2 == 0
                        ? [PullRequestRef(number: n, url: "https://github.com/acme/repo\(b % 5)/pull/\(n)", state: i % 4 == 0 ? "merged" : "open")]
                        : []
                    prs += refs.map(\.url)
                    agent = CardAgent(threadID: "t-\(b)-\(i)", link: "t3://thread/\(b)-\(i)", status: statuses[i % statuses.count],
                                      branch: "clawban/x-\(i)", pullRequests: refs,
                                      lastMessage: String(repeating: "Did the thing. ", count: 20),
                                      startedAt: .now.addingTimeInterval(-3600), updatedAt: .now.addingTimeInterval(-60))
                }
                let card = Card(boardID: board.id, columnID: col, title: "Card \(b)-\(i) with a reasonably long title",
                                notes: String(repeating: "Notes line. ", count: 40), labels: ["a", "b"],
                                sortOrder: Double(i), agent: agent)
                if agent != nil { agentIDs.append(card.id) }
                cards.append(card)
            }
            boards.append(board)
        }
        store.syncMutate { data in
            data.boards = boards
            data.cards = cards
        }
        store.saveNow()
        return Big(store: store, fileURL: url, agentCardIDs: agentIDs, prURLs: prs)
    }

    private func time(_ label: String, _ body: () -> Void) -> TimeInterval {
        let start = CFAbsoluteTimeGetCurrent()
        body()
        let t = CFAbsoluteTimeGetCurrent() - start
        print(String(format: "BUDGET %@: %.1f ms", label, t * 1000))
        return t
    }

    private func timeAsync(_ label: String, _ body: () async -> Void) async -> TimeInterval {
        let start = CFAbsoluteTimeGetCurrent()
        await body()
        let t = CFAbsoluteTimeGetCurrent() - start
        print(String(format: "BUDGET %@: %.1f ms", label, t * 1000))
        return t
    }

    private func monitor(for store: AppStore) -> AgentMonitor {
        let monitor = AgentMonitor(store: store)
        monitor.showThread = { id in
            T3ThreadSnapshot(threadID: id, link: nil, status: .completed, pendingRequestCount: 0, branch: nil,
                             worktreePath: nil, pullRequests: [], lastAssistantMessage: "msg \(UUID())", updatedAt: .now)
        }
        monitor.waitingRequests = { _ in nil }
        monitor.backgroundWork = { _ in nil }
        monitor.postNotification = { _, _, _, _, _ in }
        monitor.sendToThread = { _, _ in }
        monitor.settleThread = { _, _ in }
        monitor.canSettle = { false }
        monitor.canRetitle = { false }
        monitor.canMessageThreads = { false }
        monitor.userMessages = { _ in [:] }
        monitor.visits = { [:] }
        monitor.unsettledThreads = { [] }
        monitor.runSignatures = { [:] }
        monitor.failureDetail = { _ in nil }
        monitor.latestRun = { _ in nil }
        monitor.isAppActive = { true }
        return monitor
    }

    // MARK: Budgets

    /// One agent's update used to diff every card and rebuild every board's summary: ~37 ms (debug) per write at
    /// 3,000 cards, so a poll that updated a few hundred agents held the main thread for many seconds.
    func testSingleCardWritesStayCheapOnABigStore() {
        let big = Self.bigStore()
        let store = big.store
        for id in store.allBoardIDs { _ = store.summary(for: id) }

        let writes = time("200 setAgent at 3,000 cards") {
            for (n, id) in big.agentCardIDs.prefix(200).enumerated() {
                var a = store.card(id)!.agent!
                a.lastMessage = "update \(n)"
                store.setAgent(a, for: id)
            }
        }
        // Force a distinct cards array buffer so `full` measures a true full-store card diff (otherwise the CoW
        // buffer-identity check short-circuits `publishChanges(from: store.storage)` in O(1)).
        var distinctOld = store.storage
        distinctOld.cards.reserveCapacity(distinctOld.cards.count + 1)
        let full = time("200 full diffs at 3,000 cards") {
            for _ in 0..<200 { store.publishChanges(from: distinctOld) }
        }
        let cowShortCircuit = time("200 CoW unchanged diffs at 3,000 cards") {
            for _ in 0..<200 { store.publishChanges(from: store.storage) }
        }
        XCTAssertLessThan(cowShortCircuit, full / 10, "Unchanged CoW buffer should short-circuit in O(1)")
        XCTAssertLessThan(writes, full / 5, "Single-card writes should stay far cheaper than a full card diff")

        let board = store.boards[0]
        let ids = store.cards(in: board.id).map(\.id)
        let moves = time("100 moveCard at 3,000 cards") {
            for (n, id) in ids.prefix(100).enumerated() {
                let col = board.columns[n % board.columns.count].id
                store.moveCard(id, toColumn: col, dropped: n % 2 == 0)
            }
        }
        XCTAssertLessThan(moves * 2, full / 5, "A move should publish only that board's cards (100 moves vs 200 full diffs)")
    }

    /// The agent poll's store work for a few hundred agent cards (every agent is refreshed after a launch).
    func testPollOfManyAgentsStaysCheap() async {
        let big = Self.bigStore(boards: 10, cardsPerBoard: 60)
        for id in big.store.allBoardIDs { _ = big.store.summary(for: id) }
        let monitor = monitor(for: big.store)
        let t = await timeAsync("pollOnce, \(big.agentCardIDs.count) agents refreshed") { await monitor.pollOnce() }
        XCTAssertLessThan(t, 15, "One poll after launch")
    }

    // MARK: Same result as a full recompute

    /// The targeted publish (`writeCard`, `writeCards`) leaves every summary, signal and aggregate as a full diff
    /// would.
    func testTargetedPublishMatchesAFullRecompute() throws {
        let big = Self.bigStore(boards: 4, cardsPerBoard: 30)
        let store = big.store
        for id in store.allBoardIDs { _ = store.summary(for: id) }
        let boards = store.boards

        let first = try XCTUnwrap(big.agentCardIDs.first)
        let signal = store.cardSignal(first)
        let layout = store.layoutSignal(boards[0].id)
        let otherLayout = store.layoutSignal(boards[1].id)
        func version(_ s: StoreSignal) -> Int { Mirror(reflecting: s).descendant("_version") as? Int ?? -1 }
        let (v0, l0, o0) = (version(signal), version(layout), version(otherLayout))

        // An agent that needs input, one that failed, one that finished: the waiting list and groups change.
        var a = try XCTUnwrap(store.card(first)?.agent)
        a.status = a.status == .waiting ? .running : .waiting
        store.setAgent(a, for: first)
        XCTAssertGreaterThan(version(signal), v0, "The card's own signal is bumped")
        XCTAssertEqual(version(layout), l0, "An agent change doesn't move cards")
        for (n, id) in big.agentCardIDs.dropFirst().prefix(12).enumerated() {
            var a = try XCTUnwrap(store.card(id)?.agent)
            a.status = n % 3 == 0 ? .failed : n % 3 == 1 ? .running : .completed
            a.lastFinishedAt = .now
            store.setAgent(a, for: id)
        }
        // Moves within and across columns, and an edit.
        let cards0 = store.cards(in: boards[0].id)
        store.moveCard(cards0[0].id, toColumn: boards[0].columns[4].id)
        XCTAssertGreaterThan(version(layout), l0, "A move bumps its board's layout")
        XCTAssertEqual(version(otherLayout), o0, "…and not another board's")
        store.moveCard(cards0[1].id, toColumn: cards0[2].columnID, before: cards0[2].id, dropped: true)
        var edited = cards0[3]
        edited.title = "Renamed"
        edited.columnID = boards[0].columns[0].id
        store.updateCard(edited)

        for b in store.storage.boards {
            let cards = store.storage.cards.filter { $0.boardID == b.id && !$0.pendingArchive }
            let fresh = BoardSummary.Values(board: b, cards: cards)
            let s = store.summary(for: b.id)
            XCTAssertEqual(s.openCount, fresh.openCount, b.name)
            XCTAssertEqual(s.cardIDs, fresh.cardIDs, b.name)
            XCTAssertEqual(s.needingUserIDs, fresh.needingUserIDs, b.name)
            XCTAssertEqual(s.activeIDs, fresh.activeIDs, b.name)
            XCTAssertEqual(s.prRefs, fresh.prRefs, b.name)
        }
        let groups = store.agentGroups, waiting = store.needingUserIDs
        store.refreshAggregates()
        XCTAssertEqual(store.agentGroups, groups)
        XCTAssertEqual(store.needingUserIDs, waiting)

        // Sort orders in the dropped-into column are dense and the dropped card sits before its target.
        let column = store.cards(in: boards[0].id, column: cards0[2].columnID)
        XCTAssertEqual(column.map(\.sortOrder), (0..<column.count).map(Double.init))
        let order = column.map(\.id)
        XCTAssertLessThan(try XCTUnwrap(order.firstIndex(of: cards0[1].id)), try XCTUnwrap(order.firstIndex(of: cards0[2].id)))
    }

    func testUnchangedWriteNotifiesNothing() throws {
        let big = Self.bigStore(boards: 2, cardsPerBoard: 10)
        let id = try XCTUnwrap(big.agentCardIDs.first)
        let signal = big.store.cardSignal(id)
        func version(_ s: StoreSignal) -> Int { Mirror(reflecting: s).descendant("_version") as? Int ?? -1 }
        let v0 = version(signal)
        big.store.setAgent(big.store.card(id)?.agent, for: id)
        XCTAssertEqual(version(signal), v0)
    }

    /// The store saves off the main thread, the latest state last, however fast the writes come.
    func testSaveWritesTheLatestState() async throws {
        let big = Self.bigStore(boards: 3, cardsPerBoard: 20)
        let id = try XCTUnwrap(big.agentCardIDs.first)
        for n in 0..<20 {
            var a = try XCTUnwrap(big.store.card(id)?.agent)
            a.lastMessage = "write \(n)"
            big.store.setAgent(a, for: id)
        }
        try await Task.sleep(for: .seconds(1.5))
        let reloaded = AppStore(fileURL: big.fileURL)
        XCTAssertEqual(reloaded.card(id)?.agent?.lastMessage, "write 19")
    }

    // MARK: Secondary index & Big-O regression tests

    /// Secondary indexes (`card`, `board`, `cards(in:)`, `cardsWithPR`, `cardWithT3Thread`) stay exact across
    /// adds, edits, moves, batch writes and deletes, and stay O(1) at 3,000 cards.
    func testSecondaryIndexesStayConsistentAcrossMutations() throws {
        let big = Self.bigStore(boards: 40, cardsPerBoard: 75)
        let store = big.store
        let board = store.boards[0]
        let sampleID = try XCTUnwrap(big.agentCardIDs.first)
        let samplePR = try XCTUnwrap(big.prURLs.first)

        // 3,000 indexed point lookups should be sub-millisecond in debug, well under 50 ms even on a slow runner.
        var found = 0
        let lookupTime = time("3,000 indexed card/PR lookups") {
            for id in big.agentCardIDs.prefix(1500) {
                if store.card(id) != nil { found += 1 }
            }
            for url in big.prURLs.prefix(500) {
                if !store.cardsWithPR(url).isEmpty { found += 1 }
            }
            for _ in 0..<1000 {
                if store.board(board.id) != nil { found += 1 }
            }
        }
        XCTAssertEqual(found, 3000)
        XCTAssertLessThan(lookupTime, 0.25)

        // Add -> edit -> move -> delete updates every secondary index.
        let added = try XCTUnwrap(store.addCard(title: "Indexed card", boardID: board.id, columnID: board.columns[0].id))
        XCTAssertEqual(store.card(added.id)?.title, "Indexed card")
        XCTAssertTrue(store.cardIDs(in: board.id, column: board.columns[0].id).contains(added.id))

        let newPR = "https://github.com/acme/indexed/pull/99999"
        let threadID = "t-indexed-99999"
        store.setAgent(CardAgent(threadID: threadID, status: .running,
                                 pullRequests: [PullRequestRef(number: 99999, url: newPR, state: "open")]),
                       for: added.id)
        XCTAssertEqual(store.cardWithT3Thread(threadID)?.id, added.id)
        XCTAssertEqual(store.cardsWithPR(newPR).map(\.id), [added.id])

        store.moveCard(added.id, toColumn: board.columns[2].id)
        XCTAssertFalse(store.cardIDs(in: board.id, column: board.columns[0].id).contains(added.id))
        XCTAssertTrue(store.cardIDs(in: board.id, column: board.columns[2].id).contains(added.id))

        store.deleteCard(added.id)
        XCTAssertNil(store.card(added.id))
        XCTAssertNil(store.cardWithT3Thread(threadID))
        XCTAssertTrue(store.cardsWithPR(newPR).isEmpty)
        XCTAssertNotNil(store.card(sampleID))
        XCTAssertFalse(store.cardsWithPR(samplePR).isEmpty)
    }

    func testScopedTokenStoreIndexedAuthAndBatchRevoke() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("tok-idx-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = ScopedTokenStore(directory: dir)
        let boardID = UUID()
        var tokens: [(agentID: String, raw: String)] = []
        for i in 0..<25 {
            let aid = "cb_\(SecureFileIO.randomHex(byteCount: 16))"
            let url = try store.issuePendingToken(role: .card, boardID: boardID, cardID: UUID(), agentID: aid)
            let raw = try String(contentsOf: url, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
            try store.activateToken(agentID: aid, blockID: "block:b\(i)")
            tokens.append((aid, raw))
        }
        // Authenticate every issued token via O(1) hash index.
        for (aid, raw) in tokens {
            guard case .scoped(let rec) = store.authenticate(authorizationHeader: "Bearer \(raw)", masterToken: "master") else {
                return XCTFail("Expected scoped auth for \(aid)")
            }
            XCTAssertEqual(rec.agentID, aid)
        }
        // Batch revoke first 20 tokens in one registry write.
        store.revokeTokens(agentIDs: tokens.prefix(20).map(\.agentID))
        for (aid, raw) in tokens.prefix(20) {
            XCTAssertEqual(store.authenticate(authorizationHeader: "Bearer \(raw)", masterToken: "master"), .unauthorized, aid)
        }
        for (aid, raw) in tokens.dropFirst(20) {
            if case .scoped(let rec) = store.authenticate(authorizationHeader: "Bearer \(raw)", masterToken: "master") {
                XCTAssertEqual(rec.agentID, aid)
            } else {
                XCTFail("Token \(aid) should remain active")
            }
        }
        // Reload from disk preserves remaining 5 tokens in both primary and hash indexes.
        let reloaded = ScopedTokenStore(directory: dir)
        XCTAssertEqual(reloaded.allRecords.count, 5)
        for (aid, raw) in tokens.dropFirst(20) {
            if case .scoped(let rec) = reloaded.authenticate(authorizationHeader: "Bearer \(raw)", masterToken: "master") {
                XCTAssertEqual(rec.agentID, aid)
            } else {
                XCTFail("Reloaded token \(aid) should authenticate")
            }
        }
    }

    func testMateTranscriptOutOfOrderMergeAndStringHelpers() {
        var items: [TranscriptItem] = []
        let batch1 = [
            TranscriptItem(id: "a", ordinal: 10, status: .completed, streaming: false, updatedAt: "t1",
                           kind: .message(isUser: true, text: "hi", images: [], fromAgent: false)),
            TranscriptItem(id: "c", ordinal: 30, status: .completed, streaming: false, updatedAt: "t2",
                           kind: .message(isUser: false, text: "done", images: [], fromAgent: false)),
        ]
        XCTAssertTrue(MateTranscript.mergeItems(batch1, into: &items))
        XCTAssertEqual(items.map(\.id), ["a", "c"])

        // Out-of-order insertion + in-place update should sort once and keep exact order.
        let batch2 = [
            TranscriptItem(id: "b", ordinal: 20, status: .completed, streaming: false, updatedAt: "t3",
                           kind: .reasoning(text: "thinking")),
            TranscriptItem(id: "z", ordinal: 5, status: .completed, streaming: false, updatedAt: "t3",
                           kind: .notice(text: "start", isError: false)),
            TranscriptItem(id: "c", ordinal: 30, status: .completed, streaming: false, updatedAt: "t4",
                           kind: .message(isUser: false, text: "done!", images: [], fromAgent: false)),
        ]
        XCTAssertTrue(MateTranscript.mergeItems(batch2, into: &items))
        XCTAssertEqual(items.map(\.id), ["z", "a", "b", "c"])
        XCTAssertFalse(MateTranscript.mergeItems(batch2, into: &items), "Identical re-merge should report unchanged")

        // firstLine fast path matches multiline & truncation rules.
        XCTAssertEqual(MateTranscript.firstLine("\n\n  hello world  \nsecond line", max: 50), "hello world …")
        XCTAssertEqual(MateTranscript.firstLine("short", max: 50), "short")
        XCTAssertEqual(MateTranscript.firstLine(String(repeating: "a", count: 80), max: 10), "aaaaaaaaaa…")
    }

    func testPRLogicSinglePassAggregatesAndFilterCounts() {
        let d1 = PRDetails(url: "https://github.com/a/b/pull/1", number: 1, title: "Open green", state: "open",
                           isDraft: false, review: .reviewRequired, checks: .passing, additions: 10, deletions: 2,
                           headRefName: "f1", mergeable: .mergeable)
        let d2 = PRDetails(url: "https://github.com/a/b/pull/2", number: 2, title: "Failing checks", state: "open",
                           isDraft: false, review: .changesRequested, checks: .failing, additions: 5, deletions: 5,
                           headRefName: "f2", mergeable: .conflicting)
        let d3 = PRDetails(url: "https://github.com/a/b/pull/3", number: 3, title: "Merged", state: "merged",
                           isDraft: false, review: .approved, checks: .passing, additions: 1, deletions: 0,
                           headRefName: "f3", mergeable: .unknown)
        let refs = [
            PullRequestRef(number: 1, url: d1.url, state: "open"),
            PullRequestRef(number: 2, url: d2.url, state: "open"),
            PullRequestRef(number: 3, url: d3.url, state: "merged"),
        ]
        let pairs: [(PullRequestRef, PRDetails?)] = [(refs[0], d1), (refs[1], d2), (refs[2], d3)]
        XCTAssertEqual(PRLogic.aggregate(pairs), .failing)
        let cardID = UUID()
        let items = pairs.map { PRItem(cardID: cardID, ref: $0.0, details: $0.1) }
        let counts = PRLogic.filterCounts(items)
        XCTAssertEqual(counts[.all], 3)
        XCTAssertEqual(counts[.open], 2)
        XCTAssertEqual(counts[.failing], 1)
        XCTAssertEqual(counts[.needsReview], 1)
        XCTAssertEqual(counts[.merged], 1)
        XCTAssertEqual(PRLogic.sorted(items).map(\.ref.number), [2, 1, 3])
    }
}
