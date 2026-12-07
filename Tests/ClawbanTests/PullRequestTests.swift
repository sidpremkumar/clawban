import XCTest
@testable import Clawban

/// gh parsing, the card's aggregate PR state, and the board PR panel's filter and sort.
final class PullRequestTests: XCTestCase {
    static let fixtureURLs = [34, 35, 36, 32, 40, 99].map { "https://github.com/demo/trailhead/pull/\($0)" }
        + ["https://github.com/demo/gone/pull/1"]

    /// A batched `gh api graphql` response for `fixtureURLs`: five PRs, a missing PR and a missing repository.
    static func fixtureData() throws -> Data {
        try Data(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("Fixtures/gh_graphql_batch.json"))
    }

    private func fixture() throws -> [PRDetails] {
        let result = try XCTUnwrap(PRQuery.parse(Self.fixtureData(), batch: PRQuery.build(Self.fixtureURLs)))
        return Self.fixtureURLs.compactMap { result.details[$0] }
    }

    private func ref(_ n: Int, _ state: String? = "open") -> PullRequestRef {
        PullRequestRef(number: n, url: "https://github.com/demo/trailhead/pull/\(n)", state: state)
    }

    private func details(_ n: Int, state: String = "open", draft: Bool = false, review: PRReview = .reviewRequired,
                         checks: PRChecks = .passing) -> PRDetails {
        PRDetails(url: ref(n).url, number: n, title: "PR \(n)", state: state, isDraft: draft, review: review, checks: checks)
    }

    // MARK: Parsing

    func testParseFixture() throws {
        let prs = try fixture()
        XCTAssertEqual(prs.map(\.number), [34, 35, 36, 32, 40])

        let failing = prs[0]
        XCTAssertEqual(failing.title, "Search: filter by distance and difficulty")
        XCTAssertEqual(failing.state, "open")
        XCTAssertFalse(failing.isDraft)
        XCTAssertEqual(failing.review, .reviewRequired)
        XCTAssertEqual(failing.checks, .failing, "rollup FAILURE")
        XCTAssertEqual(failing.additions, 21)
        XCTAssertEqual(failing.deletions, 24)
        XCTAssertEqual(failing.headRefName, "clawban/trl-15-search")
        XCTAssertNil(failing.mergedAt)

        XCTAssertEqual(prs[1].review, .approved)
        XCTAssertEqual(prs[1].checks, .pending, "rollup PENDING")
        XCTAssertTrue(prs[1].inMergeQueue)
        XCTAssertEqual(prs[1].queuePosition, 2)
        XCTAssertTrue(prs[1].autoMerge)
        XCTAssertFalse(failing.inMergeQueue)
        XCTAssertNil(failing.queuePosition)
        XCTAssertFalse(failing.autoMerge)
        XCTAssertTrue(prs[2].isDraft)
        XCTAssertEqual(prs[2].review, .none)
        XCTAssertEqual(prs[2].checks, .none)
        XCTAssertEqual(prs[3].state, "merged")
        XCTAssertEqual(prs[3].checks, .passing, "rollup SUCCESS")
        XCTAssertEqual(prs[3].mergedAt, ISO8601DateFormatter().date(from: "2026-12-03T16:15:49Z"))
        XCTAssertEqual(prs[4].state, "closed")
        XCTAssertEqual(prs[4].review, .changesRequested)
        XCTAssertEqual(prs[4].checks, .failing, "rollup ERROR")
    }

