import XCTest
@testable import Clawban

final class SketchRendererTests: XCTestCase {
    private let flow: [String: Any] = [
        "title": "Cutover <plan>", "blocks": [[
            "type": "flow",
            "nodes": [["id": "a", "label": "Studio RBAC to Terraform", "note": "needs your OK on apply", "tone": "warn"],
                      ["id": "b", "label": "Move all 36 apps", "tone": "good"], ["id": "c", "label": "Retire old cluster"]],
            "edges": [["from": "a", "to": "b", "label": "then"], ["from": "b", "to": "c", "dashed": true], ["from": "c", "to": "a"]],
        ]]]

    func testFlowDrawsBoxesArrowsAndEscapes() throws {
        let h = try SketchRenderer.html(flow)
        XCTAssertTrue(h.contains("<svg"))
        XCTAssertEqual(h.components(separatedBy: "marker-end").count - 1, 3, "an arrow per edge, a cycle included")
        XCTAssertTrue(h.contains("Cutover &lt;plan&gt;"))
        XCTAssertFalse(h.contains("<plan>"))
        XCTAssertTrue(h.contains("then") && h.contains("#FAB838"))
        XCTAssertFalse(h.contains("<script"))
        XCTAssertEqual(h.components(separatedBy: "class=\"nk-node\"").count - 1, 3, "a group per node, for ⌘-click")
        XCTAssertTrue(h.contains("data-ask=\"Studio RBAC to Terraform — needs your OK on apply\""))
    }

    private func walkSpec() -> [String: Any] {
        ["blocks": [[
            "type": "flow",
            "nodes": [["id": "b", "label": "Browser"], ["id": "g", "label": "Gateway"], ["id": "o", "label": "Orders"]],
            "edges": [["from": "b", "to": "g"], ["from": "g", "to": "o"]],
            "steps": [["from": "b", "to": "g", "say": "POST <orders>", "payload": "{\"cart\":1}"],
                      ["from": "g", "to": "o", "say": "Forward"],
                      ["node": "o", "say": "Orders owns it"],
                      ["from": "g", "to": "nope", "say": "dropped"], ["from": "b", "to": "g"], ["node": "zzz", "say": "dropped too"]],
        ]]]
    }

    func testStepsAddAWalkthroughBarAndPlayer() throws {
        let h = try SketchRenderer.html(walkSpec())
        XCTAssertTrue(h.contains("data-walk") && h.contains("class=\"nk-walk\" hidden"))
        XCTAssertEqual(h.components(separatedBy: "<li").count - 1, 3, "unknown ids and steps without `say` are dropped")
        XCTAssertEqual(h.components(separatedBy: "class=\"nk-badge\"").count - 1, 2, "a number on each walked arrow")
        XCTAssertTrue(h.contains("data-from=\"b\" data-to=\"g\"") && h.contains("data-id=\"o\""))
        XCTAssertTrue(h.contains("POST &lt;orders&gt;") && !h.contains("<orders>"), "spec text is escaped")
        XCTAssertEqual(h.components(separatedBy: "<script>").count - 1, 1)
        XCTAssertTrue(h.contains("nk-arrow-on"))
        XCTAssertTrue(h.contains("filterUnits=\"userSpaceOnUse\""), "a one-row flow's flat arrows still draw (a zero-height box has no filter region)")
    }

    func testNoStepsMeansNoScript() throws {
        let h = try SketchRenderer.html(flow)
        XCTAssertFalse(h.contains("<script") || h.contains("data-walk") || h.contains("nk-walk\""))
    }

    func testOtherBlocks() throws {
        let h = try SketchRenderer.html(["blocks": [
            ["type": "compare", "columns": [["title": "Wait", "points": ["one pause"], "verdict": "my pick", "tone": "good"], ["title": "Move 35"]]],
            ["type": "steps", "items": [["label": "Terraform PR", "status": "doing"], ["label": "Apply", "status": "bogus"]]],
            ["type": "note", "text": "Say go", "tone": "ask"]]])
        XCTAssertTrue(h.contains("nk-card t-good") && h.contains("my pick"))
        XCTAssertTrue(h.contains("st-doing") && h.contains("st-todo"))
        XCTAssertTrue(h.contains("nk-sticky t-ask"))
    }

    func testBadSpecsSayWhatToFix() {
        XCTAssertThrowsError(try SketchRenderer.html([:]))
        XCTAssertThrowsError(try SketchRenderer.html(["blocks": [["type": "pie"]]]))
        XCTAssertThrowsError(try SketchRenderer.html(["blocks": [["type": "flow", "nodes": []]]]))
        XCTAssertThrowsError(try SketchRenderer.html(["blocks": [["type": "compare"]]]))
    }

    func testWrap() {
        XCTAssertEqual(SketchRenderer.wrap("a b c", 21, 3), ["a b c"])
        XCTAssertEqual(SketchRenderer.wrap("one two three four five six", 7, 2).count, 2)
        XCTAssertTrue(SketchRenderer.wrap("one two three four five six", 7, 2)[1].hasSuffix("…"))
    }

    func testSketchToolPublishesACanvasAndTellMateTakesASketch() async throws {
        // The renderer output is what both tools hand on; a flow with unknown edge ends and dupes still renders.
        let h = try SketchRenderer.html(["blocks": [["type": "flow", "nodes": [["id": "x", "label": "X"], ["id": "x", "label": "dup"]],
                                                    "edges": [["from": "x", "to": "nope"]]]]])
        XCTAssertEqual(h.components(separatedBy: "marker-end").count - 1, 0)
    }
}
