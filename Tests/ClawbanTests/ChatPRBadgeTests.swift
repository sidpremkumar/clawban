import XCTest
@testable import Clawban

final class ChatPRBadgeTests: XCTestCase {
    func testFindsDistinctPRURLsInOrder() {
        let text = "See [#12](https://github.com/o/r/pull/12) and https://github.com/o/r/pull/34, again https://github.com/o/r/pull/12."
        XCTAssertEqual(ChatPRBadge.urls(in: text), ["https://github.com/o/r/pull/12", "https://github.com/o/r/pull/34"])
    }

    func testIgnoresNonPRLinks() {
        XCTAssertTrue(ChatPRBadge.urls(in: "https://github.com/o/r/issues/5 and https://linear.app/x/issue/ABC-1").isEmpty)
    }

    func testStateNeedsKnownDetails() {
        XCTAssertNil(ChatPRBadge.state(nil))
    }
}

final class ChatPRLabelTests: XCTestCase {
    func testShortTitleKeepsShortTitles() {
        XCTAssertEqual(ChatPRBadge.shortTitle("Fix the login bug"), "Fix the login bug")
    }

    func testShortTitleCutsAtAWord() {
        XCTAssertEqual(ChatPRBadge.shortTitle("Batch GraphQL PR discovery for Rex worktrees and more"), "Batch GraphQL PR discovery for Rex…")
    }

    func testShortTitleCutsAWordlessRun() {
        let out = ChatPRBadge.shortTitle(String(repeating: "x", count: 80))
        XCTAssertEqual(out, String(repeating: "x", count: ChatPRBadge.labelLimit) + "…")
    }

    func testBareReferencesAreReplaceable() {
        for text in ["#27269", "repo#12", "owner/repo#12", "https://github.com/o/r/pull/1"] {
            XCTAssertTrue(ChatPRBadge.isBareReference(text), text)
        }
    }

    func testWrittenLinkTextStays() {
        for text in ["the fix", "PR #12", "see #12"] { XCTAssertFalse(ChatPRBadge.isBareReference(text), text) }
    }
}
