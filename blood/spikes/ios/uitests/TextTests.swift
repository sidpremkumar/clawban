import XCTest

final class TextTests: PhoneTest {
    func testTypingAddsACardThatOpens() {
        open()
        field.tap()
        type("Buy twine")
        XCTAssertEqual(field.value as? String, "Buy twine")
        keep("typing")
        add.tap()
        let card = card("Buy twine")
        XCTAssertTrue(card.waitForExistence(timeout: 3))
        XCTAssertTrue(card.isHittable)
        XCTAssertEqual(field.value as? String, "New card title", "the field is empty again")
        keep("added")
        card.tap()
        XCTAssertTrue(app.buttons["Back"].waitForExistence(timeout: 3))
        XCTAssertTrue(app.staticTexts["Added on this phone"].exists)
        XCTAssertFalse(app.keyboards.firstMatch.exists)
        keep("card")
        app.buttons["Back"].tap()
        XCTAssertTrue(field.waitForExistence(timeout: 3))
    }

    func testReturnAddsTheCard() {
        open()
        field.tap()
        type("Buy string")
        app.keyboards.buttons["Done"].tap()
        XCTAssertTrue(card("Buy string").waitForExistence(timeout: 3))
    }

    func testAutocorrect() {
        open()
        field.tap()
        type("teh helo ")
        note("autocorrect: 'teh helo ' became '\(field.value as? String ?? "")'")
        keep("autocorrect")
        XCTAssertNotEqual((field.value as? String)?.lowercased(), "teh helo ")
    }

    func testSelectCopyAndPaste() {
        open()
        field.tap()
        type("Rake leaves")
        let start = field.coordinate(withNormalizedOffset: .zero)
        let word = start.withOffset(CGVector(dx: 20, dy: field.frame.height / 2))
        word.doubleTap()
        let copy = app.menuItems["Copy"].firstMatch
        XCTAssertTrue(copy.waitForExistence(timeout: 3))
        note("edit menu: \(app.menuItems.allElementsBoundByIndex.map(\.label))")
        keep("selection")
        copy.tap()
        // Drag the right handle over the second word, then type over what is selected.
        word.doubleTap()
        let handle = start.withOffset(CGVector(dx: 40, dy: field.frame.height / 2 + 10))
        handle.press(forDuration: 0.3, thenDragTo: start.withOffset(CGVector(dx: 110, dy: field.frame.height / 2)))
        keep("handle")
        type("x")
        note("typing over a dragged selection left '\(field.value as? String ?? "")'")
        XCTAssertLessThan((field.value as? String ?? "").count, "x leaves".count, "the handle took in part of the second word")
        field.press(forDuration: 1)
        let paste = app.menuItems["Paste"].firstMatch
        XCTAssertTrue(paste.waitForExistence(timeout: 3))
        paste.tap()
        let allow = XCUIApplication(bundleIdentifier: "com.apple.springboard").buttons["Allow Paste"]
        if allow.waitForExistence(timeout: 1) { allow.tap() }
        note("after paste: '\(field.value as? String ?? "")'")
        XCTAssertTrue((field.value as? String ?? "").contains("Rake"))
        keep("paste")
    }
}
