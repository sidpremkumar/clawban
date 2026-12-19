import XCTest
@testable import Clawban

final class CanvasPickerTests: XCTestCase {
    func testPickFromMessage() {
        let pick = CanvasPicker.Pick(message: ["type": "pick", "text": "  S1 #27266 (draft)  ", "selector": "g.nk-node:nth-of-type(2)",
                                               "tag": "g"])
        XCTAssertEqual(pick, CanvasPicker.Pick(text: "S1 #27266 (draft)", selector: "g.nk-node:nth-of-type(2)", tag: "g"))
        XCTAssertNil(CanvasPicker.Pick(message: ["type": "query", "text": "x"]))
        XCTAssertNil(CanvasPicker.Pick(message: ["type": "pick", "text": " ", "selector": ""]))
        XCTAssertNil(CanvasPicker.Pick(message: "pick"))
        let long = CanvasPicker.Pick(message: ["type": "pick", "text": String(repeating: "a", count: 900)])
        XCTAssertEqual(long?.text.count, 280)
    }

    func testQuoteNamesTheSourceTextAndSelector() {
        let pick = CanvasPicker.Pick(text: "WAL cap\nstays at 4 GB", selector: "p.nk-sticky", tag: "p")
        let q = CanvasPicker.quote(pick, source: CanvasPicker.source(canvas: "Prod: DMS", version: 4))
        XCTAssertEqual(q, "> On the canvas \"Prod: DMS\" (v4): \"WAL cap stays at 4 GB\" (`p.nk-sticky`)")
        let bare = CanvasPicker.quote(CanvasPicker.Pick(text: "", selector: "div > svg", tag: "svg"),
                                      source: CanvasPicker.source(page: ""))
        XCTAssertEqual(bare, "> On the page above: a <svg> (`div > svg`)")
    }

    func testReferenceNamesTheCanvasByTitleVersionAndID() {
        XCTAssertEqual(CanvasPicker.reference(canvas: "Board status", version: 13, id: "abc"),
                       "> About the canvas \"Board status\" (v13, id `abc`)")
    }

    func testInsertPutsTheQuoteOnItsOwnLineAndLeavesRoomForTheQuestion() {
        let empty = CanvasPicker.insert(quote: "> q", into: "", at: nil)
        XCTAssertEqual(empty.text, "> q\n\n")
        XCTAssertEqual(empty.cursor, 5)

        let after = CanvasPicker.insert(quote: "> q", into: "why", at: 3)
        XCTAssertEqual(after.text, "why\n> q\n\n")
        XCTAssertEqual(after.cursor, (after.text as NSString).length)

        let middle = CanvasPicker.insert(quote: "> q", into: "a\nb", at: 2)
        XCTAssertEqual(middle.text, "a\n> q\n\nb")
        XCTAssertEqual(middle.cursor, 7)
    }

    func testScriptCarriesTheAccentAndPostsToTheHandler() {
        let js = CanvasPicker.script(accent: "#7C8CFF")
        XCTAssertTrue(js.contains("const ACCENT = '#7C8CFF'"))
        XCTAssertTrue(js.contains("messageHandlers.\(CanvasPicker.handlerName)"))
        XCTAssertTrue(js.contains("closest('a[href]')"), "⌘-click on a link keeps mentioning the link")
    }
}
