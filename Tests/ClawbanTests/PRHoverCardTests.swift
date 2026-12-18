import XCTest
@testable import Clawban

final class PRHoverCardTests: XCTestCase {
    private let links = [
        PRLinkRect(url: "https://github.com/o/r/pull/1", rect: CGRect(x: 10, y: 0, width: 40, height: 16)),
        PRLinkRect(url: "https://github.com/o/r/pull/2", rect: CGRect(x: 0, y: 20, width: 40, height: 16)),
    ]

    func testFindsTheLinkUnderThePointer() {
        XCTAssertEqual(PRHoverLogic.link(at: CGPoint(x: 20, y: 8), in: links)?.url, "https://github.com/o/r/pull/1")
        XCTAssertEqual(PRHoverLogic.link(at: CGPoint(x: 5, y: 30), in: links)?.url, "https://github.com/o/r/pull/2")
    }

    func testNoLinkAwayFromThem() {
        XCTAssertNil(PRHoverLogic.link(at: CGPoint(x: 200, y: 8), in: links))
        XCTAssertNil(PRHoverLogic.link(at: CGPoint(x: 5, y: 8), in: links))
    }

    func testAFewPointsOfSlackKeepsTheEdgesHoverable() {
        XCTAssertNotNil(PRHoverLogic.link(at: CGPoint(x: 51, y: 8), in: links))
        XCTAssertNil(PRHoverLogic.link(at: CGPoint(x: 60, y: 8), in: links))
    }

    private func details(state: String = "open", checks: PRChecks = .passing, review: PRReview = .approved) -> PRDetails {
        PRDetails(url: "https://github.com/o/r/pull/1", number: 1, title: "T", state: state, isDraft: false,
                  review: review, checks: checks, additions: 12, deletions: 3, headRefName: "feat/x")
    }

    func testOpenPRShowsChecksAndReview() {
        let texts = PRHoverCardView.chips(details(), state: .open).map(\.text)
        XCTAssertEqual(texts, ["Open", "Checks passing", "Approved"])
    }

    func testMergedPRDropsChecksAndReview() {
        let texts = PRHoverCardView.chips(details(state: "merged"), state: .merged).map(\.text)
        XCTAssertEqual(texts, ["Merged"])
    }

    func testConflictsAndAutoMergeShow() {
        var d = details(checks: .pending, review: .none)
        d.mergeable = .conflicting
        d.autoMerge = true
        XCTAssertEqual(PRHoverCardView.chips(d, state: .open).map(\.text), ["Open", "Checks running", "Conflicts", "Auto-merge"])
    }

    func testFooterShowsTheSizeOfTheChange() {
        XCTAssertEqual(PRHoverCardView.footer(details(), state: .open), "+12 −3")
    }
}
