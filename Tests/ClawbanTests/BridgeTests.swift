import AppKit
import SwiftUI
import XCTest
@testable import Clawban

/// The Bridge: everything waiting on the user, from every board, in the order to work it.
final class BridgeTests: XCTestCase {
    private let t0 = Date(timeIntervalSince1970: 1_000_000)

    private func board(_ name: String = "B") -> Board {
        var board = Board(name: name, columns: Board.projectColumns())
        board.mate = MateLink(threadID: "mate-\(name)")
        // The captain doesn't hear this board's events, so a finished card is the person's.
        board.notifyMate = false
        return board
    }

    private func card(_ title: String, on board: Board, _ agent: CardAgent) throws -> Card {
        var c = Card(boardID: board.id, columnID: try XCTUnwrap(board.column(for: .inProgress)).id, title: title)
        c.agent = agent
        return c
    }

    private func finished(_ title: String, on board: Board, at offset: TimeInterval) throws -> Card {
        try card(title, on: board, CardAgent(threadID: title, status: .completed, lastFinishedAt: t0 + offset))
    }

    private func asking(_ title: String, on board: Board, at offset: TimeInterval) throws -> Card {
        var agent = CardAgent(threadID: title, status: .waiting)
        agent.waitingRequest = "Run `rm -rf build`?"
        agent.waitingKind = .approval
        agent.updatedAt = t0 + offset
        return try card(title, on: board, agent)
    }

    private func kinds(_ items: [Bridge.Item]) -> [String] {
        items.map {
            switch $0.kind {
            case .agentRequest(let w): "agent:\(w.cardTitle)"
            case .missionQuestion(let a): "question:\(a.question.question)"
            case .missionContinue(let a): "continue:\(a.mission.title)"
            case .inbox(let i): "inbox:\(i.summary)"
            case .card(_, let title, _, _): "card:\(title)"
            }
        }
    }

    func testBlockingComesBeforeReviewAndAStoppedAgentBeforeAMissionBeforeTheMinion() throws {
        var b = board()
        let done = try finished("Done", on: b, at: -900)
        let failed = try card("Failed", on: b, CardAgent(threadID: "f", status: .failed))
        let ask = try asking("Asking", on: b, at: 50)
        var mission = Mission(title: "M", goal: "g")
        mission.phase = .planning
        mission.questions = [MissionQuestion(question: "Which token lifetime?", askedAt: t0 + 10)]
        b.missions = [mission]
        b.inbox = [
            InboxItem(kind: .decision, summary: "Pick a region", detail: "", createdAt: t0),
            InboxItem(kind: .fyi, summary: "Deployed", detail: "", createdAt: t0),
        ]

        let items = Bridge.ordered(Bridge.items(on: b, needing: [done, failed, ask], missionCards: [], now: t0 + 3600))
        XCTAssertEqual(kinds(items), ["agent:Asking", "question:Which token lifetime?", "inbox:Pick a region",
                                      "card:Failed", "card:Done"], "FYIs stay on the board")
        XCTAssertEqual(items.map(\.tier), [.blocking, .blocking, .blocking, .review, .review])
        XCTAssertEqual(Bridge.countsText(items), "3 blocking work · 2 to review")
        XCTAssertNil(Bridge.countsText([]))
    }

    func testTheLongestWaitComesFirstAcrossBoards() throws {
        let one = board("One"), two = board("Two")
        let recent = try finished("Recent", on: one, at: 0)
        let old = try finished("Old", on: two, at: -5000)
        let middle = try finished("Middle", on: one, at: -100)
        let all = Bridge.items(on: one, needing: [recent, middle], missionCards: [], now: t0)
            + Bridge.items(on: two, needing: [old], missionCards: [], now: t0)
        let ordered = Bridge.ordered(all)
        XCTAssertEqual(kinds(ordered), ["card:Old", "card:Middle", "card:Recent"])

        // By board: boards in the order of their most pressing item, each keeping the overall order.
        let groups = Bridge.byBoard(ordered)
        XCTAssertEqual(groups.map(\.boardName), ["Two", "One"])
        XCTAssertEqual(groups.map { kinds($0.items) }, [["card:Old"], ["card:Middle", "card:Recent"]])
    }

