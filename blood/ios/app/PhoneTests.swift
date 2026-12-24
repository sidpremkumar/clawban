import XCTest

/// What only a phone can show: no tap is lost, a card moves under a finger, words are typed, and the app goes on after a fault.
@MainActor
final class PhoneTests: XCTestCase {
    let app = XCUIApplication()

    override func setUp() async throws { continueAfterFailure = false }

    func open(_ options: String...) {
        app.launchArguments = options
        app.launch()
        XCTAssertTrue(place("Board").waitForExistence(timeout: 20))
    }

    func keep(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    /// The bar with the places comes first; the missions and the Inbox have a "Board" of their own.
    func place(_ name: String) -> XCUIElement { app.buttons.matching(identifier: name).firstMatch }
    /// Where a place's button is, looked up once: a tap there waits for nothing.
    func spot(_ name: String) -> XCUICoordinate { place(name).coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)) }
    func card(_ words: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch }

    /// Right after coming back, iOS hands many taps to no app, and while it still zooms the app open a tap lands beside where the
    /// button will be. One that does come down on the button has to press it, 20 times over; the window notes where, before the app
    /// decides anything. A second after coming back iOS has no reason left, so from then on every tap has to.
    func testTheFirstTapAfterComingBackCounts() {
        open()
        let fingers = app.otherElements.matching(NSPredicate(format: "identifier BEGINSWITH 'Fingers'")).firstMatch
        spot("Captain").tap()
        var (came, beside, nowhere, late) = (0, 0, 0, 0)
        while came < 20 {
            let name = place("Board").isSelected ? "Captain" : "Board", before = fingers.identifier
            XCUIDevice.shared.press(.home)
            app.activate()
            let back = Date()
            Thread.sleep(forTimeInterval: Double((came + beside + nowhere) % 7) * 0.2)
            let over = Date().timeIntervalSince(back) >= 1
            spot(name).tap()
            let pressed = place(name).wait(for: \.isSelected, toEqual: true, timeout: 2), after = fingers.identifier
            // "Fingers", how many, and where the last one came down.
            let last = after.split(separator: " ").compactMap { Double($0) }
            if after == before { nowhere += 1 }
            else if last.count == 3 && place(name).frame.contains(CGPoint(x: last[1], y: last[2])) { came += 1; XCTAssertTrue(pressed, "tap \(came), \(after)") }
            else { beside += 1 }
            if over { late += 1; XCTAssertTrue(pressed, "a second after coming back, \(after) after \(before)") }
            XCTAssertLessThan(beside + nowhere, 40, "too few come down on the button for the test to say anything")
        }
        XCTAssertGreaterThan(late, 0)
        print("TAPS \(came) on the button, \(beside) beside it, \(nowhere) to no app; \(late) of all came after a second")
    }

    /// The finger stays down for many frames, each of which lays the screen out or finds no room in Metal.
    func testALayoutUnderTheFingerKeepsTheTap() { tapsCount("-layouts") }
    func testADroppedFrameUnderTheFingerKeepsTheTap() { tapsCount("-drops") }
    func tapsCount(_ option: String) {
        open(option)
        for round in 1...6 {
            let name = round % 2 == 1 ? "Board" : "Captain"
            spot(name).press(forDuration: round < 5 ? 0.2 : 0.8)
            XCTAssertTrue(place(name).wait(for: \.isSelected, toEqual: true, timeout: 5), "tap \(round)")
        }
    }

    /// The app goes to the background and returns while the first finger is down.
    func testAFingerThatIsDownAsTheAppGoesPressesNothing() {
        open("-sleeps")
        XCTAssertFalse(place("Board").isSelected)
        spot("Board").press(forDuration: 0.2)
        XCTAssertFalse(place("Board").wait(for: \.isSelected, toEqual: true, timeout: 2))
        spot("Board").tap()
        XCTAssertTrue(place("Board").wait(for: \.isSelected, toEqual: true, timeout: 5), "the next one counts")
    }

    func testACardMovesUnderAFingerAndTheBoardScrolls() {
        open()
        place("Board").tap()
        let first = card("Add review step to the ship flow")
        XCTAssertTrue(first.waitForExistence(timeout: 5))
        keep("board")
        let start = first.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.5))
        start.press(forDuration: 0.7, thenDragTo: start.withOffset(CGVector(dx: 300, dy: 60)), withVelocity: .slow, thenHoldForDuration: 0.1)
        XCTAssertFalse(app.buttons["Back"].exists, "it was moved, not opened")
        keep("moved")
        first.tap()
        XCTAssertTrue(app.buttons["Back"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.staticTexts["Needs you"].exists, "it left its column")
        app.buttons["Back"].tap()
        let was = first.frame.minX
        app.swipeLeft()
        XCTAssertTrue(first.waitForNonExistence(timeout: 5) || first.frame.minX < was - 100, "the columns went by")
        XCTAssertFalse(app.buttons["Back"].exists, "a swipe opens nothing")
    }

    func testWordsAreTypedKeptAndSent() {
        open()
        place("Board").tap()
        card("Add review step to the ship flow").tap()
        let box = app.textViews["Message the agent on CLW-212"]
        XCTAssertTrue(box.waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["Send"].isEnabled)
        keep("card")
        box.tap()
        box.typeText("Only warn, please")
        keep("typed")
        app.buttons["Back"].tap()
        card("Add review step to the ship flow").tap()
        XCTAssertTrue(app.textViews.matching(NSPredicate(format: "value == 'Only warn, please'")).firstMatch.waitForExistence(timeout: 5), "each chat keeps its own words")
        app.buttons["Send"].tap()
        XCTAssertTrue(app.staticTexts["Only warn, please"].waitForExistence(timeout: 5))
        XCTAssertEqual(box.value as? String, "")
    }

    /// The chat is a list under the finger, also where the finger comes down on its text, and what is written gets to it.
    func testTheCaptainsChatScrollsAndHearsWhatIsWritten() {
        open()
        let first = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Where are we?'")).firstMatch
        let last = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Two PRs are ready for you.'")).firstMatch
        XCTAssertTrue(last.waitForExistence(timeout: 5))
        keep("captain")
        let at = last.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.3))
        for _ in 0..<5 where !first.exists { at.press(forDuration: 0.05, thenDragTo: at.withOffset(CGVector(dx: 0, dy: 160))) }
        XCTAssertTrue(first.waitForExistence(timeout: 5), "the list goes with the finger")
        keep("scrolled")
        let box = app.textViews["Message the captain"]
        box.tap()
        box.typeText("Approve both")
        keep("written")
        app.buttons["Send"].tap()
        XCTAssertTrue(app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Approve both'")).firstMatch.waitForExistence(timeout: 5))
        XCTAssertEqual(box.value as? String, "")
        keep("sent")
    }

    /// The keyboard comes with the focus of a field that Blood draws, each key counts once, and Return sends the answer and puts it away.
    func testAnAnswerIsTypedInTheInbox() { answers("-plain") }
    /// UIKit's field for a secret keeps nothing either, which the app itself checks after each key.
    func testAnAnswerIsTypedAsASecret() { answers("-secret") }
    /// Marked in UIKit's own field, as an input method does it. They are finished once, where they were typed, when the app goes to the
    /// background and when a finger comes down.
    func testMarkedWordsAreFinishedOnceWhereTheyWereTyped() {
        for leaves in [true, false] {
            open("-marks")
            app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Inbox'")).firstMatch.tap()
            let fields = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Your answer'"))
            let finished = app.descendants(matching: .any).matching(NSPredicate(format: "value BEGINSWITH 'ni'"))
            fields.firstMatch.tap()
            XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5))
            XCTAssertFalse(finished.firstMatch.waitForExistence(timeout: 2), "not yet")
            keep("marked")
            if leaves { XCUIDevice.shared.press(.home); app.activate() } else { place("Board").tap(); app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Inbox'")).firstMatch.tap() }
            XCTAssertTrue(finished.firstMatch.waitForExistence(timeout: 5))
            keep("finished")
            XCTAssertEqual(finished.count, 1)
            XCTAssertEqual(finished.firstMatch.value as? String, "ni")
        }
    }
    func answers(_ option: String) {
        open(option)
        let inbox = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Inbox'")).firstMatch
        inbox.tap()
        let waiting = inbox.label
        let field = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Your answer'")).firstMatch
        for _ in 0..<5 where !field.isHittable { app.swipeUp(velocity: .slow) }
        field.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5))
        for key in ["o", "k", "k", "delete"] {
            let one = app.keys.matching(NSPredicate(format: "label ==[c] %@", key)).firstMatch
            XCTAssertTrue(one.waitForExistence(timeout: 5), key)
            one.tap()
        }
        let typed = NSPredicate(format: "value ==[c] 'ok'")
        XCTAssertTrue(app.descendants(matching: .any).matching(typed).firstMatch.waitForExistence(timeout: 5))
        keep("answer \(option)")
        XCTAssertEqual(inbox.label, waiting)
        app.keyboards.buttons.matching(NSPredicate(format: "label ==[c] 'return' OR label ==[c] 'done'")).firstMatch.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5))
        XCTAssertNotEqual(inbox.label, waiting, "one less waits")
        keep("answered \(option)")
    }

    /// Every return to the app fails in Blood: one new screen each time, and none after the third.
    func testAfterAFaultTheAppGoesOnWithOneFreshScreen() {
        open("-fault")
        for screen in 1...3 {
            XCTAssertTrue(app.windows["Screen \(screen)"].waitForExistence(timeout: 5))
            XCUIDevice.shared.press(.home)
            app.activate()
        }
        let again = app.buttons["Open Clawban"]
        XCTAssertTrue(again.waitForExistence(timeout: 5))
        sleep(2)
        XCTAssertTrue(app.windows["Screen 3"].exists, "two restarts, and it stays closed")
        keep("stopped")
        again.tap()
        XCTAssertTrue(app.windows["Screen 4"].waitForExistence(timeout: 5))
        place("Board").tap()
        XCTAssertTrue(place("Board").wait(for: \.isSelected, toEqual: true, timeout: 5))
    }
}
