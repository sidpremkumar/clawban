import SwiftUI
import XCTest
@testable import Clawban

/// Pure filtering, search, counts, refresh ordering, and bounded layout for cards with 1 to hundreds of PRs.
final class CardPRListTests: XCTestCase {
    private let cardID = UUID()

    private func ref(_ n: Int, state: String? = "open", repo: String = "demo/trailhead") -> PullRequestRef {
        PullRequestRef(number: n, url: "https://github.com/\(repo)/pull/\(n)", state: state, repository: repo)
    }

    private func item(
        _ n: Int,
        state: String? = "open",
        repo: String = "demo/trailhead",
        title: String? = nil,
        draft: Bool = false,
        checks: PRChecks = .passing,
        review: PRReview = .reviewRequired,
        branch: String? = nil
    ) -> PRItem {
        let r = ref(n, state: state, repo: repo)
        let d = title.map {
            PRDetails(
                url: r.url,
                number: n,
                title: $0,
                state: state ?? "open",
                isDraft: draft,
                review: review,
                checks: checks,
                headRefName: branch
            )
        }
        return PRItem(cardID: cardID, ref: r, details: d)
    }

    // MARK: Counts & smart filters

    func testCountsAndAvailableFiltersOmitEmptyAndRedundantBuckets() {
        let single = [item(1, state: "open", title: "Solo")]
        XCTAssertEqual(CardPRListLogic.counts(single).availableFilters, [])
        XCTAssertEqual(CardPRListLogic.counts(single).summary, "1 open")

        let allMerged = (1...50).map { item($0, state: "merged", title: "Merged \($0)") }
        let mergedCounts = CardPRListLogic.counts(allMerged)
        XCTAssertEqual(mergedCounts.total, 50)
        XCTAssertEqual(mergedCounts.merged, 50)
        XCTAssertEqual(mergedCounts.availableFilters, [], "no redundant filter chips when every PR is merged")
        XCTAssertEqual(mergedCounts.summary, "50 merged")

        let mixed = [
            item(1, state: "open", title: "Failing", checks: .failing),
            item(2, state: "open", title: "Draft", draft: true),
            item(3, state: nil, title: nil),
            item(4, state: "merged", title: "Merged"),
            item(5, state: "closed", title: "Closed"),
        ]
        let counts = CardPRListLogic.counts(mixed)
        XCTAssertEqual(counts, CardPRCounts(total: 5, open: 3, failing: 1, merged: 1, closed: 1))
        XCTAssertEqual(counts.availableFilters, [.all, .open, .failing, .merged, .closed])
        XCTAssertEqual(counts.summary, "3 open · 1 failing · 1 merged · 1 closed")
    }

    func testAllOpenWithSomeFailingShowsOnlyAllAndFailing() {
        let items = [
            item(1, state: "open", title: "Green", checks: .passing),
            item(2, state: "open", title: "Red", checks: .failing),
            item(3, state: "open", title: "Pending", checks: .pending),
        ]
        let counts = CardPRListLogic.counts(items)
        XCTAssertEqual(counts.availableFilters, [.all, .failing], "Open equals All so it is omitted")
    }

    // MARK: Search & filter

    func testQueryMatchesNumberHashTitleRepoBranchAndMultiToken() {
        let items = [
            item(101, state: "open", repo: "acme/web", title: "Add OAuth login flow", branch: "feat/oauth-login"),
            item(204, state: "merged", repo: "acme/api", title: "Fix billing webhook retry", branch: "fix/webhook"),
            item(309, state: "closed", repo: "acme/web", title: "Old login prototype", branch: "exp/login"),
        ]

        XCTAssertEqual(CardPRListLogic.visible(items, filter: .all, query: "#204").map(\.ref.number), [204])
        XCTAssertEqual(CardPRListLogic.visible(items, filter: .all, query: "101").map(\.ref.number), [101])
        XCTAssertEqual(CardPRListLogic.visible(items, filter: .all, query: "webhook").map(\.ref.number), [204])
        XCTAssertEqual(CardPRListLogic.visible(items, filter: .all, query: "acme/api").map(\.ref.number), [204])
        XCTAssertEqual(CardPRListLogic.visible(items, filter: .all, query: "feat/oauth").map(\.ref.number), [101])
        XCTAssertEqual(CardPRListLogic.visible(items, filter: .all, query: "web login").map(\.ref.number), [101, 309])
        XCTAssertEqual(CardPRListLogic.visible(items, filter: .open, query: "login").map(\.ref.number), [101])
        XCTAssertEqual(CardPRListLogic.visible(items, filter: .closed, query: "login").map(\.ref.number), [309])
        XCTAssertTrue(CardPRListLogic.visible(items, filter: .merged, query: "login").isEmpty)
    }

    // MARK: Deduplication, refresh order & repo detection

    func testDeduplicatedPreservesFirstSeenOrder() {
        let a = ref(1, state: "open")
        let b = ref(2, state: "merged")
        let dupA = ref(1, state: "merged")
        let result = CardPRListLogic.deduplicated([a, b, dupA])
        XCTAssertEqual(result.map(\.number), [1, 2])
        XCTAssertEqual(result[0].state, "open")
    }

