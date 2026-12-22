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
        let asking = try card("Asking", CardAgent(threadID: "t-3", status: .waiting, pendingRequestCount: 1))
        let failed = try card("Failed", CardAgent(threadID: "t-4", status: .failed))

        let ids = Set(store.agentCardsInFlight.map(\.id))
        XCTAssertTrue(ids.contains(running.id))
        XCTAssertTrue(ids.contains(background.id), "Held by T3 for background work: still in flight")
        XCTAssertTrue(ids.contains(asking.id))
        XCTAssertTrue(ids.contains(failed.id), "A failed run waits on the user (Retry in T3)")
        XCTAssertEqual(held.symbol, "hourglass")

        let groups = store.agentCardsByGroup
        XCTAssertEqual(groups.map(\.group), [.failed, .needsInput, .running, .background], "Urgent first; empty groups left out")
        XCTAssertEqual(groups.first { $0.group == .background }?.cards.map(\.id), [background.id])
        XCTAssertEqual(store.agentGroup(try XCTUnwrap(store.card(failed.id))), .failed)
        // The published aggregates (one pass with a board dictionary) agree with the queries.
        XCTAssertEqual(store.agentGroups.map(\.group), groups.map(\.group))
        XCTAssertEqual(store.agentGroups.map(\.ids), groups.map { $0.cards.map(\.id) })
        XCTAssertEqual(store.needingUserIDs, store.cardsNeedingUser.map(\.id))

        // Settled, or in Done/Canceled: filed away, not listed.
        var settled = CardAgent(threadID: "t-5", status: .failed)
        settled.settled = true
        let settledCard = try card("Settled", settled)
        let doneCard = try XCTUnwrap(store.addCard(title: "Done", boardID: board.id,
                                                   columnID: try XCTUnwrap(board.column(for: .done)).id))
        store.setAgent(CardAgent(threadID: "t-6", status: .failed), for: doneCard.id)
        let later = Set(store.agentCardsInFlight.map(\.id))
        XCTAssertFalse(later.contains(settledCard.id))
        XCTAssertFalse(later.contains(doneCard.id))
        XCTAssertEqual(store.cardsNeedingUser.map(\.id).first, failed.id)
        XCTAssertEqual(store.needingUserIDs, store.cardsNeedingUser.map(\.id))
        XCTAssertEqual(store.agentGroups.map(\.ids), store.agentCardsByGroup.map { $0.cards.map(\.id) })
    }

    // MARK: To Review

    func testOpenPRNotWorkingGoesToReview() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-review-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        let board = store.addBoard(Board(name: "Work", columns: Board.projectColumns()))
        let review = try XCTUnwrap(board.column(for: .review)).id
        let done = try XCTUnwrap(board.column(for: .done)).id
        let pr = PullRequestRef(number: 7, url: "https://github.com/o/r/pull/7", state: "open")
        func card(_ title: String, _ status: AgentStatus, column: UUID, prs: [PullRequestRef] = [pr],
                  edit: (inout CardAgent) -> Void = { _ in }) throws -> Card {
            let c = try XCTUnwrap(store.addCard(title: title, boardID: board.id, columnID: column))
            var a = CardAgent(threadID: UUID().uuidString, status: status)
            a.pullRequests = prs
            edit(&a)
            store.setAgent(a, for: c.id)
            return try XCTUnwrap(store.card(c.id))
        }
        let toReview = try card("PR waiting", .completed, column: review)
        let asking = try card("PR but asking", .waiting, column: review) { $0.pendingRequestCount = 1 }
        let running = try card("PR, still running", .running, column: review)
        let inDone = try card("PR in Done", .completed, column: done)
        let settled = try card("Settled", .completed, column: review) { $0.settled = true }
        let merged = try card("Merged", .completed, column: review,
                              prs: [PullRequestRef(number: 8, url: "https://github.com/o/r/pull/8", state: "merged")])

        XCTAssertEqual(store.agentGroup(toReview), .toReview)
        XCTAssertEqual(store.agentGroup(asking), .needsInput, "Needs input wins")
        XCTAssertEqual(store.agentGroup(running), .running)
        XCTAssertNil(store.agentGroup(inDone), "Done/Canceled columns are excluded")
        XCTAssertFalse(store.isToReview(inDone))
        XCTAssertNil(store.agentGroup(settled))
        XCTAssertNil(store.agentGroup(merged), "Merged PRs aren't waiting on review")

        let ids = Set(store.agentCardsInFlight.map(\.id))
        XCTAssertTrue(ids.contains(toReview.id))
        XCTAssertFalse(ids.contains(inDone.id))
        XCTAssertEqual(store.agentCardsByGroup.map(\.group), [.needsInput, .toReview, .running],
                       "To Review sits after Your Turn and before Running")
        XCTAssertEqual(store.agentCardsByGroup.first { $0.group == .toReview }?.cards.map(\.id), [toReview.id])
    }

    func testReviewStatusSummary() {
        func ref(_ n: Int, _ state: String? = "open") -> PullRequestRef {
            PullRequestRef(number: n, url: "https://github.com/o/r/pull/\(n)", state: state)
        }
        func details(_ n: Int, review: PRReview = .reviewRequired, checks: PRChecks = .passing,
                     queue: Int? = nil, queued: Bool = false) -> PRDetails {
            PRDetails(url: "https://github.com/o/r/pull/\(n)", number: n, title: "PR \(n)", state: "open", isDraft: false,
                      review: review, checks: checks, inMergeQueue: queued, queuePosition: queue)
        }

        XCTAssertNil(PRLogic.reviewStatus([]))
        XCTAssertNil(PRLogic.reviewStatus([(ref(1, "merged"), nil)]))

        // Without gh: just the number.
        let bare = PRLogic.reviewStatus([(ref(5), nil)])
        XCTAssertEqual(bare?.review, nil)
        XCTAssertEqual(bare?.text, "PR #5")

        let approvedQueued = PRLogic.reviewStatus([(ref(9), details(9, review: .approved, queue: 2, queued: true))])
        XCTAssertEqual(approvedQueued?.review, .approved)
        XCTAssertEqual(approvedQueued?.inMergeQueue, true)
        XCTAssertEqual(approvedQueued?.text, "PR #9 · Approved · In merge queue #2")

        // Several PRs: the failing one is shown, with a count.
        let several = PRLogic.reviewStatus([
            (ref(10), details(10, review: .approved)),
            (ref(11), details(11, review: .changesRequested, checks: .failing)),
            (ref(12, "merged"), nil),
        ])
        XCTAssertEqual(several?.number, 11)
        XCTAssertEqual(several?.liveCount, 2)
        XCTAssertEqual(several?.checksFailing, true)
        XCTAssertEqual(several?.text, "PR #11 · Changes requested · Checks failing · +1 more open PR")

        let pending = PRLogic.reviewStatus([(ref(3), details(3, review: .none))])
        XCTAssertEqual(pending?.review, .pending)
        XCTAssertEqual(pending?.text, "PR #3 · Review pending")
    }
}