    func testAnItemWaitsForTheCaptainsReviewAsOnTheBoard() throws {
        var b = board()
        b.minion = MateLink(threadID: "minion-1")
        var item = InboxItem(kind: .decision, summary: "Pick", detail: "", createdAt: t0)
        b.inbox = [item]
        XCTAssertTrue(Bridge.items(on: b, needing: [], missionCards: []).isEmpty, "The captain hasn't reviewed it")

        item.reviewedAt = t0 + 60
        b.inbox = [item]
        XCTAssertEqual(kinds(Bridge.items(on: b, needing: [], missionCards: [])), ["inbox:Pick"])
        XCTAssertEqual(Bridge.items(on: b, needing: [], missionCards: []).count, b.inboxNeedsUserCount)

        item.discussedAt = t0 + 90
        b.inbox = [item]
        XCTAssertTrue(Bridge.items(on: b, needing: [], missionCards: []).isEmpty, "Held by the captain")
    }

    func testTheCaptainsAskStandsInForItsFinishedCard() throws {
        var b = board()
        let done = try finished("Done", on: b, at: 0)
        b.inbox = [InboxItem(kind: .action, summary: "Run terraform apply", detail: "", cardID: done.id, createdAt: t0 + 5)]
        let items = Bridge.items(on: b, needing: [done], missionCards: [], now: t0 + 60)
        XCTAssertEqual(kinds(items), ["inbox:Run terraform apply"], "One row: the ask, which can be answered in place")
        XCTAssertEqual(items.first?.cardID, done.id)

        // The same for a failure the minion raised (a paused loop): still one row.
        var failed = done
        failed.agent = CardAgent(threadID: "f", status: .failed)
        XCTAssertEqual(kinds(Bridge.items(on: b, needing: [failed], missionCards: [], now: t0 + 60)),
                       ["inbox:Run terraform apply"])
        // With no ask about it, the failure has its own row.
        b.inbox = []
        XCTAssertEqual(kinds(Bridge.items(on: b, needing: [failed], missionCards: [], now: t0 + 60)), ["card:Done"])
    }

    func testACompletedBoardHasNothingOnTheBridge() throws {
        var b = board()
        let done = try finished("Done", on: b, at: 0)
        b.inbox = [InboxItem(kind: .decision, summary: "Pick", detail: "", createdAt: t0)]
        XCTAssertEqual(Bridge.items(on: b, needing: [done], missionCards: []).count, 2)
        b.completedAt = t0
        XCTAssertTrue(Bridge.items(on: b, needing: [done], missionCards: []).isEmpty)
    }

    func testSteppingThroughTheListStopsAtTheEnds() throws {
        let b = board()
        let cards = try [finished("A", on: b, at: -30), finished("B", on: b, at: -20), finished("C", on: b, at: -10)]
        let items = Bridge.ordered(Bridge.items(on: b, needing: cards, missionCards: [], now: t0))
        let ids = items.map(\.id)
        XCTAssertEqual(Set(ids).count, 3, "Each row has its own id")
        XCTAssertEqual(Bridge.step(from: nil, in: items, forward: true), ids[0])
        XCTAssertEqual(Bridge.step(from: nil, in: items, forward: false), ids[2])
        XCTAssertEqual(Bridge.step(from: ids[0], in: items, forward: true), ids[1])
        XCTAssertEqual(Bridge.step(from: ids[2], in: items, forward: true), ids[2])
        XCTAssertEqual(Bridge.step(from: ids[0], in: items, forward: false), ids[0])
        XCTAssertEqual(Bridge.step(from: "gone", in: items, forward: true), ids[0], "A row that went away starts over")
        XCTAssertNil(Bridge.step(from: nil, in: [], forward: true))
    }

    // MARK: In the store

