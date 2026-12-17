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
