import XCTest
@testable import Clawban

/// The tour reads the app's own definitions, so these fail when the app moves and the tour doesn't.
final class GettingStartedTests: XCTestCase {
    func testEveryStepHasATitleAndShortPlainLines() {
        for step in TourStep.allCases {
            XCTAssertFalse(step.title.isEmpty, "\(step)")
            XCTAssertFalse(step.lines.isEmpty, "\(step)")
            for line in step.lines {
                // "Dumb as in easy": no line longer than a breath.
                XCTAssertLessThanOrEqual(line.split(separator: " ").count, 28, "\(step): \(line)")
            }
        }
    }

    func testMissionStepNamesComeFromMissionPhase() {
        XCTAssertEqual(TourStep.missionSteps, MissionPhase.steps.map(\.label))
        let text = TourStep.mission.lines.joined(separator: " ")
        for label in MissionPhase.steps.map(\.label) { XCTAssertTrue(text.contains(label), label) }
        for phase in MissionPhase.allCases { XCTAssertFalse(TourStep.whatHappens(in: phase).isEmpty) }
    }

    func testEveryServiceIsCoveredOrLeftToSettings() {
        for kind in IntegrationStatus.Kind.allCases {
            if let step = TourStep.step(for: kind) { XCTAssertTrue(step.isSetup, "\(kind)") }
        }
        XCTAssertFalse(TourStep.agentNames.isEmpty)
        let text = TourStep.agents.lines.joined(separator: " ")
        for name in TourStep.agentNames { XCTAssertTrue(text.contains(name), name) }
    }

    func testOpensOnlyOnAFreshInstall() {
        func launch(seen: Bool = false, boards: Int = 0, demo: Bool = false, testing: Bool = false) -> GettingStarted.Launch {
            GettingStarted.launch(seen: seen, boardCount: boards, isDemo: demo, isTesting: testing)
        }
        XCTAssertEqual(launch(), .show)
        XCTAssertEqual(launch(seen: true), .nothing)
        XCTAssertEqual(launch(boards: 3), .markSeen)  // updating from an older build
        XCTAssertEqual(launch(demo: true), .nothing)
        XCTAssertEqual(launch(testing: true), .nothing)
    }
}
