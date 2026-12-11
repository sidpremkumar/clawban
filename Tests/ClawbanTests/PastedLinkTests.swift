import XCTest
@testable import Clawban

final class PastedLinkTests: XCTestCase {
    private func card(_ title: String, linear: String? = nil, prs: [Int] = [], link: String? = "https://app.t3.codes/threads/e/t") -> Card {
        var c = Card(boardID: UUID(), columnID: UUID(), title: title)
        if let linear { c.linear = CardLinear(issueID: "i", identifier: linear, url: "https://linear.app/x/issue/\(linear)") }
        var a = CardAgent(threadID: "t-\(title)", status: .completed)
        a.link = link
        a.pullRequests = prs.map { PullRequestRef(number: $0, url: "https://github.com/vitalizecare/web-app/pull/\($0)", state: "open") }
        c.agent = a
        return c
    }

    func testParsesPRLinksAndLinearReferences() {
        XCTAssertEqual(AgentSearch.PastedReference.parse("https://github.com/vitalizecare/web-app/pull/25699"),
                       .pullRequest(.url(owner: "vitalizecare", repo: "web-app", number: 25699)))
        XCTAssertEqual(AgentSearch.PastedReference.parse("  https://github.com/o/r/pull/7/files\n"),
                       .pullRequest(.url(owner: "o", repo: "r", number: 7)))
        XCTAssertEqual(AgentSearch.PastedReference.parse("https://linear.app/vitalize/issue/PLA-1745/some-slug"), .linear("PLA-1745"))
        XCTAssertEqual(AgentSearch.PastedReference.parse("pla-1745"), .linear("PLA-1745"))
    }

    func testOrdinaryTextIsNotALink() {
        for text in ["1745", "#1745", "hello world", "https://example.com/x", "see https://github.com/o/r/pull/7",
                     "PLA-1745 and more", "line one\nPLA-1", "https://github.com/o/r/issues/7", ""] {
            XCTAssertNil(AgentSearch.PastedReference.parse(text), text)
        }
    }

    func testOneMatchingSessionOpensItsThread() {
        let cards = [card("A", prs: [25699]), card("B", prs: [11])]
        XCTAssertEqual(PastedLinkRouter.action(for: "https://github.com/vitalizecare/web-app/pull/25699", cards: cards),
                       .openThread("https://app.t3.codes/threads/e/t"))
        let linear = [card("A", linear: "PLA-1745"), card("B", linear: "PLA-9")]
        XCTAssertEqual(PastedLinkRouter.action(for: "https://linear.app/v/issue/PLA-1745/x", cards: linear),
                       .openThread("https://app.t3.codes/threads/e/t"))
    }

    func testOneMatchWithoutAThreadLinkShowsTheCard() {
        let c = card("A", prs: [5], link: nil)
        XCTAssertEqual(PastedLinkRouter.action(for: "https://github.com/vitalizecare/web-app/pull/5", cards: [c]), .showCard(c.id))
    }

    func testNoMatchOrSeveralOpenSearchWithTheText() {
        let url = "https://github.com/vitalizecare/web-app/pull/25699"
        XCTAssertEqual(PastedLinkRouter.action(for: " \(url) ", cards: []), .search(url))
        XCTAssertEqual(PastedLinkRouter.action(for: url, cards: [card("A", prs: [25699]), card("B", prs: [25699])]), .search(url))
        // The same PR number in another repo isn't a match.
        XCTAssertEqual(PastedLinkRouter.action(for: "https://github.com/other/repo/pull/25699", cards: [card("A", prs: [25699])]),
                       .search("https://github.com/other/repo/pull/25699"))
        XCTAssertNil(PastedLinkRouter.action(for: "just some text", cards: []))
    }

    func testSearchFindsCardsForALinearLink() {
        let cards = [card("A", linear: "PLA-1745"), card("B", linear: "PLA-9")]
        let hits = AgentSearch.results(query: "https://linear.app/v/issue/PLA-1745/x", cards: cards) { _ in nil }
        XCTAssertEqual(hits.map(\.title), ["A"])
    }

    @MainActor
    func testClickOutsideTextInputsReleasesFocus() {
        let plain = NSView()
        let inner = NSView(); plain.addSubview(inner)
        XCTAssertTrue(PastedLinkRouter.clickReleasesTextFocus(hit: inner))
        XCTAssertTrue(PastedLinkRouter.clickReleasesTextFocus(hit: nil))
        let scroll = NSScrollView(); let tv = NSTextView(); scroll.documentView = tv
        XCTAssertFalse(PastedLinkRouter.clickReleasesTextFocus(hit: tv))
        XCTAssertFalse(PastedLinkRouter.clickReleasesTextFocus(hit: scroll))
        let field = NSTextField(); let child = NSView(); field.addSubview(child)
        XCTAssertFalse(PastedLinkRouter.clickReleasesTextFocus(hit: child))
    }
}