@MainActor
final class DismissTurnTests: XCTestCase {
    func testDismissHidesYourTurnUntilAgentWorksAgain() {
        var a = CardAgent(threadID: "t-1", status: .completed)
        XCTAssertTrue(a.finishedAwaitingUser)
        a.turnDismissed = true
        XCTAssertFalse(a.finishedAwaitingUser, "Dismissed: not flagged")
        let json = try! JSONEncoder().encode(a)
        XCTAssertEqual(try! JSONDecoder().decode(CardAgent.self, from: json).turnDismissed, true)
    }

    func testRefreshClearsDismissalWhenAgentRunsAgain() async throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-dismiss-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        let board = store.addBoard(Board(name: "W", columns: Board.projectColumns()))
        let card = try XCTUnwrap(store.addCard(title: "Wait a week", boardID: board.id,
                                               columnID: try XCTUnwrap(board.column(for: .todo)).id))
        var agent = CardAgent(threadID: "t-1", status: .completed)
        agent.turnDismissed = true
        store.setAgent(agent, for: card.id)
        let monitor = AgentMonitor(store: store)
        monitor.waitingRequests = { _ in nil }
        monitor.backgroundWork = { _ in nil }
        monitor.postNotification = { _, _, _, _, _ in }
        monitor.showThread = { id in T3ThreadSnapshot(threadID: id, status: .completed, pendingRequestCount: 0, pullRequests: []) }
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(store.card(card.id)?.agent?.turnDismissed, true, "Still idle: stays dismissed")
        monitor.showThread = { id in T3ThreadSnapshot(threadID: id, status: .running, pendingRequestCount: 0, pullRequests: []) }
        await monitor.refresh(cardID: card.id)
        XCTAssertNil(store.card(card.id)?.agent?.turnDismissed)
    }
}
