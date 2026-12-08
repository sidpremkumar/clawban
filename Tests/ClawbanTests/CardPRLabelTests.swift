import XCTest
@testable import Clawban

/// A card's own PR labels: the override that replaces the board's, and legacy extras on top of them. Nothing
/// here runs gh.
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

    // MARK: Override

    private func card(override: [String]?, extras: [String]? = nil) -> Card {
        var c = card(labels: extras)
        c.prLabelOverride = override
        return c
    }

    func testEffectiveLabels() {
        let board = ["ai-generated", "security"]
        XCTAssertEqual(PRLabelLogic.effective(board: board, card: card(override: nil)), board, "nil uses the board's")
        XCTAssertEqual(PRLabelLogic.effective(board: board, card: card(override: nil, extras: ["bug"])),
                       ["ai-generated", "security", "bug"], "legacy extras still add to the board's")
        XCTAssertEqual(PRLabelLogic.effective(board: board, card: card(override: ["bug", " Bug"])), ["bug"],
                       "an override replaces the board's")
        XCTAssertEqual(PRLabelLogic.effective(board: board, card: card(override: [], extras: ["bug"])), [],
                       "an empty override means no labels, legacy extras included")
        XCTAssertEqual(PRLabelLogic.effective(board: [], card: card(override: ["bug"])), ["bug"])
        var c = card(override: ["bug"])
        let b = Board(name: "B", columns: Board.personalColumns(), prLabels: ["a"])
        XCTAssertEqual(c.agentPRLabels(on: b), ["bug"])
        c.prLabelOverride = nil
        XCTAssertEqual(c.agentPRLabels(on: b), ["a"])
    }

    func testOverrideDecidesWhatGetsLabelled() {
        XCTAssertEqual(PRLabelLogic.prsToLabel(card: card(override: []), boardLabels: ["a"]), [],
                       "an empty override skips the board's labels")
        XCTAssertEqual(PRLabelLogic.prsToLabel(card: card(override: ["bug"]), boardLabels: []).map(\.number), [1])
        XCTAssertEqual(PRLabelLogic.prsToLabel(card: card(override: nil), boardLabels: ["a"]).map(\.number), [1])
    }

    func testPickedLabelsBecomeAnOverrideOnlyWhenTheyDiffer() {
        XCTAssertNil(PRLabelLogic.override(["Security", "ai-generated"], board: ["ai-generated", "security"]),
                     "the board's labels (any case or order) follow the board")
        XCTAssertNil(PRLabelLogic.override([], board: []))
        XCTAssertEqual(PRLabelLogic.override([], board: ["a"]), [], "removing the board's labels")
        XCTAssertEqual(PRLabelLogic.override(["a", "bug"], board: ["a"]), ["a", "bug"])
        XCTAssertEqual(PRLabelLogic.override(["bug"], board: []), ["bug"])
    }

    func testStoreSetsOverrideAndDropsLegacyExtras() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-card-labels-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        let b = store.addBoard(Board(name: "B", columns: Board.personalColumns()))
        var c = try XCTUnwrap(store.addCard(title: "C", boardID: b.id, columnID: b.columns[0].id))
        c.prLabels = ["old"]
        store.updateCard(c)

        store.setPRLabelOverride(["bug", "Bug", " x "], cardID: c.id)
        XCTAssertEqual(store.card(c.id)?.prLabelOverride, ["bug", "x"])
        XCTAssertNil(store.card(c.id)?.prLabels)
        store.setPRLabelOverride([], cardID: c.id)
        XCTAssertEqual(store.card(c.id)?.prLabelOverride, [])
        store.setPRLabelOverride(nil, cardID: c.id)
        XCTAssertNil(store.card(c.id)?.prLabelOverride)
        XCTAssertFalse(store.card(c.id)?.dirty ?? true, "PR labels never sync to Linear")
    }

    func testOverrideRoundTripsAndOldCardsDecodeWithout() throws {
        let board = Board(name: "B", columns: Board.personalColumns())
        var c = Card(boardID: board.id, columnID: board.columns[0].id, title: "Card")
        c.prLabelOverride = []
        var obj = try XCTUnwrap(JSONSerialization.jsonObject(with: AppStore.encoder.encode(AppData(boards: [board], cards: [c]))) as? [String: Any])
        let same = try AppStore.decoder.decode(AppData.self, from: JSONSerialization.data(withJSONObject: obj))
        XCTAssertEqual(same.cards[0].prLabelOverride, [], "an empty override (no labels) survives a save")
        var cd = try XCTUnwrap((obj["cards"] as? [[String: Any]])?.first)
        XCTAssertNotNil(cd.removeValue(forKey: "prLabelOverride"))
        obj["cards"] = [cd]
        let old = try AppStore.decoder.decode(AppData.self, from: JSONSerialization.data(withJSONObject: obj))
        XCTAssertNil(old.cards[0].prLabelOverride)
        XCTAssertEqual(old.cards[0].agentPRLabels(on: Board(name: "B", columns: [], prLabels: ["a"])), ["a"])
    }
}
