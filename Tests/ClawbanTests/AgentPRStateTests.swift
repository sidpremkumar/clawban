import XCTest
@testable import Clawban

/// Whether a card's agent work counts as merged when it has several PRs.
final class AgentPRStateTests: XCTestCase {
    private func agent(_ states: [String?]) -> CardAgent {
        var a = CardAgent(threadID: "t")
        a.status = .completed
        a.pullRequests = states.enumerated().map {
            PullRequestRef(number: $0.offset + 1, url: "https://github.com/demo/x/pull/\($0.offset + 1)", state: $0.element)
        }
        return a
    }

    func testMixedOpenAndMergedIsNotFullyMerged() {
        let a = agent(["merged", "open", "open"])
        XCTAssertTrue(a.hasMergedPR)
        XCTAssertFalse(a.allPRsDone)
        XCTAssertEqual(a.displayState, "2 PRs open")
        XCTAssertEqual(agent(["merged", "open"]).displayState, "PR open")
    }

    func testAllMergedIsFullyMerged() {
        let a = agent(["merged", "merged"])
        XCTAssertTrue(a.allPRsDone)
        XCTAssertEqual(a.displayState, "PR merged")
    }

    func testMergedPlusClosedIsFullyMerged() {
        XCTAssertTrue(agent(["merged", "closed"]).allPRsDone)
    }

    func testNoPRsOrNoMergeOrUnknownStateIsNotDone() {
        XCTAssertFalse(agent([]).allPRsDone)
        XCTAssertFalse(agent(["closed"]).allPRsDone)
        XCTAssertFalse(agent(["merged", nil]).allPRsDone)
    }
}
