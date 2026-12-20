import XCTest
@testable import Clawban

/// Right-clicking a chat message offers to copy the links it holds.
final class ChatLinkCopyTests: XCTestCase {
    private func links(_ text: String) -> [ChatLinkCopy.Link] {
        ChatLinkCopy.links(in: RichMarkdown.parse(text))
    }

    func testMarkdownLinkKeepsItsLabel() {
        let found = links("See [the PR](https://github.com/o/r/pull/1) now.")
        XCTAssertEqual(found, [.init(label: "the PR", url: URL(string: "https://github.com/o/r/pull/1")!)])
    }

    func testBareURLIsFound() {
        XCTAssertEqual(links("Docs at https://example.com/a?b=1 for you").map(\.url.absoluteString),
                       ["https://example.com/a?b=1"])
    }

    func testLinkIsListedOnceAndInOrder() {
        let found = links("[a](https://x.test/1) then https://x.test/2 and again [b](https://x.test/1)")
        XCTAssertEqual(found.map(\.url.absoluteString), ["https://x.test/1", "https://x.test/2"])
        XCTAssertEqual(found.first?.label, "a")
    }

    func testCodeBlocksAreSkippedButListsAndQuotesAreNot() {
        let text = "```\nhttps://in.code/1\n```\n- [item](https://x.test/item)\n> https://x.test/quote"
        XCTAssertEqual(links(text).map(\.url.absoluteString), ["https://x.test/item", "https://x.test/quote"])
    }

    func testTableCellsAreSearched() {
        let table = MarkdownTable(header: ["PR"], alignments: [.leading], rows: [["[#5](https://x.test/5)"]])
        XCTAssertEqual(ChatLinkCopy.links(in: table).map(\.url.absoluteString), ["https://x.test/5"])
    }

    func testMenuTitles() {
        let a = ChatLinkCopy.Link(label: "short", url: URL(string: "https://x.test/")!)
        XCTAssertEqual(ChatLinkCopy.title(for: a, among: 1), "Copy Link")
        XCTAssertEqual(ChatLinkCopy.title(for: a, among: 2), "Copy Link: short")
        let long = ChatLinkCopy.Link(label: String(repeating: "w", count: 80), url: a.url)
        XCTAssertLessThan(ChatLinkCopy.title(for: long, among: 2).count, 60)
    }
}