    func testParseRejectsGarbage() {
        let batch = PRQuery.build(["https://github.com/a/b/pull/1"])
        XCTAssertNil(PRQuery.parse(Data("not json".utf8), batch: batch))
        XCTAssertNil(PRQuery.parse(Data(#"{"data":null,"errors":[{"type":"RATE_LIMITED"}]}"#.utf8), batch: batch))
        XCTAssertNil(PRQuery.details(["title": "no number"]))
        let bare = PRQuery.details(["number": 1, "url": "u", "state": "OPEN", "commits": ["nodes": [["commit": ["statusCheckRollup": NSNull()]]]]])
        XCTAssertEqual(bare?.checks, PRChecks.none)
        XCTAssertEqual(bare?.state, "open")
    }

    func testCheckRollupStates() {
        func checks(_ state: String) -> PRChecks? {
            PRQuery.details(["number": 1, "url": "u", "commits": ["nodes": [["commit": ["statusCheckRollup": ["state": state]]]]]])?.checks
        }
        XCTAssertEqual(checks("SUCCESS"), .passing)
        XCTAssertEqual(checks("FAILURE"), .failing)
        XCTAssertEqual(checks("ERROR"), .failing)
        XCTAssertEqual(checks("PENDING"), .pending)
        XCTAssertEqual(checks("EXPECTED"), .pending)
    }

    // MARK: Aggregate

    func testAggregate() {
        XCTAssertEqual(PRLogic.aggregate([]), .none)
        // T3 data only.
        XCTAssertEqual(PRLogic.aggregate([(ref(1), nil)]), .open)
        XCTAssertEqual(PRLogic.aggregate([(ref(1, "merged"), nil), (ref(2, "merged"), nil)]), .merged)
        XCTAssertEqual(PRLogic.aggregate([(ref(1, "merged"), nil), (ref(2), nil)]), .open)
        XCTAssertEqual(PRLogic.aggregate([(ref(1, "closed"), nil)]), .closed)
        XCTAssertEqual(PRLogic.aggregate([(ref(1, "merged"), nil), (ref(2, "closed"), nil)]), .merged)
        // With gh: failing checks on any live PR win.
        XCTAssertEqual(PRLogic.aggregate([(ref(1), details(1)), (ref(2), details(2, checks: .failing)),
                                          (ref(3, "merged"), details(3, state: "merged"))]), .failing)
        // Failing checks on a merged PR don't count.
        XCTAssertEqual(PRLogic.aggregate([(ref(1, "merged"), details(1, state: "merged", checks: .failing))]), .merged)
        XCTAssertEqual(PRLogic.aggregate([(ref(1), details(1, draft: true)), (ref(2), details(2, draft: true))]), .draft)
        XCTAssertEqual(PRLogic.aggregate([(ref(1), details(1, draft: true)), (ref(2), details(2))]), .open)
        // gh's state overrides a stale T3 one.
        XCTAssertEqual(PRLogic.aggregate([(ref(1, "open"), details(1, state: "merged"))]), .merged)
    }

    // MARK: Filter and sort

    private func boardItems() -> (cardA: UUID, cardB: UUID, items: [PRItem]) {
        let a = UUID(), b = UUID()
        let items = [
            PRItem(cardID: a, ref: ref(10, "merged"), details: details(10, state: "merged", review: .approved)),
            PRItem(cardID: a, ref: ref(11), details: details(11, review: .approved)),
            PRItem(cardID: a, ref: ref(12), details: details(12, draft: true, review: .none, checks: .pending)),
            PRItem(cardID: b, ref: ref(20), details: details(20, checks: .failing)),
            PRItem(cardID: b, ref: ref(21), details: details(21, review: .reviewRequired)),
            PRItem(cardID: b, ref: ref(22), details: details(22, review: .changesRequested)),
            PRItem(cardID: b, ref: ref(23, "closed"), details: nil),
            PRItem(cardID: a, ref: ref(13), details: nil),
        ]
        return (a, b, items)
    }

    func testFilters() {
        let items = boardItems().items
        let numbers = { (f: PRFilter) in PRLogic.sorted(items.filter { PRLogic.matches($0, f) }).map(\.ref.number) }
        XCTAssertEqual(numbers(.open), [20, 21, 13, 22, 11, 12])
        XCTAssertEqual(numbers(.needsReview), [21, 13], "review required, or open without gh data")
        XCTAssertEqual(numbers(.failing), [20])
        XCTAssertEqual(numbers(.merged), [10])
        XCTAssertEqual(numbers(.all).count, items.count)
        XCTAssertEqual(PRLogic.openCount(items), 6)
        XCTAssertEqual(PRLogic.count(items, .failing), 1)
    }

    func testSortPutsFailingThenNeedsReviewFirst() {
        let sorted = PRLogic.sorted(boardItems().items).map(\.ref.number)
        XCTAssertEqual(sorted, [20, 21, 13, 22, 11, 12, 10, 23])
    }

    func testGroupsFollowMostUrgentPR() {
        let (a, b, items) = boardItems()
        let groups = PRLogic.groups(items, filter: .all)
        XCTAssertEqual(groups.map(\.cardID), [b, a], "card B has the failing PR")
        XCTAssertEqual(groups[0].items.map(\.ref.number), [20, 21, 22, 23])
        XCTAssertEqual(groups[1].items.map(\.ref.number), [13, 11, 12, 10])

        let merged = PRLogic.groups(items, filter: .merged)
        XCTAssertEqual(merged.map(\.cardID), [a])
        XCTAssertTrue(PRLogic.groups([], filter: .open).isEmpty)
    }

    // MARK: Cache

    @MainActor
    func testCacheSeedsAndBuildsItems() {
        let cache = PullRequestCache()
        cache.seed([details(1, checks: .failing)])
        let box = cache.box(ref(1).url)
        XCTAssertEqual(box.details?.checks, .failing)
        XCTAssertTrue(cache.box(ref(1).url) === box, "one box per URL")
        var card = Card(boardID: UUID(), columnID: UUID(), title: "t")
        card.agent = CardAgent(threadID: "x", pullRequests: [ref(1), ref(2)])
        let items = cache.items(for: [card])
        XCTAssertEqual(items.map(\.details?.number), [1, nil])
        XCTAssertFalse(cache.isLive, "never calls gh until started")
    }

    // MARK: Merge queue and auto-merge

    func testParseMergeQueueAndAutoMerge() throws {
        let base: [String: Any] = ["number": 7, "url": "https://github.com/a/b/pull/7", "reviewDecision": "APPROVED"]
        let plain = try XCTUnwrap(PRQuery.details(base))
        XCTAssertFalse(plain.autoMerge)
        XCTAssertFalse(plain.inMergeQueue)
        XCTAssertFalse(try XCTUnwrap(PRQuery.details(base.merging(["autoMergeRequest": NSNull()]) { $1 })).autoMerge)
        XCTAssertTrue(try XCTUnwrap(PRQuery.details(base.merging(["autoMergeRequest": ["enabledAt": "2026-01-01T00:00:00Z"]]) { $1 })).autoMerge)

        let queued = try XCTUnwrap(PRQuery.details(base.merging(["isInMergeQueue": true, "mergeQueueEntry": ["position": 3]]) { $1 }))
        XCTAssertTrue(queued.inMergeQueue)
        XCTAssertEqual(queued.queuePosition, 3)
        let entryOnly = try XCTUnwrap(PRQuery.details(base.merging(["isInMergeQueue": false, "mergeQueueEntry": ["position": 1]]) { $1 }))
        XCTAssertTrue(entryOnly.inMergeQueue, "an entry means queued")
        let notQueued = try XCTUnwrap(PRQuery.details(base.merging(["isInMergeQueue": false, "mergeQueueEntry": NSNull()]) { $1 }))
        XCTAssertNil(notQueued.queuePosition)
    }

    func testRepoParts() {
        let p = PRLogic.repoParts("https://github.com/acme/web/pull/25292")
        XCTAssertEqual(p?.0, "acme"); XCTAssertEqual(p?.1, "web"); XCTAssertEqual(p?.2, 25292)
        XCTAssertNil(PRLogic.repoParts("https://github.com/acme/web"))
    }

    func testBadges() {
        var a = details(1, review: .approved)
        a.inMergeQueue = true; a.queuePosition = 3
        XCTAssertEqual(PRLogic.badges([(ref(1), a)]), [.queued(position: 3, count: 1), .approved(1)])

        var auto = details(2, review: .reviewRequired)
        auto.autoMerge = true
        XCTAssertEqual(PRLogic.badges([(ref(2), auto)]), [.autoMerge(1)])

        let changes = details(3, review: .changesRequested)
        XCTAssertEqual(PRLogic.badges([(ref(1), a), (ref(3), changes), (ref(2), auto)]),
                       [.queued(position: 3, count: 1), .approved(1), .changesRequested(1), .autoMerge(1)])

        let merged = details(4, state: "merged", review: .approved)
        XCTAssertEqual(PRLogic.badges([(ref(4, "merged"), merged)]), [], "only open PRs get badges")
        XCTAssertEqual(PRLogic.badges([(ref(5), nil)]), [])
    }
}
