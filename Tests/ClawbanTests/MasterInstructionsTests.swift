import XCTest
@testable import Clawban

@MainActor
final class MasterInstructionsTests: XCTestCase {
    private func board(_ instructions: String? = nil) -> Board {
        var b = Board(name: "Eng", columns: Board.personalColumns())
        b.masterInstructions = instructions
        return b
    }

    func testNothingSetMeansNoSection() {
        XCTAssertNil(MasterInstructions.text(board: board(), global: nil))
        XCTAssertNil(MasterInstructions.text(board: board("  \n "), global: "   "))
        XCTAssertEqual(MasterInstructions.section(board(), global: nil), "")
    }

    func testGlobalAndBoardCombine() {
        XCTAssertEqual(MasterInstructions.text(board: board(), global: " Be terse. "), "Be terse.")
        XCTAssertEqual(MasterInstructions.text(board: board("Check CI."), global: nil), "Check CI.")
        XCTAssertEqual(MasterInstructions.text(board: board("Check CI."), global: "Be terse."),
                       "For every board:\nBe terse.\n\nFor this board:\nCheck CI.")
    }

    func testGlobalReadsFromDefaults() {
        let d = UserDefaults(suiteName: "mi-\(UUID().uuidString)")!
        XCTAssertNil(MasterInstructions.global(d))
        d.set("  Always check the PR bot  ", forKey: MasterInstructions.globalKey)
        XCTAssertEqual(MasterInstructions.global(d), "Always check the PR bot")
    }

    func testMasterPromptCarriesTheInstructions() {
        let p = MasterSession.prompt(for: board("Wait for Rounds."))
        XCTAssertTrue(p.contains("## The user's standing instructions"))
        XCTAssertTrue(p.contains("Wait for Rounds."))
        XCTAssertTrue(p.contains("clawban_board_status"))
    }

    func testMasterPromptMakesItAMinionThatAsksWhenUnsure() {
        let p = MasterSession.prompt(for: board(""))
        XCTAssertTrue(p.contains("Work like the user's minion"))
        XCTAssertTrue(p.contains("Ask when you're not sure"))
        XCTAssertTrue(p.contains("`clawban_notify_user` with kind `question`"))
        XCTAssertTrue(p.contains("turns green and ready for review"))
        XCTAssertFalse(p.contains("Do not change anything until the user asks"))
    }

    func testOldStoresDecodeWithoutInstructions() throws {
        let b = board("x")
        var json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(b)) as! [String: Any]
        json.removeValue(forKey: "masterInstructions")
        let decoded = try JSONDecoder().decode(Board.self, from: JSONSerialization.data(withJSONObject: json))
        XCTAssertNil(decoded.masterInstructions)
    }
}
