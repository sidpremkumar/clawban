import XCTest

/// Types, stops the app with a fault and looks at what comes back. Pictures are kept with the results.
@MainActor
final class PhoneTests: XCTestCase {
    let app = XCUIApplication()
    var text: XCUIElement { app.textViews["Message"] }
    var stop: XCUIElement { app.buttons["Stop the app with a fault"] }

    override func setUp() async throws { continueAfterFailure = false }

    func keep(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    func notice(_ words: String) -> XCUIElement { app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch }

    /// Half a message in the first card, which has to be there after the fault. The third fault in a row ends the starting.
    func test1WorkComesBack() {
        app.launch()
        XCTAssertTrue(app.buttons["Plant the garlic"].waitForExistence(timeout: 5))
        XCTAssertFalse(notice("normally").exists, "nothing to tell the first time")
        XCUIDevice.shared.press(.home)
        app.activate()
        app.buttons["Plant the garlic"].tap()
        XCTAssertTrue(app.buttons["Back"].waitForExistence(timeout: 5), "the first tap after coming back opens the card")
        text.tap()
        text.typeText("Half a message about the gar")
        keep("typed")
        stop.tap()
        XCTAssertTrue(notice("hit a bug and started again").waitForExistence(timeout: 5))
        XCTAssertEqual(text.value as? String, "Half a message about the gar")
        XCTAssertTrue(app.buttons["Back"].exists, "the card is open again")
        keep("back")
        stop.tap()
        XCTAssertTrue(app.buttons["Back"].waitForExistence(timeout: 5))
        sleep(1)
        stop.tap()
        XCTAssertTrue(app.buttons["Open the board"].waitForExistence(timeout: 5))
        keep("stopped")
        sleep(2)
        XCTAssertTrue(app.buttons["Open the board"].exists, "it stays")
        app.buttons["Open the board"].tap()
        XCTAssertTrue(notice("3 times in a minute").waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["Plant the garlic"].exists, "on the board")
        XCTAssertEqual(text.value as? String, "Half a message about the gar")
        keep("board")
    }

    /// Blood's own controller, left alone: the picture stays and nothing answers.
    func test2StockStaysFrozen() {
        app.launchArguments = ["-stock"]
        app.launch() // The last test's app was ended from outside.
        XCTAssertTrue(notice("didn't close normally").waitForExistence(timeout: 5))
        stop.tap()
        app.buttons["Fix the gate"].tap()
        sleep(2)
        XCTAssertFalse(app.buttons["Back"].exists, "nothing opens any more")
        XCTAssertEqual(app.state, .runningForeground)
        keep("frozen")
    }

    /// Every return to the app faults, outside Blood's own controller: one new screen each time, and none after the third.
    func test3FaultOnReturnOpensOneScreen() {
        app.launchArguments = ["-fault-shown"]
        app.launch()
        for screen in 1...3 {
            XCTAssertTrue(app.windows["Screen \(screen)"].waitForExistence(timeout: 5))
            XCTAssertEqual(app.textViews.matching(identifier: "Message").count, 1)
            XCUIDevice.shared.press(.home)
            app.activate()
        }
        XCTAssertTrue(app.buttons["Open the board"].waitForExistence(timeout: 5))
        sleep(2)
        XCTAssertTrue(app.windows["Screen 3"].exists, "two restarts, and it stays closed")
    }
}
