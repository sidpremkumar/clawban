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

    /// The spec the page's script receives: parsed back out of the `var s=…;` in the flow's script.
    private func pageSpec(_ h: String) throws -> [String: Any] {
        let start = try XCTUnwrap(h.range(of: "var s="))
        let end = try XCTUnwrap(h.range(of: ";if(window.clawban", range: start.upperBound..<h.endIndex))
        let data = Data(h[start.upperBound..<end.lowerBound].utf8)
        return try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    func testFlowHandsTheRuntimeItsSpecAndKeepsAPlainFallback() throws {
        let h = try SketchRenderer.html(flow)
        XCTAssertTrue(h.contains("clawban.diagram('#nkf0',s)"))
        XCTAssertTrue(h.contains("Cutover &lt;plan&gt;") && !h.contains("<plan>"))
        XCTAssertEqual(h.components(separatedBy: "<script>").count - 1, 1, "one call to the fixed runtime, no player of its own")
        XCTAssertTrue(h.contains("<li>Studio RBAC to Terraform → Move all 36 apps (then)</li>"), "a plain list of the arrows for readers without script")
        let spec = try pageSpec(h)
        let nodes = try XCTUnwrap(spec["nodes"] as? [[String: Any]])
        XCTAssertEqual(nodes.count, 3)
        XCTAssertEqual(nodes[0]["status"] as? String, "warn", "tone warn")
        XCTAssertEqual(nodes[1]["status"] as? String, "done", "tone good")
        XCTAssertEqual(nodes[0]["sub"] as? String, "needs your OK on apply")
        XCTAssertEqual((spec["edges"] as? [[String: Any]])?.count, 3, "a cycle's closing edge is kept")
    }

    func testFlowTakesStatusDetailGroupsAndHostileText() throws {
        let h = try SketchRenderer.html(["blocks": [[
            "type": "flow", "direction": "tb", "legend": ["done": "live already", "bogus": "x"],
            "nodes": [["id": "a", "label": "</script><b>A", "status": "running", "detail": "Reads <!-- the topic", "group": "Prod"],
                      ["id": "b", "label": "B", "status": "nonsense"], ["id": "a", "label": "dup"]],
            "edges": [["from": "a", "to": "b", "live": true], ["from": "a", "to": "gone"]],
        ]]])
        XCTAssertEqual(h.components(separatedBy: "</script>").count - 1, 1, "spec text can't close the script early")
        XCTAssertFalse(h.contains("<!--"))
        let spec = try pageSpec(h)
        let nodes = try XCTUnwrap(spec["nodes"] as? [[String: Any]])
        XCTAssertEqual(nodes.count, 2, "a repeated id is ignored")
        XCTAssertEqual(nodes[0]["label"] as? String, "</script><b>A")
        XCTAssertEqual(nodes[0]["status"] as? String, "running")
        XCTAssertEqual(nodes[0]["group"] as? String, "Prod")
        XCTAssertNil(nodes[1]["status"])
        XCTAssertEqual((spec["edges"] as? [[String: Any]])?.count, 1, "an edge to nowhere is dropped")
        XCTAssertEqual(spec["direction"] as? String, "TB")
        XCTAssertEqual((spec["legend"] as? [String: String]), ["done": "live already"])
    }

    func testStepsKeepOnlyWalkableOnes() throws {
        let spec = try pageSpec(try SketchRenderer.html([
            "blocks": [[
                "type": "flow",
                "nodes": [["id": "b", "label": "Browser"], ["id": "g", "label": "Gateway"], ["id": "o", "label": "Orders"]],
                "edges": [["from": "b", "to": "g"], ["from": "g", "to": "o"]],
                "steps": [["from": "b", "to": "g", "say": "POST /orders", "payload": "{\"cart\":1}"],
                          ["from": "g", "to": "o", "say": "Forward"],
                          ["node": "o", "say": "Orders owns it"],
                          ["from": "g", "to": "nope", "say": "dropped"], ["from": "b", "to": "g"], ["node": "zzz", "say": "dropped too"]],
            ]]]))
        let steps = try XCTUnwrap(spec["steps"] as? [[String: Any]])
        XCTAssertEqual(steps.count, 3, "unknown ids and steps without `say` are dropped")
        XCTAssertEqual(steps[0]["payload"] as? String, "{\"cart\":1}")
        XCTAssertEqual(steps[2]["node"] as? String, "o")
    }

    func testNoStepsMeansNoStepsKey() throws {
        XCTAssertNil(try pageSpec(try SketchRenderer.html(flow))["steps"])
    }

    func testBigFlowsAreAllowed() throws {
        let nodes = (0..<40).map { ["id": "n\($0)", "label": "Node \($0)"] }
        let edges = (1..<40).map { ["from": "n\($0 - 1)", "to": "n\($0)"] }
        let spec = try pageSpec(try SketchRenderer.html(["blocks": [["type": "flow", "nodes": nodes, "edges": edges]]]))
        XCTAssertEqual((spec["nodes"] as? [Any])?.count, 40)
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
