import XCTest
@testable import Clawban

@MainActor
final class MasterPanelStateTests: XCTestCase {
    private var suiteName = ""
    private var defaults: UserDefaults!
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        suiteName = "clawban-tests-\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suiteName)
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("panels-\(UUID()).json")
    }

    override func tearDown() {
        defaults.removePersistentDomain(forName: suiteName)
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private func makeStore() -> AppStore { AppStore(fileURL: fileURL, panelDefaults: defaults) }

    func testNewBoardStartsClosedOnChatAtTheDefaultWidth() {
        let store = makeStore()
        let board = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        XCTAssertEqual(store.masterPanel(for: board.id), MasterPanelState())
        XCTAssertEqual(store.masterPanelWidth(for: board.id), PanelWidth.master.ideal)
    }

    func testTabAndWidthArePerBoard() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.openMasterPanel(for: one.id, tab: .canvas)
        store.setMasterPanelWidth(520, for: one.id)
        store.updateMasterPanel(for: two.id) { $0.tab = .minion }

        XCTAssertEqual(store.masterPanel(for: one.id), MasterPanelState(isOpen: true, tab: .canvas, width: 520))
        XCTAssertEqual(store.masterPanel(for: two.id), MasterPanelState(isOpen: false, tab: .minion, width: nil))
        XCTAssertEqual(store.masterPanelWidth(for: two.id), PanelWidth.master.ideal)

        store.selectedBoardID = one.id
        XCTAssertTrue(store.masterPanelOpen)
        store.selectedBoardID = two.id
        XCTAssertFalse(store.masterPanelOpen)
        store.masterPanelOpen = true
        XCTAssertTrue(store.masterPanel(for: two.id).isOpen)
        XCTAssertEqual(store.masterPanel(for: two.id).tab, .minion, "Opening keeps the board's tab")
    }

    func testWidthIsClampedToThePanelLimits() {
        let store = makeStore()
        let board = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.setMasterPanelWidth(5000, for: board.id)
        XCTAssertEqual(store.masterPanelWidth(for: board.id), PanelWidth.master.max)
        store.setMasterPanelWidth(10, for: board.id)
        XCTAssertEqual(store.masterPanelWidth(for: board.id), PanelWidth.master.min)
    }

    func testTheOldSharedWidthIsTheDefaultForBoardsWithoutOne() {
        PanelWidth.master.save(450, in: defaults)
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.setMasterPanelWidth(600, for: one.id)
        XCTAssertEqual(store.masterPanelWidth(for: one.id), 600)
        XCTAssertEqual(store.masterPanelWidth(for: two.id), 450)
    }

    func testStateSurvivesRelaunch() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.openMasterPanel(for: one.id, tab: .minion)
        store.setMasterPanelWidth(480, for: one.id)
        store.updateMasterPanel(for: two.id) { $0.tab = .canvas }

        let reopened = makeStore()
        XCTAssertEqual(reopened.masterPanel(for: one.id), MasterPanelState(isOpen: true, tab: .minion, width: 480))
        XCTAssertEqual(reopened.masterPanel(for: two.id), MasterPanelState(isOpen: false, tab: .canvas, width: nil))
    }

    func testDeletingABoardForgetsItsPanel() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.openMasterPanel(for: one.id, tab: .chat)
        store.deleteBoard(one.id)
        XCTAssertEqual(store.masterPanel(for: one.id), MasterPanelState())
        XCTAssertNil(defaults.data(forKey: MasterPanelStates.key), "Nothing left to save")
    }

    func testSavingLeavesOutDefaultStatesAndLoadingSkipsBadIDs() throws {
        let id = UUID()
        MasterPanelStates.save([id: MasterPanelState(isOpen: true), UUID(): MasterPanelState()], to: defaults)
        XCTAssertEqual(MasterPanelStates.load(from: defaults), [id: MasterPanelState(isOpen: true)])

        let raw = try JSONEncoder().encode(["not-a-uuid": MasterPanelState(isOpen: true)])
        defaults.set(raw, forKey: MasterPanelStates.key)
        XCTAssertEqual(MasterPanelStates.load(from: defaults), [:])

        defaults.set(Data("garbage".utf8), forKey: MasterPanelStates.key)
        XCTAssertEqual(MasterPanelStates.load(from: defaults), [:], "An unreadable value starts every board fresh")
    }

    func testAStoreForAnotherFileKeepsPanelsInMemoryByDefault() {
        let store = AppStore(fileURL: fileURL)
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.openMasterPanel(for: one.id, tab: .canvas)
        XCTAssertTrue(AppStore(fileURL: fileURL).masterPanels.isEmpty)
    }
}
