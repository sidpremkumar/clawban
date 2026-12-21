import SwiftUI
import XCTest
@testable import Clawban

/// Verifies the 3-zone card layout (Linear-style header, full-width title/status body, fixed action footer),
/// unified PR footer labels, and bounded layout across card states and hundreds of PRs.
final class CardLayoutTests: XCTestCase {
    private func ref(_ n: Int, state: String? = "open", repo: String = "demo/trailhead") -> PullRequestRef {
        PullRequestRef(number: n, url: "https://github.com/\(repo)/pull/\(n)", state: state, repository: repo)
    }

    private func details(
        _ n: Int,
        state: String = "open",
        draft: Bool = false,
        review: PRReview = .reviewRequired,
        checks: PRChecks = .passing,
        autoMerge: Bool = false,
        inMergeQueue: Bool = false,
        queuePosition: Int? = nil
    ) -> PRDetails {
        PRDetails(
            url: ref(n).url,
            number: n,
            title: "PR \(n)",
            state: state,
            isDraft: draft,
            review: review,
            checks: checks,
            inMergeQueue: inMergeQueue,
            queuePosition: queuePosition,
            autoMerge: autoMerge
        )
    }

    // MARK: CardPRFooterLabel

    func testSinglePRFooterLabels() {
        XCTAssertEqual(CardPRFooterLabel.text([]), "")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), nil)]), "Review #31")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), details(31, draft: true))]), "Draft #31")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), details(31, review: .approved))]), "Review #31 · approved")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), details(31, review: .changesRequested))]), "Review #31 · changes")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), details(31, checks: .failing))]), "Review #31 · failing")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), details(31, inMergeQueue: true, queuePosition: 2))]), "Review #31 · queue #2")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), details(31, review: .none, autoMerge: true))]), "Review #31 · auto-merge")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31, state: "merged"), nil)]), "Merged · #31")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(42, state: "closed"), nil)]), "Closed · #42")
    }

    func testMultiPRAndCompactFooterLabels() {
        let twoOpenOneFailing: [(PullRequestRef, PRDetails?)] = [
            (ref(1), details(1, checks: .failing)),
            (ref(2), details(2)),
        ]
        XCTAssertEqual(CardPRFooterLabel.text(twoOpenOneFailing), "Review 2 PRs · 1 failing")
        XCTAssertEqual(CardPRFooterLabel.text(twoOpenOneFailing, compact: true), "2 PRs")
        XCTAssertEqual(CardPRFooterLabel.text([(ref(31), nil)], compact: true), "#31")

        let oneOpenManyMerged: [(PullRequestRef, PRDetails?)] = [
            (ref(189, state: "open"), nil),
            (ref(188, state: "merged"), nil),
            (ref(187, state: "merged"), nil),
        ]
        XCTAssertEqual(CardPRFooterLabel.text(oneOpenManyMerged), "Review #189 · 2 merged")

        let allMerged: [(PullRequestRef, PRDetails?)] = [
            (ref(1, state: "merged"), nil),
            (ref(2, state: "merged"), nil),
        ]
        XCTAssertEqual(CardPRFooterLabel.text(allMerged), "2 PRs merged")
    }

    // MARK: CardHeaderMeta

    func testHeaderMetaVisibilityAndSecondaryText() {
        var board = Board(name: "Work", symbol: "leaf", columns: Board.projectColumns())
        var card = Card(boardID: board.id, columnID: board.columns[0].id, title: "Plain card")

        XCTAssertFalse(CardHeaderMeta.hasHeader(card, board: board, autoMove: true, includeDueInHeader: true))
        XCTAssertEqual(CardHeaderMeta.secondaryText(card), "")

        // Due date belongs to the backlog footer when includeDueInHeader is false, and to the header otherwise.
        card.dueDate = .now
        XCTAssertFalse(CardHeaderMeta.hasHeader(card, board: board, autoMove: true, includeDueInHeader: false))
        XCTAssertTrue(CardHeaderMeta.hasHeader(card, board: board, autoMove: true, includeDueInHeader: true))

        card.dueDate = nil
        card.labels = ["backend", "auth", "overflow"]
        XCTAssertEqual(CardHeaderMeta.secondaryText(card), "backend · auth")
        XCTAssertTrue(CardHeaderMeta.hasHeader(card, board: board, autoMove: true, includeDueInHeader: false))

        var agent = CardAgent(threadID: "t1", status: .completed)
        agent.settled = true
        card.agent = agent
        XCTAssertEqual(CardHeaderMeta.secondaryText(card), "backend · auth · settled")

        // Local-only flag triggers header only on Linear boards.
        var localCard = Card(boardID: board.id, columnID: board.columns[0].id, title: "Local")
        localCard.localOnly = true
        XCTAssertFalse(CardHeaderMeta.hasHeader(localCard, board: board, autoMove: false, includeDueInHeader: false))
        board.linear = LinearLink(teamID: "team-1", teamKey: "ENG", teamName: "Eng")
        XCTAssertTrue(CardHeaderMeta.hasHeader(localCard, board: board, autoMove: false, includeDueInHeader: false))
    }

    // MARK: Bounded card rendering (prevents title-row action overflow)

    @MainActor
    func testCardViewFitsColumnWidthAcrossStatesAndManyPRs() {
        let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("card-layout-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let store = AppStore(fileURL: tmp)
        var board = Board(name: "Engineering", columns: Board.projectColumns())
        board.t3 = T3Link(projectID: "p-1", projectTitle: "clawban", workspaceRoot: "/tmp/clawban", baseBranch: "main")
        board = store.addBoard(board)

        let todoCol = board.column(for: .todo)!.id
        let inProgressCol = board.column(for: .inProgress)!.id
        let reviewCol = board.column(for: .review)!.id
        let doneCol = board.column(for: .done)!.id

        var backlog = Card(boardID: board.id, columnID: todoCol, title: "Add retry backoff to sync", priority: .medium,
                           dueDate: .now, labels: ["backend"])
        backlog.linear = CardLinear(issueID: "l1", identifier: "ENG-418", url: "https://linear.app/acme/issue/ENG-418",
                                    assignee: CardAssignee(name: "Tanner Scadden", isYou: true))

        var inReview = Card(boardID: board.id, columnID: reviewCol, title: "Fix OAuth refresh race on background token renewal",
                            priority: .high, labels: ["auth"])
        inReview.linear = CardLinear(issueID: "l2", identifier: "ENG-412", url: "https://linear.app/acme/issue/ENG-412",
                                     assignee: CardAssignee(name: "Tanner Scadden", isYou: true))
        inReview.agent = CardAgent(threadID: "t-review", status: .completed,
                                   pullRequests: [ref(31, state: "open")])

        var needsInput = Card(boardID: board.id, columnID: inProgressCol, title: "Run database migration for sessions")
        var waitingAgent = CardAgent(threadID: "t-wait", status: .waiting, pendingRequestCount: 1,
                                     pullRequests: [ref(32, state: "open")])
        waitingAgent.waitingKind = .approval
        waitingAgent.waitingRequest = "Run prisma migrate deploy"
        needsInput.agent = waitingAgent

        var massivePRCard = Card(boardID: board.id, columnID: doneCol, title: "Monorepo sweep")
        let fiveHundredPRs = (1...500).map { n in ref(n, state: n <= 5 ? "open" : "merged") }
        massivePRCard.agent = CardAgent(threadID: "t-500", status: .completed, pullRequests: fiveHundredPRs)

        let agents = AgentMonitor(store: store)
        let cardWidth: CGFloat = 276  // 292pt column minus 8pt horizontal padding on each side

        for (name, card) in [("backlog", backlog), ("inReview", inReview), ("needsInput", needsInput), ("500 PRs", massivePRCard)] {
            let host = NSHostingView(
                rootView: CardView(card: card, board: board)
                    .frame(width: cardWidth)
                    .environment(store)
                    .environment(agents)
            )
            host.layoutSubtreeIfNeeded()
            let size = host.fittingSize
            XCTAssertLessThanOrEqual(size.width, cardWidth + 2, "\(name) card must fit inside column width")
            XCTAssertGreaterThan(size.height, 45, "\(name) card should render non-empty content")
            XCTAssertLessThan(size.height, 210, "\(name) card should stay compact vertically")
        }
    }

    // MARK: CardDetailView single primary CTA priority & responsive width

    func testCardDetailSinglePrimaryCTAPriority() {
        var board = Board(name: "Eng", columns: Board.projectColumns())
        board.t3 = T3Link(projectID: "p-1", projectTitle: "clawban", workspaceRoot: "/tmp/clawban", baseBranch: "main")
        let colID = board.column(for: .inProgress)!.id

        // 1. No agent -> startAgent
        let backlogCard = Card(boardID: board.id, columnID: colID, title: "Backlog task")
        XCTAssertEqual(CardDetailView.primaryCTA(for: backlogCard, on: board), .startAgent(.t3))

        // 2. Normal running agent that can chat -> openChat
        var activeCard = Card(boardID: board.id, columnID: colID, title: "Active task")
        activeCard.agent = CardAgent(threadID: "t-1", status: .running)
        XCTAssertEqual(CardDetailView.primaryCTA(for: activeCard, on: board), .openChat)

        // 3. T3 inline request beats openChat (inline form owns the single filled primary CTA and gets 480pt)
        var waitingT3Card = activeCard
        waitingT3Card.agent?.status = .waiting
        waitingT3Card.agent?.pendingRequestCount = 1
        waitingT3Card.agent?.waitingKind = .approval
        waitingT3Card.agent?.waitingRequest = "Run migration"
        let waitingCTA = CardDetailView.primaryCTA(for: waitingT3Card, on: board)
        XCTAssertEqual(waitingCTA, .inlineRequest)
        XCTAssertTrue(CardDetailView.hasPendingInlineRequest(waitingT3Card))
        XCTAssertTrue(CardDetailView.showsInlineRequestForm(for: waitingT3Card, cta: waitingCTA, disclosedUnderBlocker: false))
        XCTAssertEqual(
            CardDetailView.resolvedWidth(
                prListExpanded: false,
                prCount: 0,
                hasInlineRequest: CardDetailView.showsInlineRequestForm(for: waitingT3Card, cta: waitingCTA, disclosedUnderBlocker: false)
            ),
            480
        )

        // 4. Dual state (loop-paused + pending T3 request): resetLoop beats inline request so only one primary CTA renders
        // at 380pt while the request stays collapsed; disclosing the request expands the popover to 480pt cleanly.
        var loopPausedCard = waitingT3Card
        loopPausedCard.agent?.loopState = CardLoopState(
            kind: .ciLoop,
            bounceCount: 3,
            seenAttemptKeys: ["a", "b", "c"],
            lastFailureSignature: "ci failed",
            pausedAt: .now,
            summary: "CI failed 3 times"
        )
        let dualCTA = CardDetailView.primaryCTA(for: loopPausedCard, on: board)
        XCTAssertEqual(dualCTA, .resetLoop)
        XCTAssertTrue(CardDetailView.hasPendingInlineRequest(loopPausedCard))
        let hiddenDual = CardDetailView.showsInlineRequestForm(for: loopPausedCard, cta: dualCTA, disclosedUnderBlocker: false)
        XCTAssertFalse(hiddenDual, "Inline request form must stay collapsed under a loop blocker by default")
        XCTAssertEqual(CardDetailView.resolvedWidth(prListExpanded: false, prCount: 0, hasInlineRequest: hiddenDual), 380)
        let disclosedDual = CardDetailView.showsInlineRequestForm(for: loopPausedCard, cta: dualCTA, disclosedUnderBlocker: true)
        XCTAssertTrue(disclosedDual, "Disclosing a pending request under a loop blocker renders the form")
        XCTAssertEqual(CardDetailView.resolvedWidth(prListExpanded: false, prCount: 0, hasInlineRequest: disclosedDual), 480)

        // 5. Rex waiting beats openChat
        var rexBoard = Board(name: "Rex", columns: Board.projectColumns())
        rexBoard.rex = RexWorkspaceLink(repoPath: "/tmp/repo", repoTitle: "repo", baseBranch: "main")
        var rexWaitingCard = Card(boardID: rexBoard.id, columnID: rexBoard.column(for: .inProgress)!.id, title: "Rex task")
        rexWaitingCard.agent = CardAgent(
            threadID: "rex-1",
            status: .waiting,
            pendingRequestCount: 1,
            waitingRequest: "Confirm command",
            runtime: .rex,
            rex: RexAgentRef(agentID: "cb_00000000000000000000000000000001",
                             sessionID: "session:1111", windowID: "window:1111", blockID: "block:1111",
                             cli: .claude, model: nil, worktreeKind: .clove)
        )
        XCTAssertEqual(CardDetailView.primaryCTA(for: rexWaitingCard, on: rexBoard), .answerInRex)

        // 6. Rex failed/missing with repo -> restartInRex beats openChat
        var rexFailedCard = rexWaitingCard
        rexFailedCard.agent?.status = .failed
        rexFailedCard.agent?.pendingRequestCount = 0
        rexFailedCard.agent?.waitingRequest = nil
        XCTAssertEqual(CardDetailView.primaryCTA(for: rexFailedCard, on: rexBoard), .restartInRex)

        // 7. Width contract: 380pt default, 480pt only for expanded large PR list or inline request
        XCTAssertEqual(CardDetailView.width, 380)
        XCTAssertEqual(CardDetailView.expandedWidth, 480)
        XCTAssertEqual(CardDetailView.resolvedWidth(prListExpanded: false, prCount: 20, hasInlineRequest: false), 380)
        XCTAssertEqual(CardDetailView.resolvedWidth(prListExpanded: true, prCount: 2, hasInlineRequest: false), 380)
        XCTAssertEqual(CardDetailView.resolvedWidth(prListExpanded: true, prCount: 20, hasInlineRequest: false), 480)
        XCTAssertEqual(CardDetailView.resolvedWidth(prListExpanded: false, prCount: 0, hasInlineRequest: true), 480)
    }
}
