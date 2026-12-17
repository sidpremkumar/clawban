import XCTest
@testable import Clawban

final class MissionWorkbenchTests: XCTestCase {
    func testParseOptionExtractsRecommendedAndSplitsLongDetail() {
        let raw = "Contract-only seam in v0: natural composite keys + watermark-fenced upsert metadata (Recommended)"
        let parsed = MissionClawPlan.parseOption(raw)
        XCTAssertTrue(parsed.recommended)
        XCTAssertEqual(parsed.title, "Contract-only seam in v0")
        XCTAssertEqual(parsed.detail, "natural composite keys + watermark-fenced upsert metadata")
    }

    func testParseOptionKeepsShortLabelsSingleLine() {
        let parsed = MissionClawPlan.parseOption("Ask on conflict [recommended]")
        XCTAssertTrue(parsed.recommended)
        XCTAssertEqual(parsed.title, "Ask on conflict")
        XCTAssertNil(parsed.detail)

        let plain = MissionClawPlan.parseOption("Last write wins")
        XCTAssertFalse(plain.recommended)
        XCTAssertEqual(plain.title, "Last write wins")
        XCTAssertNil(plain.detail)
    }

    func testCrateSummaryTruncatesAndCleansRecommendedSuffix() {
        let short = MissionClawPlan.summary(from: "Contract-only seam (Recommended)")
        XCTAssertEqual(short, "Contract-only seam")

        let long = MissionClawPlan.summary(from: "A very long custom answer that needs to stay compact on the flying crate", maxLength: 24)
        XCTAssertLessThanOrEqual(long.count, 24)
        XCTAssertTrue(long.hasSuffix("…"))
    }

    func testClawTrajectoryMathIsSymmetricAndBounded() {
        XCTAssertEqual(MissionClawPlan.tilt(dx: 0), 0)
        XCTAssertEqual(MissionClawPlan.tilt(dx: 8), 0)
        let right = MissionClawPlan.tilt(dx: 220)
        XCTAssertGreaterThan(right, 0)
        XCTAssertEqual(MissionClawPlan.tilt(dx: -220), -right, accuracy: 0.001)
        XCTAssertEqual(MissionClawPlan.tilt(dx: 5000), 10)
        XCTAssertEqual(MissionClawPlan.tilt(dx: -5000), -10)

        XCTAssertGreaterThanOrEqual(MissionClawPlan.carryY(from: 40, to: 30), 54)
        XCTAssertLessThan(MissionClawPlan.carryY(from: 400, to: 180), 180)
        XCTAssertLessThanOrEqual(MissionClawPlan.duration(distance: 9000), 0.50)
        XCTAssertGreaterThanOrEqual(MissionClawPlan.duration(distance: 0), 0.18)
    }

    @MainActor
    func testDispatcherDeliversImmediatelyUnderReduceMotion() {
        let dispatcher = MissionClawDispatcher()
        dispatcher.mateBayCenter = CGPoint(x: 500, y: 24)
        let crate = MissionCrate(tag: "D5", summary: "Contract-only seam", kind: .decision)

        dispatcher.dispatch(crate, from: CGPoint(x: 680, y: 300), reduceMotion: true)
        XCTAssertNil(dispatcher.flight)
        XCTAssertEqual(dispatcher.arrivals, 1)
        XCTAssertEqual(dispatcher.statusNote, "Sent D5 to mate")

        let approval = MissionCrate(tag: "Approve", summary: "3 stage cards created", kind: .approval)
        dispatcher.dispatch(approval, from: nil, reduceMotion: false)
        XCTAssertNil(dispatcher.flight)
        XCTAssertEqual(dispatcher.arrivals, 2)
        XCTAssertEqual(dispatcher.statusNote, "Plan approved · sent to mate")

        dispatcher.cancel()
        XCTAssertNil(dispatcher.statusNote)
        XCTAssertNil(dispatcher.flight)
    }

    @MainActor
    func testApproveDropsStageCardsImmediatelyWhenDockedAndOnReturnWhenInFullView() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("workbench-approve-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        let board = store.addBoard(Board(name: "Work", columns: Board.projectColumns()))
        var moves: [CardRelocation] = []
        store.cardMoveObservers[board.id] = { moves += $0 }

        // 1. Docked approve: stage cards drop onto the board via claw immediately.
        var m1 = Mission(title: "M1", goal: "Ship stages")
        m1.phase = .approve
        m1.stages = [MissionStage(title: "S1", brief: "b1"), MissionStage(title: "S2", brief: "b2")]
        store.updateMissions(boardID: board.id) { $0.append(m1) }

        let approved1 = try XCTUnwrap(store.approveMission(m1.id, boardID: board.id))
        XCTAssertEqual(moves.map(\.new.id), approved1.cards.map(\.id))
        XCTAssertTrue(moves.allSatisfy { $0.old.boardID != board.id && $0.new.boardID == board.id },
                      "Off-board ghost source tells CardFlights to drop from above the board")

        // 2. Full-view approve: queued while Workbench covers the board, flushed once on return.
        moves.removeAll()
        store.updateMatePanel(for: board.id) { $0.fullView = true }
        var m2 = Mission(title: "M2", goal: "Ship more stages")
        m2.phase = .approve
        m2.stages = [MissionStage(title: "S1", brief: "b1"), MissionStage(title: "S2", brief: "b2"), MissionStage(title: "S3", brief: "b3")]
        store.updateMissions(boardID: board.id) { $0.append(m2) }

        let approved2 = try XCTUnwrap(store.approveMission(m2.id, boardID: board.id))
        XCTAssertTrue(moves.isEmpty, "Hidden board waits until the user returns from full view")

        let flushed = store.flushPendingMissionBoardDrops(for: board.id)
        XCTAssertEqual(flushed.map(\.new.id), approved2.cards.map(\.id))
        XCTAssertEqual(moves.map(\.new.id), approved2.cards.map(\.id))
        XCTAssertTrue(store.flushPendingMissionBoardDrops(for: board.id).isEmpty, "Flushes once")

        // 3. Expired pending drops stay silent.
        let now = Date.now
        store.deliverMissionBoardDrops(approved2.cards, boardID: board.id, now: now, ttl: 5)
        XCTAssertTrue(store.flushPendingMissionBoardDrops(for: board.id, now: now.addingTimeInterval(10)).isEmpty)
    }
}
