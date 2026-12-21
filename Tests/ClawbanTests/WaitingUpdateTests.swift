import XCTest
@testable import Clawban

final class WaitingUpdateTests: XCTestCase {
    func testAWaitingUpdateHoldsWhileSomeoneIsUsingTheMac() {
        XCTAssertFalse(WaitingUpdate.shouldInstall(idleFor: 0))
        XCTAssertFalse(WaitingUpdate.shouldInstall(idleFor: WaitingUpdate.idleLimit - 1))
    }

    func testAWaitingUpdateInstallsOnceTheMacIsIdle() {
        XCTAssertTrue(WaitingUpdate.shouldInstall(idleFor: WaitingUpdate.idleLimit))
        XCTAssertTrue(WaitingUpdate.shouldInstall(idleFor: 6 * 60 * 60))
    }

    func testIdleTimeIsReadFromTheSystem() {
        XCTAssertGreaterThanOrEqual(WaitingUpdate.systemIdleSeconds(), 0)
    }

    func testWaitingUpdateNeverTriggersBackgroundCheckWhileActive() {
        // Staged update waiting on quit: Sparkle keeps sessionInProgress=true and canCheck=false for hours while
        // the user is active. Tick must never start another check or reset the updater.
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: true,
                idleSeconds: 0,
                automaticChecks: true,
                canCheck: false,
                sessionInProgress: true,
                sinceLastCheck: 3600
            ),
            .none
        )
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: true,
                idleSeconds: WaitingUpdate.idleLimit - 1,
                automaticChecks: true,
                canCheck: true,
                sessionInProgress: false,
                sinceLastCheck: 3600
            ),
            .none
        )
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: true,
                idleSeconds: WaitingUpdate.idleLimit,
                automaticChecks: true,
                canCheck: false,
                sessionInProgress: true,
                sinceLastCheck: 0
            ),
            .installWaiting
        )
    }

    func testBackgroundCheckSkipsWhileSparkleSessionIsInProgress() {
        // When a Sparkle update alert is visible, canCheckForUpdates is true while sessionInProgress is also true.
        // Calling checkForUpdatesInBackground() in that state is a Sparkle error.
        XCTAssertFalse(UpdateTickAction.canCheckInBackground(canCheck: true, sessionInProgress: true, hasWaitingUpdate: false))
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: false,
                idleSeconds: 0,
                automaticChecks: true,
                canCheck: true,
                sessionInProgress: true,
                sinceLastCheck: UpdateController.checkInterval
            ),
            .none
        )
        // Mid-check / mid-download: both false and true.
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: false,
                idleSeconds: 0,
                automaticChecks: true,
                canCheck: false,
                sessionInProgress: true,
                sinceLastCheck: UpdateController.checkInterval * 2
            ),
            .none
        )
    }

    func testBackgroundCheckRunsWhenIdleAndIntervalElapsed() {
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: false,
                idleSeconds: 0,
                automaticChecks: true,
                canCheck: true,
                sessionInProgress: false,
                sinceLastCheck: UpdateController.checkInterval - 1
            ),
            .none
        )
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: false,
                idleSeconds: 0,
                automaticChecks: false,
                canCheck: true,
                sessionInProgress: false,
                sinceLastCheck: UpdateController.checkInterval
            ),
            .none
        )
        XCTAssertEqual(
            UpdateTickAction.decide(
                hasWaitingUpdate: false,
                idleSeconds: 0,
                automaticChecks: true,
                canCheck: true,
                sessionInProgress: false,
                sinceLastCheck: UpdateController.checkInterval
            ),
            .checkInBackground
        )
    }
}
