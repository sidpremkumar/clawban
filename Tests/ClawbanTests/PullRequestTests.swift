import XCTest
@testable import Clawban

/// gh parsing, the card's aggregate PR state, and the board PR panel's filter and sort.
final class PullRequestTests: XCTestCase {
    private func fixture() throws -> [PRDetails] {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("Fixtures/gh_pr_view.json")
        let list = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [[String: Any]])
        return try list.map { try XCTUnwrap(PRLogic.parse($0)) }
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
        XCTAssertEqual(failing.checks, .failing, "a failure beats a run still in progress")
        XCTAssertEqual(failing.additions, 21)
        XCTAssertEqual(failing.deletions, 24)
        XCTAssertEqual(failing.headRefName, "clawban/trl-15-search")
        XCTAssertNil(failing.mergedAt)

        XCTAssertEqual(prs[1].review, .approved)
        XCTAssertEqual(prs[1].checks, .pending, "a pending status context")
        XCTAssertTrue(prs[2].isDraft)
        XCTAssertEqual(prs[2].review, .none)
        XCTAssertEqual(prs[2].checks, .none)
        XCTAssertEqual(prs[3].state, "merged")
        XCTAssertEqual(prs[3].checks, .passing, "success, skipped and a successful status")
        XCTAssertEqual(prs[3].mergedAt, ISO8601DateFormatter().date(from: "2026-12-03T16:15:49Z"))
        XCTAssertEqual(prs[4].state, "closed")
        XCTAssertEqual(prs[4].review, .changesRequested)
        XCTAssertEqual(prs[4].checks, .failing, "an errored status context")
    }

    func testParseRejectsGarbage() {
        XCTAssertNil(PRLogic.parse(ghJSON: Data("not json".utf8)))
        XCTAssertNil(PRLogic.parse(ghJSON: Data(#"{"title":"no number"}"#.utf8)))
        XCTAssertEqual(PRLogic.parse(ghJSON: Data(#"{"number":1,"url":"u","state":"OPEN"}"#.utf8))?.checks, PRChecks.none)
    }

    func testFoldChecks() {
        XCTAssertEqual(PRLogic.foldChecks([]), .none)
        XCTAssertEqual(PRLogic.foldChecks([["__typename": "CheckRun", "status": "QUEUED", "conclusion": ""]]), .pending)
        XCTAssertEqual(PRLogic.foldChecks([["__typename": "CheckRun", "status": "COMPLETED", "conclusion": "TIMED_OUT"]]), .failing)
        XCTAssertEqual(PRLogic.foldChecks([["__typename": "CheckRun", "status": "COMPLETED", "conclusion": "NEUTRAL"]]), .passing)
        XCTAssertEqual(PRLogic.foldChecks([["__typename": "StatusContext", "state": "EXPECTED"]]), .pending)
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

    func testParseAutoMergeRequest() throws {
        let base: [String: Any] = ["number": 7, "url": "https://github.com/a/b/pull/7", "reviewDecision": "APPROVED"]
        XCTAssertFalse(try XCTUnwrap(PRLogic.parse(base)).autoMerge)
        XCTAssertFalse(try XCTUnwrap(PRLogic.parse(base.merging(["autoMergeRequest": NSNull()]) { $1 })).autoMerge)
        XCTAssertTrue(try XCTUnwrap(PRLogic.parse(base.merging(["autoMergeRequest": ["mergeMethod": "SQUASH"]]) { $1 })).autoMerge)
    }

    func testApplyQueueResponse() throws {
        let d = details(7, review: .approved)
        let queued = #"{"data":{"repository":{"pullRequest":{"isInMergeQueue":true,"mergeQueueEntry":{"position":2},"autoMergeRequest":null}}}}"#
        let q = PRLogic.applyQueue(Data(queued.utf8), to: d)
        XCTAssertTrue(q.inMergeQueue)
        XCTAssertEqual(q.queuePosition, 2)
        XCTAssertFalse(q.autoMerge)

        let auto = #"{"data":{"repository":{"pullRequest":{"isInMergeQueue":false,"mergeQueueEntry":null,"autoMergeRequest":{"enabledAt":"2026-01-01T00:00:00Z"}}}}}"#
        let a = PRLogic.applyQueue(Data(auto.utf8), to: d)
        XCTAssertFalse(a.inMergeQueue)
        XCTAssertNil(a.queuePosition)
        XCTAssertTrue(a.autoMerge)

        XCTAssertEqual(PRLogic.applyQueue(Data("nope".utf8), to: d), d, "garbage leaves details alone")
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