    @MainActor private func makeStore() -> AppStore {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("bridge-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return AppStore(fileURL: dir.appendingPathComponent("store.json"),
                        panelDefaults: UserDefaults(suiteName: "bridge-\(UUID().uuidString)"))
    }

    @MainActor func testTheStoresListCoversEveryOpenBoard() throws {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.projectColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.projectColumns()))
        let c1 = try XCTUnwrap(store.addCard(title: "Failed", boardID: one.id,
                                             columnID: try XCTUnwrap(one.column(for: .inProgress)).id))
        store.setAgent(CardAgent(threadID: "t-1", status: .failed), for: c1.id)
        let c2 = try XCTUnwrap(store.addCard(title: "Asking", boardID: two.id,
                                             columnID: try XCTUnwrap(two.column(for: .inProgress)).id))
        var asking = CardAgent(threadID: "t-2", status: .waiting)
        asking.waitingRequest = "Which database?"
        asking.waitingKind = .question
        store.setAgent(asking, for: c2.id)

        let items = Bridge.items(in: store)
        XCTAssertEqual(kinds(items), ["agent:Asking", "card:Failed"])
        XCTAssertEqual(items.map(\.boardName), ["Two", "One"])
        XCTAssertEqual(items.count, store.needingUserIDs.count)
    }

    @MainActor func testGoingToABoardOrCardLeavesTheBridge() throws {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        let card = try XCTUnwrap(store.addCard(title: "C", boardID: two.id, columnID: two.columns[0].id))
        XCTAssertEqual(store.selectedBoardID, two.id)

        store.showingBridge = true
        store.selectedBoardID = one.id
        XCTAssertFalse(store.showingBridge, "Another board")

        store.showingBridge = true
        store.selectBoardFromClick(one.id)
        XCTAssertFalse(store.showingBridge, "A click on the board that was under the Bridge")
        XCTAssertEqual(store.selectedBoardID, one.id)

        store.showingBridge = true
        store.selectedCardID = nil
        XCTAssertTrue(store.showingBridge, "Closing a card panel doesn't leave it")
        store.selectedBoardID = two.id
        store.showingBridge = true
        store.selectedCardID = card.id
        XCTAssertFalse(store.showingBridge, "A card")
    }

    @MainActor func testBackReturnsToTheBridge() {
        let store = makeStore()
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        let history = NavigationHistory()

        store.selectedBoardID = one.id
        history.record(NavLocation(boardID: one.id, cardID: nil))
        store.showingBridge = true
        history.record(NavLocation(boardID: one.id, cardID: nil, bridge: true))
        // A row on the Bridge goes down to board two.
        store.selectedBoardID = two.id
        history.record(NavLocation(boardID: two.id, cardID: nil))
        XCTAssertFalse(store.showingBridge)

        history.goBack(in: store)
        XCTAssertTrue(store.showingBridge, "Back from where a row led is the Bridge again")
        XCTAssertEqual(store.selectedBoardID, one.id)

        history.goBack(in: store)
        XCTAssertFalse(store.showingBridge)
        XCTAssertEqual(store.selectedBoardID, one.id)

        history.goForward(in: store)
        XCTAssertTrue(store.showingBridge)

        // The board under it is deleted: the Bridge is still somewhere to go back to.
        store.deleteBoard(one.id)
        let place = NavigationHistory.resolve(NavLocation(boardID: one.id, cardID: nil, bridge: true), in: store)
        XCTAssertEqual(place, NavLocation(boardID: nil, cardID: nil, bridge: true))
    }

    // MARK: 2-Pane Linear Inbox layout & selection

    @MainActor func testTwoPaneLayoutThresholdAt720pt() {
        XCTAssertEqual(BridgeView.twoPaneThreshold, 720)
        XCTAssertTrue(BridgeView.usesTwoPane(width: 1000))
        XCTAssertTrue(BridgeView.usesTwoPane(width: 720))
        XCTAssertFalse(BridgeView.usesTwoPane(width: 719.5))
        XCTAssertFalse(BridgeView.usesTwoPane(width: 660))
        XCTAssertFalse(BridgeView.usesTwoPane(width: 400))
    }

    @MainActor func testSelectionInitializesToFirstAndAutoAdvancesOnResolution() throws {
        let b = board()
        let cards = try [finished("A", on: b, at: -30), finished("B", on: b, at: -20), finished("C", on: b, at: -10)]
        let items = Bridge.ordered(Bridge.items(on: b, needing: cards, missionCards: [], now: t0))
        let ids = items.map(\.id)

        // Empty list always resolves to nil.
        XCTAssertNil(BridgeView.resolvedSelection(current: nil, previousOrder: [], currentItems: []))
        XCTAssertNil(BridgeView.resolvedSelection(current: ids[0], previousOrder: ids, currentItems: []))

        // Initial nil selection defaults to first item.
        XCTAssertEqual(BridgeView.resolvedSelection(current: nil, previousOrder: [], currentItems: items), ids[0])

        // Existing selection stays selected while still present.
        XCTAssertEqual(BridgeView.resolvedSelection(current: ids[1], previousOrder: ids, currentItems: items), ids[1])

        // Resolving middle item B advances to next remaining item C.
        let withoutB = [items[0], items[2]]
        XCTAssertEqual(BridgeView.resolvedSelection(current: ids[1], previousOrder: ids, currentItems: withoutB), ids[2])

        // Resolving first item A advances to B.
        let withoutA = [items[1], items[2]]
        XCTAssertEqual(BridgeView.resolvedSelection(current: ids[0], previousOrder: ids, currentItems: withoutA), ids[1])

        // Resolving last item C falls back cleanly to previous neighbor B.
        let withoutC = [items[0], items[1]]
        XCTAssertEqual(BridgeView.resolvedSelection(current: ids[2], previousOrder: ids, currentItems: withoutC), ids[1])
    }

    @MainActor func testDisplayOrderRespectsPriorityAndBoardGrouping() throws {
        let one = board("One"), two = board("Two")
        let recent = try finished("Recent", on: one, at: 0)
        let old = try finished("Old", on: two, at: -5000)
        let middle = try finished("Middle", on: one, at: -100)
        let ordered = Bridge.ordered(
            Bridge.items(on: one, needing: [recent, middle], missionCards: [], now: t0)
                + Bridge.items(on: two, needing: [old], missionCards: [], now: t0)
        )
        XCTAssertEqual(
            BridgeView.displayOrder(ordered, groupByBoard: false).map(\.id),
            ordered.map(\.id)
        )
        XCTAssertEqual(
            BridgeView.displayOrder(ordered, groupByBoard: true).map(\.id),
            Bridge.byBoard(ordered).flatMap(\.items).map(\.id)
        )
    }

    @MainActor func testBridgePublicInitSignaturesAndLayoutSmoke() throws {
        let store = makeStore()
        let agents = AgentMonitor(store: store)
        let b = store.addBoard(Board(name: "Alpha", columns: Board.projectColumns()))
        let col = try XCTUnwrap(b.column(for: .inProgress)).id
        let c = try XCTUnwrap(store.addCard(title: "Fix flaky worker", boardID: b.id, columnID: col))
        var agent = CardAgent(threadID: "t-smoke", status: .failed)
        agent.failure = "Build timed out"
        agent.lastMessage = "Ran xcodebuild twice and hit timeout."
        store.setAgent(agent, for: c.id)

        for width in [CGFloat(1000), CGFloat(660)] {
            let root = UIZoomContainer {
                VStack(spacing: 0) {
                    BridgeSidebarRow()
                    BridgeView()
                }
                .environment(store)
                .environment(agents)
                .frame(width: width, height: 640)
            }
            let host = NSHostingView(rootView: root)
            host.layoutSubtreeIfNeeded()
            XCTAssertGreaterThan(host.fittingSize.width, 0)
            XCTAssertGreaterThan(host.fittingSize.height, 0)
        }
    }
}
