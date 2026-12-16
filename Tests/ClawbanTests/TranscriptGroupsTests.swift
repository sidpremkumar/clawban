import XCTest
@testable import Clawban

/// The work between two messages folds into one line.
final class TranscriptGroupsTests: XCTestCase {
    private func item(_ id: String, _ kind: TranscriptItem.Kind, _ status: TranscriptItemStatus = .completed) -> TranscriptItem {
        TranscriptItem(id: id, ordinal: 0, status: status, streaming: false, updatedAt: "", kind: kind)
    }
    private func tool(_ id: String, _ kind: TranscriptTool.Kind = .mcp, _ status: TranscriptItemStatus = .completed,
                      page: TranscriptHTMLPage? = nil) -> TranscriptItem {
        item(id, .tool(TranscriptTool(kind: kind, summary: "Called \(id)", page: page)), status)
    }
    private func thought(_ id: String) -> TranscriptItem { item(id, .reasoning(text: "hm")) }
    private func mate(_ id: String) -> TranscriptItem { item(id, .message(isUser: false, text: "Hi", images: [], fromAgent: false)) }
    private func note(_ id: String, _ text: String) -> TranscriptItem {
        item(id, .message(isUser: true, text: text, images: [], fromAgent: true))
    }
    private let triage = "[Clawban] Inbox triage: 1 new item from the minion.\n- ib-1 [Decision] x"

    func testWorkBetweenMessagesIsOneBlock() {
        let items = [mate("a"), note("b", triage), tool("c"), thought("d"), mate("e"), tool("f")]
        let blocks = TranscriptBlock.group(items)
        XCTAssertEqual(blocks, [.item(items[0]), .activity(Array(items[1...3])), .item(items[4]), .activity([items[5]])])
        XCTAssertEqual(blocks.map(\.id), ["a", "b", "e", "f"])
        XCTAssertTrue(blocks[1].contains("d"))
        XCTAssertEqual(TranscriptBlock.group(items + [tool("g")]).last?.id, "f", "a growing block keeps its id")
    }

    func testWhatTheUserMustSeeStaysOut() {
        let page = TranscriptHTMLPage(attachmentID: "p", title: "", height: 100)
        let items = [tool("page", page: page), tool("canvas"), item("ask", .request(text: "?", pending: nil), .waiting),
                     item("err", .notice(text: "Failed", isError: true)), note("minion", "[Minion] Done."),
                     note("typed", "Can you look?")]
        XCTAssertEqual(TranscriptBlock.group(items, standalone: ["canvas"]), items.map(TranscriptBlock.item))
    }

    func testSummaryLeadsWithClawbansNote() {
        let s = ActivitySummary([note("a", triage), tool("b"), thought("c")])
        XCTAssertEqual(s.text, "Inbox triage: 1 new item from the minion")
        XCTAssertEqual(s.detail, "2 steps")
        XCTAssertTrue(s.fromClawban)
        XCTAssertEqual(ActivitySummary([note("a", triage), note("b", triage)]).text, "2 updates from Clawban")
    }

    func testSummaryCountsTheWork() {
        XCTAssertEqual(ActivitySummary([thought("a")]).text, "Thought")
        let s = ActivitySummary([thought("a"), tool("b", .command, .failed), tool("c", .command), tool("d", .edit), tool("e")])
        XCTAssertEqual(s.text, "Edited 1 file, ran 2 commands, called 1 tool")
        XCTAssertEqual(s.failed, 1)
        XCTAssertFalse(s.live)
    }

    func testSummaryShowsTheRunningStep() {
        let s = ActivitySummary([note("a", triage), tool("b"), tool("c", .mcp, .running)])
        XCTAssertTrue(s.live)
        XCTAssertEqual(s.text, "Called c")
        XCTAssertFalse(ActivitySummary([tool("a", .mcp, .running), tool("b")]).live, "left over from an interrupted turn")
    }
}
