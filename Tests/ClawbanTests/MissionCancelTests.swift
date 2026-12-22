import XCTest
@testable import Clawban

/// Cancel mission… (docs/missions.md, "Cancelling a mission"): the user closes an open mission in any phase past
/// Proposed, its cards leave it, and only cards nothing was started on may be deleted.
@MainActor
final class MissionCancelTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-cancel-\(UUID())/store.json")
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    @MainActor private struct Fixture {
        let store: AppStore, board: UUID, mission: UUID
        /// unstarted, withAgent, withPR, handsOff, done
        let cards: [String: UUID]
        var current: Mission { store.board(board)!.allMissions.first { $0.id == mission }! }
        func card(_ name: String) -> Card? { store.card(cards[name]!) }
    }

    /// A mission in `phase` with five cards: one unstarted, and one each that cancelling must never delete.
    private func fixture(_ phase: MissionPhase, frozen: Bool = false) -> Fixture {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Trailhead", columns: Board.personalColumns()))
        let board = store.board(b.id)!
        let todo = board.column(for: .todo)!.id, done = board.column(for: .done)!.id
        var ids: [String: UUID] = [:]
        for name in ["unstarted", "withAgent", "withPR", "handsOff", "done"] {
            ids[name] = store.addCard(title: name, boardID: b.id, columnID: name == "done" ? done : todo)!.id
        }
        var m = Mission(title: "Offline", goal: "Saved trails work offline")
        m.phase = phase
        m.questions = [MissionQuestion(question: "Which edit wins?")]
        m.stages = ids.values.sorted { $0.uuidString < $1.uuidString }.map { MissionStage(title: "S", brief: "b", cardID: $0) }
        if frozen {
            m.originalPlanDigest = "abc"
            m.effectivePlanDigest = "abc"
            m.frozenAt = .now
            m.amendments = [MissionAmendment(seq: 1, reason: "r", affectedStages: ["S1"], summary: "s")]
        }
        let other = Mission(title: "Other", goal: "g", phase: .build)
        store.updateMissions(boardID: b.id) { $0 = [m, other] }
        for id in ids.values {
            var c = store.card(id)!
            c.missionID = m.id
            if id == ids["handsOff"] { c.mateHandsOff = true }
            store.updateCard(c)
        }
        store.setAgent(CardAgent(threadID: "t-1", status: .running), for: ids["withAgent"]!)
        store.setAgent(CardAgent(threadID: "t-2", status: .completed,
                                 pullRequests: [PullRequestRef(number: 7, url: "https://github.com/demo/trailhead/pull/7", state: "open")]),
                       for: ids["withPR"]!)
        return Fixture(store: store, board: b.id, mission: m.id, cards: ids)
    }

    // MARK: Which cards are unstarted

    func testOnlyCardsNothingWasStartedOnAreUnstarted() {
        let t = fixture(.build)
        let board = t.store.board(t.board)!
        XCTAssertTrue(Missions.isUnstarted(t.card("unstarted")!, board: board))
        for name in ["withAgent", "withPR", "handsOff", "done"] {
            XCTAssertFalse(Missions.isUnstarted(t.card(name)!, board: board), name)
        }
        var past = t.card("unstarted")!
        past.pastThreadIDs = ["old-thread"]
        XCTAssertFalse(Missions.isUnstarted(past, board: board), "An agent was attached before")
        var labelled = t.card("unstarted")!
        labelled.labelledPRs = ["https://github.com/demo/trailhead/pull/1"]
        XCTAssertFalse(Missions.isUnstarted(labelled, board: board), "It had a PR")
    }

    func testThePreviewCountsRunningAgentsAndOpenPRs() {
        let t = fixture(.build)
        let p = Missions.cancelPreview(t.current, cards: t.store.cards(in: t.board), board: t.store.board(t.board)!)
        XCTAssertEqual(p.cardIDs.count, 5)
        XCTAssertEqual(p.unstartedIDs, [t.cards["unstarted"]!])
        XCTAssertEqual(p.runningTitles, ["withAgent"])
        XCTAssertEqual(p.openPRs, 1)
    }

    func testThePreviewUsesTheAgentAndPRPredicates() {
        let t = fixture(.build)
        var background = CardAgent(threadID: "t-3", status: .completed)
        background.backgroundWork = "Watching PR #9"
        t.store.setAgent(background, for: t.cards["handsOff"]!)
        t.store.setAgent(CardAgent(threadID: "t-2", status: .completed, pullRequests: [
            PullRequestRef(number: 7, url: "https://github.com/demo/trailhead/pull/7", state: "MERGED"),
            PullRequestRef(number: 8, url: "https://github.com/demo/trailhead/pull/8", state: "CLOSED"),
            PullRequestRef(number: 9, url: "https://github.com/demo/trailhead/pull/9", state: "OPEN"),
        ]), for: t.cards["withPR"]!)
        var settled = CardAgent(threadID: "t-1", status: .running)
        settled.settled = true
        t.store.setAgent(settled, for: t.cards["withAgent"]!)
        let p = Missions.cancelPreview(t.current, cards: t.store.cards(in: t.board), board: t.store.board(t.board)!)
        XCTAssertEqual(p.runningTitles, ["handsOff"], "Working in the background counts; a settled thread doesn't")
        XCTAssertEqual(p.openPRs, 1, "Uppercase MERGED and CLOSED aren't open")
    }

    // MARK: Cancelling

    func testCancelWorksInEveryOpenPhasePastProposed() {
        for phase in [MissionPhase.planning, .approve, .build, .checks] {
            let t = fixture(phase)
            let out = t.store.cancelMission(t.mission, boardID: t.board, deleteUnstartedCards: false)
            XCTAssertEqual(out?.phase, .cancelled, phase.label)
            XCTAssertFalse(t.current.isOpen, phase.label)
            XCTAssertFalse(t.current.isWaitingOnUser, phase.label)
        }
    }

    func testCancelIsRefusedOnceTheMissionHasEnded() {
        for phase in [MissionPhase.done, .cancelled] {
            let t = fixture(phase)
            XCTAssertNil(t.store.cancelMission(t.mission, boardID: t.board, deleteUnstartedCards: true), phase.label)
            XCTAssertEqual(t.current.phase, phase)
            XCTAssertEqual(t.store.cards(in: t.board).filter { $0.missionID == t.mission }.count, 5, "Untouched")
        }
        let t = fixture(.build)
        XCTAssertNil(t.store.cancelMission(UUID(), boardID: t.board, deleteUnstartedCards: true), "No such mission")
    }

    func testCancelReleasesFrozenStageCardsAndClearsWhatWaitsOnTheUser() {
        let t = fixture(.build, frozen: true)
        XCTAssertFalse(t.current.pendingAmendments.isEmpty)
        XCTAssertNotNil(t.store.cancelMission(t.mission, boardID: t.board, deleteUnstartedCards: false))
        let m = t.current
        XCTAssertTrue(m.questions.isEmpty)
        XCTAssertTrue(m.pendingAmendments.isEmpty)
        XCTAssertEqual(m.allAmendments.map(\.status), [.rejected])
        XCTAssertTrue(m.stages.allSatisfy { $0.cardID == nil }, "A cancelled mission holds no cards")
        XCTAssertFalse(m.isWaitingOnUser)
        let cards = t.store.cards(in: t.board)
        XCTAssertEqual(cards.count, 5, "Nothing deleted with the toggle off")
        XCTAssertTrue(cards.allSatisfy { $0.missionID == nil })
        XCTAssertEqual(t.store.board(t.board)!.allMissions.first { $0.title == "Other" }?.phase, .build, "Other missions untouched")
    }

    func testDeletingUnstartedCardsKeepsEveryStartedCard() {
        let t = fixture(.build)
        XCTAssertNotNil(t.store.cancelMission(t.mission, boardID: t.board, deleteUnstartedCards: true))
        XCTAssertNil(t.card("unstarted"))
        for name in ["withAgent", "withPR", "handsOff", "done"] {
            let c = t.card(name)
            XCTAssertNotNil(c, name)
            XCTAssertNil(c?.missionID, name)
        }
        XCTAssertEqual(t.card("withAgent")?.agent?.status, .running, "Agents keep running")
        XCTAssertEqual(t.card("withPR")?.agent?.pullRequests.first?.state, "open", "PRs stay open")
    }

    func testCancelClearsTheBoardFilterShowingTheMission() {
        let t = fixture(.build)
        t.store.updateMatePanel(for: t.board) { $0.filterMissionID = t.mission }
        t.store.cancelMission(t.mission, boardID: t.board, deleteUnstartedCards: false)
        XCTAssertNil(t.store.matePanel(for: t.board).filterMissionID)
    }

    func testTheProposedPathIsStillNotNow() {
        let m = Mission(title: "Offline", goal: "g")
        XCTAssertEqual(Missions.declinedMessage(m),
                       "[Clawban] The user said not now to mission \"Offline\". Drop it; don't propose it again unless they ask.")
    }

    // MARK: Message

    func testTheCancelledMessageTellsTheMateToStopAndNamesRunningAgents() {
        var m = Mission(title: "Port to Rune", goal: "g")
        m.phase = .build
        let msg = Missions.cancelledMessage(m, deletedCards: 12, keptCards: ["S2 parser", "S5 views"])
        XCTAssertTrue(msg.hasPrefix("[Clawban] The user cancelled mission \"Port to Rune\""), msg)
        XCTAssertTrue(msg.contains("start no more agents"), msg)
        XCTAssertTrue(msg.contains("don't propose it again unless they ask"), msg)
        XCTAssertTrue(msg.contains("12 unstarted cards were deleted"), msg)
        XCTAssertTrue(msg.contains("\"S2 parser\", \"S5 views\""), msg)

        let quiet = Missions.cancelledMessage(m, deletedCards: 0, keptCards: [])
        XCTAssertFalse(quiet.contains("deleted"), quiet)
        XCTAssertFalse(quiet.contains("running agent"), quiet)
    }
}
