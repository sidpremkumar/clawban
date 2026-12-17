import XCTest
@testable import Clawban

/// A build that doesn't know a field (say, an older one without missions) must not erase it from `store.json`.
@MainActor
final class UnknownStoreFieldsTests: XCTestCase {
    private var dir: URL!
    private var url: URL { dir.appendingPathComponent("store.json") }

    override func setUpWithError() throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("unknown-fields-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: dir)
    }

    private func readFile() throws -> [String: Any] {
        try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
    }

    private func writeFile(_ object: [String: Any]) throws {
        try JSONSerialization.data(withJSONObject: object, options: [.prettyPrinted, .sortedKeys]).write(to: url)
    }

    /// Makes a real store file, then adds keys no build knows, as a newer build would have written them.
    private func storeWithFutureKeys() throws -> (boardID: String, cardID: String) {
        AppStore(fileURL: url).saveNow()
        var file = try readFile()
        var boards = try XCTUnwrap(file["boards"] as? [[String: Any]])
        var cards = try XCTUnwrap(file["cards"] as? [[String: Any]])
        let boardID = try XCTUnwrap(boards[0]["id"] as? String)
        let cardID = try XCTUnwrap(cards[0]["id"] as? String)
        boards[0]["futureMissions"] = [["title": "Ship it", "phase": "build"]]
        cards[0]["futureCardField"] = "keep me"
        file["boards"] = boards
        file["cards"] = cards
        file["futureTopLevel"] = 42
        try writeFile(file)
        return (boardID, cardID)
    }

    func testSavingKeepsKeysThisBuildDoesNotKnow() throws {
        let ids = try storeWithFutureKeys()

        let store = AppStore(fileURL: url)
        store.saveNow()

        let file = try readFile()
        XCTAssertEqual(file["futureTopLevel"] as? Int, 42)
        let board = try XCTUnwrap((file["boards"] as? [[String: Any]])?.first { $0["id"] as? String == ids.boardID })
        let missions = try XCTUnwrap(board["futureMissions"] as? [[String: Any]])
        XCTAssertEqual(missions.first?["title"] as? String, "Ship it")
        let card = try XCTUnwrap((file["cards"] as? [[String: Any]])?.first { $0["id"] as? String == ids.cardID })
        XCTAssertEqual(card["futureCardField"] as? String, "keep me")
    }

    func testKeptKeysSurviveRepeatedSaves() throws {
        let ids = try storeWithFutureKeys()
        AppStore(fileURL: url).saveNow()
        AppStore(fileURL: url).saveNow()

        let file = try readFile()
        let board = try XCTUnwrap((file["boards"] as? [[String: Any]])?.first { $0["id"] as? String == ids.boardID })
        XCTAssertNotNil(board["futureMissions"])
        XCTAssertEqual(file["futureTopLevel"] as? Int, 42)
    }

    func testTheStoreStillReadsWhatItWrites() throws {
        _ = try storeWithFutureKeys()
        let first = AppStore(fileURL: url)
        first.saveNow()

        let reread = AppStore(fileURL: url)
        XCTAssertEqual(reread.data.boards.map(\.id), first.data.boards.map(\.id))
        XCTAssertEqual(reread.data.cards.map(\.id), first.data.cards.map(\.id))
        XCTAssertEqual(reread.data.cards.map(\.title), first.data.cards.map(\.title))
    }

    func testNothingUnknownLeavesTheEncodingUntouched() throws {
        let store = AppStore(fileURL: url)
        let encoded = try AppStore.encoder.encode(store.data)
        let fields = UnknownStoreFields(raw: encoded, known: encoded)
        XCTAssertTrue(fields.isEmpty)
        XCTAssertEqual(fields.merged(into: encoded), encoded)
    }

    func testAKnownKeyIsNeverOverwritten() throws {
        let raw = Data(#"{"boards":[{"id":"b","name":"Old","extra":1}],"cards":[],"x":"old"}"#.utf8)
        let known = Data(#"{"boards":[{"id":"b","name":"Old"}],"cards":[]}"#.utf8)
        let fields = UnknownStoreFields(raw: raw, known: known)

        let next = Data(#"{"boards":[{"id":"b","name":"New"}],"cards":[],"x":"new"}"#.utf8)
        let merged = try XCTUnwrap(JSONSerialization.jsonObject(with: fields.merged(into: next)) as? [String: Any])
        let board = try XCTUnwrap((merged["boards"] as? [[String: Any]])?.first)
        XCTAssertEqual(board["name"] as? String, "New")
        XCTAssertEqual(board["extra"] as? Int, 1)
        XCTAssertEqual(merged["x"] as? String, "new")
    }

    func testADeletedBoardTakesItsUnknownKeysWithIt() throws {
        let raw = Data(#"{"boards":[{"id":"gone","extra":1},{"id":"kept","extra":2}],"cards":[]}"#.utf8)
        let known = Data(#"{"boards":[{"id":"gone"},{"id":"kept"}],"cards":[]}"#.utf8)
        let fields = UnknownStoreFields(raw: raw, known: known)

        let next = Data(#"{"boards":[{"id":"kept"}],"cards":[]}"#.utf8)
        let merged = try XCTUnwrap(JSONSerialization.jsonObject(with: fields.merged(into: next)) as? [String: Any])
        let boards = try XCTUnwrap(merged["boards"] as? [[String: Any]])
        XCTAssertEqual(boards.count, 1)
        XCTAssertEqual(boards[0]["extra"] as? Int, 2)
    }
}
