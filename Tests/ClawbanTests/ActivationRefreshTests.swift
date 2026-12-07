import XCTest
@testable import Clawban

final class ActivationRefreshTests: XCTestCase {
    private func pr(_ n: Int, _ state: String? = "open") -> PullRequestRef {
        PullRequestRef(number: n, url: "https://github.com/demo/x/pull/\(n)", state: state)
    }

    private func card(_ status: AgentStatus?, prs: [PullRequestRef] = []) -> Card {
        var c = Card(boardID: UUID(), columnID: UUID(), title: "t")
        if let status {
            var a = CardAgent(threadID: UUID().uuidString, link: nil, status: status)
            a.pullRequests = prs
            c.agent = a
        }
        return c
    }

    func testDebounce() {
        let t = Date(timeIntervalSince1970: 1000)
        XCTAssertTrue(ActivationRefresh.shouldRun(now: t, last: nil, inFlight: false))
        XCTAssertFalse(ActivationRefresh.shouldRun(now: t, last: nil, inFlight: true))
        XCTAssertFalse(ActivationRefresh.shouldRun(now: t, last: t.addingTimeInterval(-9), inFlight: false))
        XCTAssertTrue(ActivationRefresh.shouldRun(now: t, last: t.addingTimeInterval(-10), inFlight: false))
    }

    func testAgentTargets() {
        let a = card(.completed), b = card(nil), c = card(.missing), d = card(.running)
        XCTAssertEqual(ActivationRefresh.agentTargets([a, b, c, d]), [a.id, d.id])
    }

    func testPRTargetsSkipFinishedAndDuplicates() {
        let cards = [card(.completed, prs: [pr(1), pr(2, "merged")]), card(.running, prs: [pr(1), pr(3, nil), pr(4, "closed")])]
        XCTAssertEqual(ActivationRefresh.prTargets(cards) { _ in nil }.map { $0.suffix(1) }, ["1", "3"])
        // Fetched details win over the stale state on the ref.
        let merged = PRDetails(url: pr(1).url, number: 1, title: "", state: "merged", isDraft: false, review: .approved, checks: .passing)
        XCTAssertEqual(ActivationRefresh.prTargets(cards) { $0 == merged.url ? merged : nil }.map { $0.suffix(1) }, ["3"])
    }

    func testChunksCap() {
        XCTAssertEqual(ActivationRefresh.chunks(Array(0..<9)).map(\.count), [4, 4, 1])
        XCTAssertTrue(ActivationRefresh.chunks([Int]()).isEmpty)
    }
}
