import XCTest
@testable import Clawban

@MainActor
final class MatePanelStateTests: XCTestCase {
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
        XCTAssertEqual(store.matePanel(for: board.id), MatePanelState())
        XCTAssertEqual(store.matePanelWidth(for: board.id), PanelWidth.mate.ideal)
    }

    func testTabAndWidthArePerBoard() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.openMatePanel(for: one.id, tab: .canvas)
        store.setMatePanelWidth(520, for: one.id)
        store.updateMatePanel(for: two.id) { $0.tab = .minion }

        XCTAssertEqual(store.matePanel(for: one.id), MatePanelState(isOpen: true, tab: .canvas, width: 520))
        XCTAssertEqual(store.matePanel(for: two.id), MatePanelState(isOpen: false, tab: .minion, width: nil))
        XCTAssertEqual(store.matePanelWidth(for: two.id), PanelWidth.mate.ideal)

        store.selectedBoardID = one.id
        XCTAssertTrue(store.matePanelOpen)
        store.selectedBoardID = two.id
        XCTAssertFalse(store.matePanelOpen)
        store.matePanelOpen = true
        XCTAssertTrue(store.matePanel(for: two.id).isOpen)
        XCTAssertEqual(store.matePanel(for: two.id).tab, .minion, "Opening keeps the board's tab")
    }

    func testWidthIsClampedToThePanelLimits() {
        let store = makeStore()
        let board = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.setMatePanelWidth(5000, for: board.id)
        XCTAssertEqual(store.matePanelWidth(for: board.id), PanelWidth.mate.max)
        store.setMatePanelWidth(10, for: board.id)
        XCTAssertEqual(store.matePanelWidth(for: board.id), PanelWidth.mate.min)
    }

    func testTheOldSharedWidthIsTheDefaultForBoardsWithoutOne() {
        PanelWidth.mate.save(450, in: defaults)
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.setMatePanelWidth(600, for: one.id)
        XCTAssertEqual(store.matePanelWidth(for: one.id), 600)
        XCTAssertEqual(store.matePanelWidth(for: two.id), 450)
    }

    func testStateSurvivesRelaunch() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.openMatePanel(for: one.id, tab: .minion)
        store.setMatePanelWidth(480, for: one.id)
        store.updateMatePanel(for: two.id) { $0.tab = .canvas }

        let reopened = makeStore()
        XCTAssertEqual(reopened.matePanel(for: one.id), MatePanelState(isOpen: true, tab: .minion, width: 480))
        XCTAssertEqual(reopened.matePanel(for: two.id), MatePanelState(isOpen: false, tab: .canvas, width: nil))
    }

    func testDeletingABoardForgetsItsPanel() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.openMatePanel(for: one.id, tab: .chat)
        store.deleteBoard(one.id)
        XCTAssertEqual(store.matePanel(for: one.id), MatePanelState())
        XCTAssertNil(defaults.data(forKey: MatePanelStates.key), "Nothing left to save")
    }

    func testSavingLeavesOutDefaultStatesAndLoadingSkipsBadIDs() throws {
        let id = UUID()
        MatePanelStates.save([id: MatePanelState(isOpen: true), UUID(): MatePanelState()], to: defaults)
        XCTAssertEqual(MatePanelStates.load(from: defaults), [id: MatePanelState(isOpen: true)])

        let raw = try JSONEncoder().encode(["not-a-uuid": MatePanelState(isOpen: true)])
        defaults.set(raw, forKey: MatePanelStates.key)
        XCTAssertEqual(MatePanelStates.load(from: defaults), [:])

        defaults.set(Data("garbage".utf8), forKey: MatePanelStates.key)
        XCTAssertEqual(MatePanelStates.load(from: defaults), [:], "An unreadable value starts every board fresh")
    }

    func testAStoreForAnotherFileKeepsPanelsInMemoryByDefault() {
        let store = AppStore(fileURL: fileURL)
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.openMatePanel(for: one.id, tab: .canvas)
        XCTAssertTrue(AppStore(fileURL: fileURL).matePanels.isEmpty)
    }

    /// Whether `change` notifies an observer of what `read` reads.
    private func notifies(_ read: () -> Void, when change: () -> Void) -> Bool {
        var fired = false
        withObservationTracking(read) { fired = true }
        change()
        return fired
    }

    func testANewWidthDoesNotNotifyStateObservers() {
        let store = makeStore()
        let board = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.openMatePanel(for: board.id, tab: .chat)

        XCTAssertFalse(notifies({ _ = store.matePanel(for: board.id) }, when: { store.setMatePanelWidth(520, for: board.id) }),
                       "A drag's new width mustn't re-evaluate views that ask whether the panel is open")
        XCTAssertTrue(notifies({ _ = store.matePanelWidth(for: board.id) }, when: { store.setMatePanelWidth(600, for: board.id) }))
        XCTAssertTrue(notifies({ _ = store.matePanel(for: board.id) }, when: { store.matePanelOpen = false }))
        XCTAssertFalse(notifies({ _ = store.matePanelWidth(for: board.id) }, when: { store.openMatePanel(for: board.id, tab: .canvas) }))
        var stateFired = false, widthFired = false
        withObservationTracking { _ = store.matePanel(for: board.id) } onChange: { stateFired = true }
        withObservationTracking { _ = store.matePanelWidth(for: board.id) } onChange: { widthFired = true }
        store.deleteBoard(board.id)
        XCTAssertTrue(stateFired && widthFired, "Deleting a board notifies both parts")
    }

    func testMentionShowsAChatWithAComposer() {
        var onMates = MatePanelState(); onMates.matesOpen = true
        onMates.showComposerForMention()
        XCTAssertFalse(onMates.matesOpen, "The message board has no mention composer: the chat replaces it")

        for tab in [MatePanelTab.canvas, .inbox] {
            var state = MatePanelState(); state.tab = tab
            state.showComposerForMention()
            XCTAssertEqual(state.tab, .chat)
        }

        var minion = MatePanelState(); minion.tab = .minion; minion.matesOpen = true
        minion.showComposerForMention()
        XCTAssertEqual(minion.tab, .minion, "The Minion tab has its own composer")
        XCTAssertTrue(minion.matesOpen, "The Chat tab's Captains view is left as it was")
    }

    func testPanelIsSlidingInOnlyRightAfterItOpens() async throws {
        let store = makeStore()
        let board = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        XCTAssertFalse(store.matePanelIsSlidingIn(board.id), "A closed panel isn't sliding")
        store.openMatePanel(for: board.id, tab: .chat)
        XCTAssertTrue(store.matePanelIsSlidingIn(board.id), "The board holds its width while the panel slides in")
        store.setMatePanelWidth(520, for: board.id)
        XCTAssertTrue(store.matePanelIsSlidingIn(board.id), "A width change isn't an open")
        try await Task.sleep(for: .seconds(AppStore.matePanelSlide + 0.1))
        XCTAssertFalse(store.matePanelIsSlidingIn(board.id), "Once it has landed the board narrows")
        store.matePanelOpen = false
        XCTAssertFalse(store.matePanelIsSlidingIn(board.id))
    }

    func testABoardsOwnOpenStateDoesNotDependOnTheSelectedBoard() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.selectedBoardID = one.id
        store.matePanelOpen = true
        var changed = false
        withObservationTracking { _ = store.matePanelIsOpen(for: one.id) } onChange: { changed = true }
        store.selectedBoardID = two.id
        XCTAssertFalse(changed, "switching boards must not invalidate a card's read of its own board's panel")
        XCTAssertTrue(store.matePanelIsOpen(for: one.id))
        XCTAssertFalse(store.matePanelIsOpen(for: two.id))
    }

    /// The board under the Shipping Yard isn't built, so this must say exactly when the Yard covers it.
    func testTheShippingYardCoversABoardOnlyInFullViewWithAMate() {
        let store = makeStore()
        var b = store.addBoard(Board(name: "Yard", columns: Board.personalColumns()))
        store.updateMatePanel(for: b.id) { $0.fullView = true }
        XCTAssertFalse(store.showsShippingYard(b), "no captain: the board shows")
        b.mate = MateLink(threadID: "captain")
        store.updateBoard(b)
        XCTAssertTrue(store.showsShippingYard(b))
        store.updateMatePanel(for: b.id) { $0.fullView = false }
        XCTAssertFalse(store.showsShippingYard(b), "back to the board")
    }
}
