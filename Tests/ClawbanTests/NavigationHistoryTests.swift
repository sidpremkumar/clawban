import XCTest
@testable import Clawban

final class NavigationHistoryTests: XCTestCase {
    private let a = NavLocation(boardID: UUID(), cardID: nil)
    private let b = NavLocation(boardID: UUID(), cardID: nil)
    private let c = NavLocation(boardID: UUID(), cardID: nil)
    private let any: (NavLocation) -> NavLocation? = { $0 }

    func testBackAndForwardWalkTheVisitedPlaces() {
        var s = NavStack()
        s.visit(a); s.visit(b); s.visit(c)
        XCTAssertEqual(s.back(resolve: any), b)
        XCTAssertEqual(s.back(resolve: any), a)
        XCTAssertNil(s.back(resolve: any))
        XCTAssertEqual(s.forward(resolve: any), b)
        XCTAssertEqual(s.forward(resolve: any), c)
        XCTAssertNil(s.forward(resolve: any))
    }

    func testVisitingTheCurrentPlaceAddsNothing() {
        var s = NavStack()
        s.visit(a); s.visit(a)
        XCTAssertFalse(s.canGoBack)
        // What a back lands on is recorded again by the view; that must not truncate the forward list.
        s.visit(b); s.visit(c)
        _ = s.back(resolve: any)
        s.visit(b)
        XCTAssertTrue(s.canGoForward)
    }

    func testVisitingAfterBackDropsForwardList() {
        var s = NavStack()
        s.visit(a); s.visit(b)
        _ = s.back(resolve: any)
        s.visit(c)
        XCTAssertFalse(s.canGoForward)
        XCTAssertEqual(s.back(resolve: any), a)
    }

    func testBackSkipsGonePlaces() {
        var s = NavStack()
        s.visit(a); s.visit(b); s.visit(c)
        XCTAssertEqual(s.back(resolve: { $0 == b ? nil : $0 }), a)
        XCTAssertEqual(s.forward(resolve: any), b)  // resolve is asked afresh each time
    }

    func testBackStaysPutWhenEverythingBehindIsGone() {
        var s = NavStack()
        s.visit(a); s.visit(b)
        XCTAssertNil(s.back(resolve: { _ in nil }))
        XCTAssertEqual(s.current, b)
    }

    func testBackSkipsPlacesThatResolveToWhereYouAre() {
        var s = NavStack()
        let withCard = NavLocation(boardID: b.boardID, cardID: UUID())
        s.visit(a); s.visit(withCard); s.visit(b)
        // The card is gone, so the card place is the same as the board alone, where we are.
        let dropCard: (NavLocation) -> NavLocation? = { NavLocation(boardID: $0.boardID, cardID: nil) }
        XCTAssertEqual(s.back(resolve: dropCard), a)
    }

    func testKeepsOnlyTheMostRecentPlaces() {
        var s = NavStack()
        for _ in 0..<(NavStack.limit + 20) { s.visit(NavLocation(boardID: UUID(), cardID: nil)) }
        XCTAssertEqual(s.entries.count, NavStack.limit)
        XCTAssertFalse(s.canGoForward)
    }

    // MARK: - The captain view

    @MainActor private func makeStore() -> AppStore {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("nav-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return AppStore(fileURL: dir.appendingPathComponent("store.json"), panelDefaults: UserDefaults(suiteName: "nav-\(UUID().uuidString)"))
    }

    func testSwitchingTheMateChatIsAPlaceToGoBackTo() {
        var s = NavStack()
        let board = UUID(), mission = UUID()
        s.visit(NavLocation(boardID: board, cardID: nil, mate: MateSpot()))
        s.visit(NavLocation(boardID: board, cardID: nil, mate: MateSpot(missionID: mission)))
        XCTAssertTrue(s.canGoBack)
        XCTAssertEqual(s.back { $0 }?.mate, MateSpot())
    }

    @MainActor func testGoingBackRestoresTheMissionAndOpensTheChat() {
        let store = makeStore()
        let board = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        store.selectedBoardID = board.id
        let spot = MateSpot(matesOpen: true)
        NavigationHistory.show(spot, boardID: board.id, in: store)
        XCTAssertTrue(store.matePanel(for: board.id).matesOpen)
        XCTAssertTrue(store.matePanelOpen, "A chat that wasn't on show is opened")
        store.matePanelOpen = false
        NavigationHistory.show(spot, boardID: board.id, in: store)
        XCTAssertFalse(store.matePanelOpen, "The same chat leaves a closed panel closed")
        NavigationHistory.show(MateSpot(fullView: true), boardID: board.id, in: store)
        XCTAssertTrue(store.matePanel(for: board.id).fullView)
        XCTAssertFalse(store.matePanel(for: board.id).matesOpen)
    }

    @MainActor func testAMissionThatIsGoneResolvesToTheBoardChat() {
        let store = makeStore()
        let board = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let place = NavLocation(boardID: board.id, cardID: nil, mate: MateSpot(missionID: UUID(), agentCardID: UUID(), fullView: true))
        let resolved = NavigationHistory.resolve(place, in: store)
        XCTAssertEqual(resolved?.mate, MateSpot(), "No mission, no agent; no captain, so no Shipping Yard")
    }

    @MainActor func testBackFromShippingYardToAnotherBoardsKanbanClosesShippingYard() {
        let store = makeStore()
        var one = Board(name: "One", columns: Board.personalColumns())
        one.mate = MateLink(threadID: "cap-1")
        let b1 = store.addBoard(one)
        var two = Board(name: "Two", columns: Board.personalColumns())
        two.mate = MateLink(threadID: "cap-2")
        let b2 = store.addBoard(two)

        let history = NavigationHistory()
        store.selectedBoardID = b1.id
        history.record(NavLocation(boardID: b1.id, cardID: nil, mate: MateSpot(fullView: false)))
        store.selectedBoardID = b2.id
        store.updateMatePanel(for: b2.id) { $0.fullView = true }
        history.record(NavLocation(boardID: b2.id, cardID: nil, mate: MateSpot(fullView: true)))

        history.goBack(in: store)
        XCTAssertEqual(store.selectedBoardID, b1.id)
        XCTAssertFalse(store.matePanel(for: b1.id).fullView, "restores board one's kanban view")
        XCTAssertFalse(store.matePanel(for: b2.id).fullView, "does not leave board two's Shipping Yard open")

        history.goForward(in: store)
        XCTAssertEqual(store.selectedBoardID, b2.id)
        XCTAssertTrue(store.matePanel(for: b2.id).fullView, "forward restores board two's Shipping Yard")
        XCTAssertFalse(store.matePanel(for: b1.id).fullView)
    }
}

