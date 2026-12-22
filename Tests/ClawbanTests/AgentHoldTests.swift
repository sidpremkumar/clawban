import XCTest
@testable import Clawban

/// The card's "why is this still in Doing" line: the agent is running, or T3 holds its thread (e.g. watching its PR).
final class AgentHoldTests: XCTestCase {
    private let board = Board(name: "Work", columns: Board.projectColumns())

    private func agent(_ status: AgentStatus, background: String? = nil, prs: [(Int, String?)] = [],
                       configure: (inout CardAgent) -> Void = { _ in }) -> CardAgent {
        var a = CardAgent(threadID: "t-1", status: status)
        a.backgroundWork = background
        a.pullRequests = prs.map { PullRequestRef(number: $0.0, url: "https://github.com/o/r/pull/\($0.0)", state: $0.1) }
        configure(&a)
        return a
    }

    func testWatchingPRExplainsTheHold() {
        let a = agent(.completed, background: "Watching PR #25296", prs: [(25296, "open")])
        let next = AgentHold.nextColumn(a, board: board, autoMove: true)
        XCTAssertEqual(next, board.column(for: .review)?.name)
        let r = AgentHold.reason(a, column: "Doing", nextColumn: next)
        XCTAssertEqual(r?.text, "Watching PR #25296")
        XCTAssertEqual(r?.running, false)
        XCTAssertEqual(r?.help, "Stays in Doing until the agent is done: T3 shows the thread as Waiting · "
                       + "Watching pull request #25296. Moves to \(next!) when it finishes.")
    }

    func testRunningWithOpenPRIsHeldToo() {
        let a = agent(.running, prs: [(7, "open")])
        let r = AgentHold.reason(a, column: "Doing", nextColumn: "In Review")
        XCTAssertEqual(r?.text, "Agent working")
        XCTAssertEqual(r?.running, true)
        XCTAssertEqual(r?.help, "Stays in Doing until the agent is done: the agent is still running in T3, "
                       + "though PR #7 is open. Moves to In Review when it finishes.")
        // A stale background label doesn't override a running run.
        let r2 = AgentHold.reason(agent(.running, background: "Watching PR #7"), column: nil, nextColumn: nil)
        XCTAssertEqual(r2?.text, "Agent working")
        XCTAssertEqual(r2?.help, "Stays in this column until the agent is done: the agent is running in T3. "
                       + "Ready for you when it finishes.")
    }

    /// T3 holds a finished turn "waiting" with no request for the user: that's background work, not a question.
    func testIdleWaitingT3TurnIsHeldNotAQuestion() {
        let a = agent(.waiting, prs: [(1, "open")])
        XCTAssertFalse(a.needsInput)
        XCTAssertNotNil(AgentHold.reason(a, column: "Doing", nextColumn: nil))
    }

    func testNoHoldWhenDoneOrNeedsInput() {
        XCTAssertNil(AgentHold.reason(agent(.completed, prs: [(1, "open")]), column: "Doing", nextColumn: nil))
        XCTAssertNil(AgentHold.reason(agent(.waiting, prs: [(1, "open")]) { $0.pendingRequestCount = 1 },
                                      column: "Doing", nextColumn: nil))
        XCTAssertNil(AgentHold.reason(agent(.completed, background: "Watching PR #1") { $0.pendingRequestCount = 1 },
                                      column: "Doing", nextColumn: nil))
    }

    func testNextColumnFollowsPRsAndAutoMove() {
        let open = agent(.completed, background: "Watching PR #1", prs: [(1, "open")])
        XCTAssertNil(AgentHold.nextColumn(open, board: board, autoMove: false))
        let merged = agent(.completed, background: "Subagent running", prs: [(1, "merged")])
        XCTAssertEqual(AgentHold.nextColumn(merged, board: board, autoMove: true), board.column(for: .done)?.name)
        XCTAssertNil(AgentHold.nextColumn(agent(.completed, background: "Subagent running"), board: board, autoMove: true))
    }

    func testT3Wording() {
        XCTAssertEqual(AgentHold.t3Wording("Watching PRs #1, #2"), "Watching pull requests #1, #2")
        XCTAssertEqual(AgentHold.t3Wording("Subagent running"), "Subagent running")
    }
}
