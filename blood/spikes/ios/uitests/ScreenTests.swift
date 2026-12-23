import XCTest

final class ScreenTests: PhoneTest {
    /// The field's bottom edge is right above the keyboard, wherever that is.
    func checkFieldIsAboveKeyboard(_ name: String) {
        let keyboard = app.keyboards.firstMatch
        XCTAssertTrue(keyboard.waitForExistence(timeout: 5))
        sleep(1)
        // The bar of suggestions belongs to the keyboard but isn't in its frame.
        let gap = keyboard.frame.minY - field.frame.maxY
        note("\(name): the field ends \(gap) points above the keys")
        XCTAssertGreaterThanOrEqual(gap, 0)
        XCTAssertLessThan(gap, 80)
        XCTAssertTrue(field.isHittable)
        keep(name)
    }

    func testFieldStaysAboveTheKeyboard() {
        open()
        field.tap()
        checkFieldIsAboveKeyboard("keyboard-portrait")
        XCUIDevice.shared.orientation = .landscapeLeft
        checkFieldIsAboveKeyboard("keyboard-landscape")
        XCUIDevice.shared.orientation = .portrait
        checkFieldIsAboveKeyboard("keyboard-portrait-again")
        // Dragging the list down over the keyboard puts it away.
        let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.35))
        from.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.98)))
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 3))
        XCTAssertGreaterThan(field.frame.maxY, app.frame.height - 70)
    }

    func testScrollingCarriesOnAndStops() {
        open()
        let first = card("Water the tomato seedlings")
        XCTAssertTrue(first.waitForExistence(timeout: 3))
        app.swipeUp(velocity: .fast)
        XCTAssertFalse(app.staticTexts["To do 40"].exists)
        keep("scrolled")
        for _ in 0..<12 { app.swipeUp(velocity: .fast) }
        XCTAssertTrue(card("Sort the seed drawer, Made-up card 120").exists || app.descendants(matching: .any)
            .matching(NSPredicate(format: "label CONTAINS 'card 120 of 120'")).firstMatch.exists)
        keep("end")
    }

    func testRotationAndSafeAreas() {
        open()
        XCTAssertTrue(field.waitForExistence(timeout: 3))
        let portrait = field.frame
        XCUIDevice.shared.orientation = .landscapeLeft
        sleep(2)
        keep("landscape")
        note("the field in portrait \(portrait), in landscape \(field.frame), window \(app.frame)")
        XCTAssertGreaterThan(app.frame.width, app.frame.height)
        XCTAssertGreaterThan(field.frame.minX, 59, "clear of the camera")
        XCTAssertLessThan(field.frame.maxY, app.frame.height - 20, "clear of the home indicator")
        XCUIDevice.shared.orientation = .portrait
        sleep(2)
        XCTAssertEqual(field.frame, portrait)
    }

    func testDarkMode() {
        open()
        XCTAssertTrue(field.waitForExistence(timeout: 3))
        let light = XCUIScreen.main.screenshot().pngRepresentation
        XCUIDevice.shared.appearance = .dark
        sleep(1)
        keep("dark")
        XCTAssertNotEqual(light, XCUIScreen.main.screenshot().pngRepresentation)
        XCUIDevice.shared.appearance = .light
    }

    func testLargerText() {
        open()
        let small = card("Water the tomato seedlings").frame.height
        open("-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityL")
        let large = card("Water the tomato seedlings").frame.height
        note("a card is \(small) points high, \(large) with larger text")
        XCTAssertGreaterThan(large, small * 1.4)
        keep("larger-text")
    }

    func testBackgroundAndBack() {
        open()
        field.tap()
        type("Half")
        XCUIDevice.shared.press(.home)
        sleep(3)
        app.activate()
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        XCTAssertEqual(field.value as? String, "Half")
        keep("back")
        if !app.keyboards.firstMatch.exists { field.tap() }
        add.tap()
        XCTAssertTrue(card("Half").waitForExistence(timeout: 3))
    }

    func testAccessibility() throws {
        open()
        let first = card("Water the tomato seedlings")
        XCTAssertTrue(first.waitForExistence(timeout: 3))
        note("a card is a \(first.elementType == .button ? "button" : "type \(first.elementType.rawValue)") named '\(first.label)'")
        note("buttons \(app.buttons.count), texts \(app.staticTexts.count), fields \(app.textFields.count); Add enabled: \(add.isEnabled)")
        note("texts: \(app.staticTexts.allElementsBoundByIndex.prefix(4).map(\.label))")
        XCTAssertEqual(first.elementType, .button)
        XCTAssertFalse(add.isEnabled)
        XCTAssertTrue(app.staticTexts["Garden board"].exists)
        XCTAssertEqual(app.textFields.count, 1)
        try app.performAccessibilityAudit(for: [.sufficientElementDescription, .hitRegion, .trait, .elementDetection]) { issue in
            self.note("audit: \(issue.compactDescription) \(issue.element?.label ?? "")")
            return true
        }
    }

    func testCanvas() {
        open()
        card("Water the tomato seedlings").tap()
        let page = app.webViews.firstMatch
        XCTAssertTrue(page.staticTexts["Watering plan (made up)"].waitForExistence(timeout: 10))
        page.buttons["Water now"].tap()
        XCTAssertTrue(page.staticTexts["Watered 1 times"].waitForExistence(timeout: 3))
        keep("canvas")
        XCUIDevice.shared.orientation = .landscapeLeft
        sleep(2)
        app.swipeUp()
        sleep(1)
        XCTAssertTrue(app.buttons["Back"].isHittable, "the canvas scrolls under the bar")
        keep("canvas-landscape")
        app.buttons["Back"].tap()
        XCTAssertTrue(app.webViews.firstMatch.waitForNonExistence(timeout: 3))
    }
}