    func testRefreshOrderPrioritizesLivePRsBeforeMergedAndClosed() {
        let prs = [
            ref(1, state: "merged"),
            ref(2, state: "closed"),
            ref(3, state: "open"),
            ref(4, state: "merged"),
            ref(5, state: nil),
        ]
        let ordered = CardPRListLogic.refreshOrder(prs) { _ in nil }
        XCTAssertEqual(ordered.prefix(2), [prs[2].url, prs[4].url])
        XCTAssertEqual(ordered.count, 5)
    }

    func testHasMultipleRepos() {
        XCTAssertFalse(CardPRListLogic.hasMultipleRepos([]))
        XCTAssertFalse(CardPRListLogic.hasMultipleRepos([ref(1, repo: "a/b"), ref(2, repo: "a/b")]))
        XCTAssertTrue(CardPRListLogic.hasMultipleRepos([ref(1, repo: "a/b"), ref(2, repo: "a/c")]))
    }

    func testClosedPRCardLineFallback() {
        XCTAssertEqual(PRLogic.cardLine([(ref(42, state: "closed"), nil)]), "Closed · PR #42")
        XCTAssertEqual(PRLogic.cardLine([(ref(1, state: "closed"), nil), (ref(2, state: "closed"), nil)]), "2 PRs closed")
        XCTAssertEqual(PRLogic.cardLine([(ref(7, state: nil), nil)]), "PR #7")
    }

    // MARK: Scale (hundreds of PRs)

    func testFilteringAndSortingFiveHundredPRsIsFast() {
        let items: [PRItem] = (1...500).map { n in
            let state = n <= 15 ? "open" : (n <= 490 ? "merged" : "closed")
            let checks: PRChecks = n <= 3 ? .failing : .passing
            return item(n, state: state, repo: n % 2 == 0 ? "acme/web" : "acme/api", title: "Change set \(n)", checks: checks)
        }

        let start = CFAbsoluteTimeGetCurrent()
        let counts = CardPRListLogic.counts(items)
        let visible = CardPRListLogic.visible(items, filter: .all, query: "")
        let searched = CardPRListLogic.visible(items, filter: .all, query: "acme/web 42")
        let elapsed = CFAbsoluteTimeGetCurrent() - start

        XCTAssertEqual(counts, CardPRCounts(total: 500, open: 15, failing: 3, merged: 475, closed: 10))
        XCTAssertEqual(visible.count, 500)
        XCTAssertEqual(Array(visible.prefix(3).map(\.ref.number)), [3, 2, 1], "failing PRs sort first, highest number first")
        XCTAssertTrue(searched.contains { $0.ref.number == 42 })
        XCTAssertLessThan(elapsed, 0.25, "500-PR counts, sort and search should stay well under 250ms")
    }

    func testScrollHeightsStayBoundedForHundredsOfPRs() {
        let compact500 = PullRequestList.scrollHeight(rowCount: 500, style: .compact, textScale: 1)
        let wide500 = PullRequestList.scrollHeight(rowCount: 500, style: .wide, textScale: 1)
        let picker500 = PRReviewPicker.scrollHeight(rowCount: 500, textScale: 1)

        XCTAssertLessThanOrEqual(compact500, 230)
        XCTAssertLessThanOrEqual(wide500, 410)
        XCTAssertLessThanOrEqual(picker500, 350)
        XCTAssertGreaterThan(compact500, 150)
        XCTAssertGreaterThan(wide500, 300)
    }

    @MainActor
    func testCardDetailAndPRPopoverStayBoundedWithFiveHundredPRs() {
        let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("pr-500-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let store = AppStore(fileURL: tmp)
        let board = store.addBoard(Board(name: "Scale", columns: Board.projectColumns()))
        var card = Card(boardID: board.id, columnID: board.columns[0].id, title: "Massive migration")
        let prs = (1...500).map { n in
            ref(n, state: n <= 12 ? "open" : "merged", repo: n % 3 == 0 ? "acme/api" : "acme/web")
        }
        card.agent = CardAgent(threadID: "t-500", status: .completed, pullRequests: prs)
        store.syncMutate { $0.cards.append(card) }

        let agents = AgentMonitor(store: store)
        let linear = LinearSync(store: store)

        let start = CFAbsoluteTimeGetCurrent()
        let detailHost = NSHostingView(
            rootView: CardDetailView(cardID: card.id)
                .environment(store)
                .environment(agents)
                .environment(linear)
        )
        detailHost.layoutSubtreeIfNeeded()
        let detailSize = detailHost.fittingSize

        let popoverHost = NSHostingView(
            rootView: CardPRPopover(card: card)
                .environment(agents)
        )
        popoverHost.layoutSubtreeIfNeeded()
        let popoverSize = popoverHost.fittingSize
        let elapsed = CFAbsoluteTimeGetCurrent() - start

        XCTAssertEqual(detailSize.width, CardDetailView.width, accuracy: 2)
        XCTAssertLessThan(detailSize.height, 600, "CardDetailView must stay bounded with 500 PRs")
        XCTAssertEqual(popoverSize.width, 480, accuracy: 2)
        XCTAssertLessThan(popoverSize.height, 620, "CardPRPopover must stay bounded with 500 PRs")
        XCTAssertLessThan(elapsed, 2.0, "Laying out 500-PR card views should not stall the main thread")
    }
}
