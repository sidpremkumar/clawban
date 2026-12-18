import XCTest
@testable import Clawban

@MainActor
final class BoardClickCoalescingTests: XCTestCase {
    private var fileURL: URL!
    private var defaults: UserDefaults!
    private var suiteName = ""
    private var savedWindow: Duration = .zero
    private var savedQuiet: Duration = .zero

    override func setUp() {
        super.setUp()
        suiteName = "clawban-tests-\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suiteName)
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("clicks-\(UUID()).json")
        savedWindow = AppStore.boardClickWindow
        savedQuiet = AppStore.boardClickQuiet
        AppStore.boardClickWindow = .seconds(5)
        AppStore.boardClickQuiet = .milliseconds(60)
    }

    override func tearDown() {
        AppStore.boardClickWindow = savedWindow
        AppStore.boardClickQuiet = savedQuiet
        defaults.removePersistentDomain(forName: suiteName)
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private func boards() -> (AppStore, [UUID]) {
        let store = AppStore(fileURL: fileURL, panelDefaults: defaults)
        let ids = (0..<4).map { store.addBoard(Board(name: "B\($0)", columns: Board.personalColumns())).id }
        store.selectedBoardID = ids[0]
        return (store, ids)
    }

    func testTheFirstClickShowsTheBoardAtOnce() {
        let (store, ids) = boards()
        store.selectBoardFromClick(ids[1])
        XCTAssertEqual(store.selectedBoardID, ids[1])
        XCTAssertNil(store.boardClickTarget)
    }

    func testAQuickRunOfClicksShowsOnlyTheLastBoardAndHighlightsEachAtOnce() async throws {
        let (store, ids) = boards()
        store.selectBoardFromClick(ids[1])
        let applied = store.boardClicksApplied
        store.selectBoardFromClick(ids[2])
        XCTAssertEqual(store.boardClickTarget, ids[2], "the sidebar highlights the click at once")
        XCTAssertEqual(store.selectedBoardID, ids[1], "but the board waits for the clicks to stop")
        store.selectBoardFromClick(ids[3])
        XCTAssertEqual(store.boardClickTarget, ids[3])
        try await Task.sleep(for: .milliseconds(250))
        XCTAssertEqual(store.selectedBoardID, ids[3])
        XCTAssertNil(store.boardClickTarget)
        XCTAssertEqual(store.boardClicksApplied, applied + 1, "the board in between was never built")
    }

    func testAClickAfterThePauseShowsAtOnce() async throws {
        AppStore.boardClickWindow = .milliseconds(30)
        let (store, ids) = boards()
        store.selectBoardFromClick(ids[1])
        try await Task.sleep(for: .milliseconds(80))
        store.selectBoardFromClick(ids[2])
        XCTAssertEqual(store.selectedBoardID, ids[2])
    }

    func testAnotherWayOfOpeningABoardCancelsTheHeldClick() async throws {
        let (store, ids) = boards()
        store.selectBoardFromClick(ids[1])
        store.selectBoardFromClick(ids[2])
        store.selectedBoardID = ids[3]
        XCTAssertNil(store.boardClickTarget)
        try await Task.sleep(for: .milliseconds(250))
        XCTAssertEqual(store.selectedBoardID, ids[3])
    }
}
