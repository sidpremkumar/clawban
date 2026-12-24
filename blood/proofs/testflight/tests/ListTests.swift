import XCTest

/// Types with the software keyboard, and scrolls. proof.sh takes its pictures while this waits.
@MainActor
final class ListTests: XCTestCase {
    func testTypeAddAndScroll() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()
        let field = app.textFields["New job"]
        XCTAssertTrue(field.waitForExistence(timeout: 10))
        let top = app.staticTexts["Water the tomato seedlings"].firstMatch
        XCTAssertTrue(top.isHittable)
        let low = field.frame.maxY

        field.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), "no software keyboard")
        if app.buttons["Continue"].exists { app.buttons["Continue"].tap() }
        field.typeText("Plant the garlic")
        XCTAssertLessThan(field.frame.maxY, app.keyboards.firstMatch.frame.minY + 1, "the field is above the keyboard")
        picture("typing")
        field.typeText("\n")
        let added = app.staticTexts["Plant the garlic"]
        XCTAssertTrue(added.waitForExistence(timeout: 3))
        XCTAssertLessThan(added.frame.minY, top.frame.minY, "the new job is on top")
        XCTAssertEqual(field.value as? String, "New job", "the field is empty again")
        picture("added")

        app.swipeUp(velocity: .fast)
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 3), "dragging puts the keyboard away")
        sleep(1)
        XCTAssertFalse(added.exists && added.isHittable, "the list scrolled")
        XCTAssertEqual(field.frame.maxY, low, accuracy: 1)
        picture("scrolled")
    }

    private func picture(_ name: String) { print("PICTURE \(name)"); sleep(4) }
}
