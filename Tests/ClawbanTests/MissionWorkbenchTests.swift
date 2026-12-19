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
        XCTAssertEqual(dispatcher.statusNote, "Sent D5 to captain")

        let approval = MissionCrate(tag: "Approve", summary: "3 stage cards created", kind: .approval)
        dispatcher.dispatch(approval, from: nil, reduceMotion: false)
        XCTAssertNil(dispatcher.flight)
        XCTAssertEqual(dispatcher.arrivals, 2)
        XCTAssertEqual(dispatcher.statusNote, "Plan approved · sent to captain")

        dispatcher.cancel()
        XCTAssertNil(dispatcher.statusNote)
        XCTAssertNil(dispatcher.flight)
    }
}
