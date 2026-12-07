import XCTest
@testable import Clawban

/// A card's own PR labels on top of the board's. Nothing here runs gh.
@MainActor
final class CardPRLabelTests: XCTestCase {
    private func card(labels: [String]?, labelled: [String]? = nil) -> Card {
        var c = Card(boardID: UUID(), columnID: UUID(), title: "Card")
        var agent = CardAgent(threadID: "t")
        agent.pullRequests = [PullRequestRef(number: 1, url: "https://github.com/demo/trailhead/pull/1", state: "open")]
        c.agent = agent
        c.prLabels = labels
        c.labelledPRs = labelled
        return c
    }

    func testCombinedIsBoardFirstAndDeduped() {
        XCTAssertEqual(PRLabelLogic.combined(board: ["ai-generated", "Security"], card: ["security", "bug", " Bug "]),
                       ["ai-generated", "Security", "bug"])
        XCTAssertEqual(PRLabelLogic.combined(board: [], card: ["bug"]), ["bug"])
        XCTAssertEqual(PRLabelLogic.combined(board: ["a"], card: nil), ["a"])
        XCTAssertEqual(PRLabelLogic.combined(board: [], card: nil), [])
    }

    func testCardLabelsAloneGetAPRLabelled() {
        XCTAssertEqual(PRLabelLogic.prsToLabel(card: card(labels: ["bug"]), boardLabels: []).map(\.number), [1])
        XCTAssertEqual(PRLabelLogic.prsToLabel(card: card(labels: nil), boardLabels: []), [])
        XCTAssertEqual(PRLabelLogic.prsToLabel(card: card(labels: []), boardLabels: []), [])
    }

    func testLabelledPRsAreStillSkipped() {
        let c = card(labels: ["bug"], labelled: ["https://github.com/demo/trailhead/pull/1"])
        XCTAssertEqual(PRLabelLogic.prsToLabel(card: c, boardLabels: ["a"]), [])
    }

    func testMissingMessageNamesCardLabels() {
        let url = "https://github.com/demo/trailhead/pull/1"
        XCTAssertFalse(PRLabelLogic.missingMessage(["x"], url: url).contains("card's own"))
        XCTAssertTrue(PRLabelLogic.missingMessage(["x"], url: url, cardOnly: ["x"]).contains("\"x\" comes from a card's own"))
    }

    func testCardLabelsRoundTripAndOldCardsDecode() throws {
        let board = Board(name: "B", columns: Board.personalColumns())
        var c = Card(boardID: board.id, columnID: board.columns[0].id, title: "Card")
        c.prLabels = ["bug", "help wanted"]
        var obj = try XCTUnwrap(JSONSerialization.jsonObject(with: AppStore.encoder.encode(AppData(boards: [board], cards: [c]))) as? [String: Any])
        let same = try AppStore.decoder.decode(AppData.self, from: JSONSerialization.data(withJSONObject: obj))
        XCTAssertEqual(same.cards[0].prLabels, ["bug", "help wanted"])
        var cd = try XCTUnwrap((obj["cards"] as? [[String: Any]])?.first)
        XCTAssertNotNil(cd.removeValue(forKey: "prLabels"))
        obj["cards"] = [cd]
        let old = try AppStore.decoder.decode(AppData.self, from: JSONSerialization.data(withJSONObject: obj))
        XCTAssertNil(old.cards[0].prLabels)
    }
}
