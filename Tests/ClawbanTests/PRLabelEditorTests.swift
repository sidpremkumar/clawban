import XCTest
@testable import Clawban

final class PRLabelEditorTests: XCTestCase {
    func testParsesPRLabels() {
        let json = #"{"labels":[{"name":"bug","color":"d73a4a"},{"name":"ai-generated"}]}"#
        XCTAssertEqual(PRLabelEditLogic.parse(prJSON: Data(json.utf8)), ["bug", "ai-generated"])
        XCTAssertEqual(PRLabelEditLogic.parse(prJSON: Data(#"{"labels":[]}"#.utf8)), [])
        XCTAssertNil(PRLabelEditLogic.parse(prJSON: Data("nope".utf8)))
    }

    func testApplyingIgnoresCase() {
        XCTAssertEqual(PRLabelEditLogic.applying("Bug", adding: false, to: ["bug", "x"]), ["x"])
        XCTAssertEqual(PRLabelEditLogic.applying("y", adding: true, to: ["x"]), ["x", "y"])
        XCTAssertEqual(PRLabelEditLogic.applying("x", adding: true, to: ["X"]), ["x"])
    }

    func testArgs() {
        XCTAssertEqual(PRLabelEditLogic.editArgs(url: "u", name: "a b", adding: true), ["pr", "edit", "u", "--add-label", "a b"])
        XCTAssertEqual(PRLabelEditLogic.editArgs(url: "u", name: "a", adding: false), ["pr", "edit", "u", "--remove-label", "a"])
        XCTAssertEqual(PRLabelEditLogic.listArgs(repo: "o/r").prefix(4), ["label", "list", "-R", "o/r"])
    }
}
