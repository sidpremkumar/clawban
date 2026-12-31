import XCTest

/// What only a phone can show: no tap is lost, a card moves under a finger, words are typed, and the app goes on after a fault.
@MainActor
final class PhoneTests: XCTestCase {
    let app = XCUIApplication()

    override func setUp() async throws {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
    }

    func open(_ options: String...) {
        app.launchArguments = options + ["-fresh"]
        app.launch()
        XCTAssertTrue(place("Board").waitForExistence(timeout: 20))
    }

    func keep(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    /// A new simulator shows once, in the place of the keys, how to slide over them.
    func keyboard() {
        if app.buttons["Continue"].waitForExistence(timeout: 2) { app.buttons["Continue"].tap() }
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5))
    }

    /// A finger that comes down while the list still glides only stops it.
    func still(_ one: XCUIElement) {
        var was = CGRect.null
        for _ in 0..<20 where was != one.frame { was = one.frame; Thread.sleep(forTimeInterval: 0.3) }
    }

    /// The box is the last on its screen. What a mission or an agent asks has a "Send" of its own.
    func send() {
        let all = app.buttons.matching(identifier: "Send")
        all.element(boundBy: all.count - 1).tap()
    }

    /// The bar with the places comes first; the missions and the Inbox have a "Board" of their own.
    func place(_ name: String) -> XCUIElement { app.buttons.matching(identifier: name).firstMatch }
    /// Where a place's button is, looked up once: a tap there waits for nothing.
    func spot(_ name: String) -> XCUICoordinate { place(name).coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)) }
    func card(_ words: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch }

    /// Right after coming back, iOS hands many taps to no app, and while it still zooms the app open a tap lands beside where the
    /// button will be. The app moves on under the finger then, and more than ten points of that are a swipe to iOS, for every app. One that
    /// comes down where it was aimed has to press the button, 20 times over; the window notes where, before the app decides anything. A second after coming back iOS has no reason left, so from then on every tap has to.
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
            else if last.count == 3 && hypot(last[1] - place(name).frame.midX, last[2] - place(name).frame.midY) < 8 { came += 1; XCTAssertTrue(pressed, "tap \(came), \(after)") }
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

    /// From the edge a finger goes back; on the board, where there is nothing to go back to, it moves the columns, and one of them ends at the edge.
    func testAFingerFromTheEdgeGoesBackAndColumnsSettle() {
        open()
        place("Board").tap()
        let first = card("Add review step to the ship flow")
        XCTAssertTrue(first.waitForExistence(timeout: 5))
        let was = first.frame.minX
        func drag(_ from: CGFloat, _ to: CGFloat) {
            let at = { (x: CGFloat) in self.app.coordinate(withNormalizedOffset: CGVector(dx: x, dy: 0.7)) }
            at(from).press(forDuration: 0.05, thenDragTo: at(to), withVelocity: .default, thenHoldForDuration: 0)
        }
        first.tap()
        XCTAssertTrue(app.buttons["Back"].waitForExistence(timeout: 5))
        drag(0.001, 0.6)
        XCTAssertTrue(app.buttons["Back"].waitForNonExistence(timeout: 5), "the card went")
        // Too short a way to get to the next column.
        drag(0.6, 0.5)
        sleep(1)
        XCTAssertEqual(first.frame.minX, was, accuracy: 1)
        drag(0.8, 0.2)
        sleep(1)
        XCTAssertEqual(card("Canvas links open in the wrong board").frame.minX, was, accuracy: 1)
        // Left of the captain's chat is the Shipping Yard, and the same finger puts it away.
        place("Captain").tap()
        let chat = app.buttons["Board chat"]
        drag(0.001, 0.6)
        XCTAssertTrue(chat.waitForExistence(timeout: 5), "the yard came")
        drag(0.001, 0.6)
        XCTAssertTrue(chat.waitForNonExistence(timeout: 5), "the yard went")
    }

    func testWordsAreTypedKeptAndSent() {
        open()
        place("Board").tap()
        card("Add review step to the ship flow").tap()
        let box = app.textViews["Message the agent on CLW-212"]
        // Its agent asks something, which stands in the place of the box.
        let instead = app.buttons["Write a message instead"]
        XCTAssertTrue(instead.waitForExistence(timeout: 5))
        keep("asked")
        instead.tap()
        XCTAssertTrue(box.waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["Send"].isEnabled)
        keep("card")
        box.tap()
        box.typeText("Only warn, please")
        keep("typed")
        app.buttons["Back"].tap()
        card("Add review step to the ship flow").tap()
        XCTAssertTrue(app.textViews.matching(NSPredicate(format: "value == 'Only warn, please'")).firstMatch.waitForExistence(timeout: 5), "each chat keeps its own words")
        send()
        XCTAssertTrue(app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Only warn, please'")).firstMatch.waitForExistence(timeout: 5))
        XCTAssertEqual(box.value as? String, "")
    }

    /// The chat is a list under the finger, also where the finger comes down on its text, and what is written gets to it.
    func testTheCaptainsChatScrollsAndHearsWhatIsWritten() {
        open()
        let first = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Where are we?'")).firstMatch
        XCTAssertTrue(app.buttons["Reviewed"].firstMatch.waitForExistence(timeout: 5))
        keep("captain")
        for _ in 0..<40 where !first.exists { chatGoes(by: 120) }
        XCTAssertTrue(first.waitForExistence(timeout: 5), "the list goes with the finger")
        keep("scrolled")
        let box = app.textViews["Message the captain"]
        box.tap()
        box.typeText("Approve both")
        keep("written")
        send()
        XCTAssertTrue(app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Approve both'")).firstMatch.waitForExistence(timeout: 5))
        XCTAssertEqual(box.value as? String, "")
        keep("sent")
    }

    /// What a message is about stands under it, and its question is answered there: with the keyboard, which leaves the field in view.
    func testAQuestionUnderAMessageIsAnsweredThere() {
        open()
        XCTAssertTrue(app.buttons["Reviewed"].firstMatch.waitForExistence(timeout: 5))
        keep("live")
        // A mission's question stands under a message too, with a field of its own. The one here is the agent's on CLW-212, right under its options.
        let option = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Only warn, and let me merge anyway'")).firstMatch
        for _ in 0..<30 where !option.waitForExistence(timeout: 0.5) { chatGoes(by: 90) }
        XCTAssertTrue(option.exists, "its options stand under the message")
        let fields = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Your answer'"))
        func field() -> XCUIElement? {
            still(option)
            let under = option.frame.maxY
            return fields.allElementsBoundByIndex.first { $0.exists && $0.frame.minY >= under - 1 && $0.frame.minY < under + 60 && $0.isHittable }
        }
        for _ in 0..<20 where field() == nil { chatGoes(by: -40) }
        guard let under = field() else { return XCTFail("no field under the message") }
        still(under)
        keep("live question")
        under.tap()
        keyboard()
        keep("live keyboard")
        app.keys.matching(NSPredicate(format: "label ==[c] 'k'")).firstMatch.tap()
        let typed = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Your answer' AND value ==[c] 'k'")).firstMatch
        XCTAssertTrue(typed.waitForExistence(timeout: 5))
        XCTAssertLessThan(typed.frame.maxY, app.keyboards.firstMatch.frame.minY, "it stays over the keyboard")
        keep("live typed")
        app.keyboards.buttons.matching(NSPredicate(format: "label ==[c] 'return' OR label ==[c] 'done'")).firstMatch.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5))
        XCTAssertTrue(option.waitForNonExistence(timeout: 5), "it was asked once")
        // What is left of it is lower, so it may have gone up out of view.
        let works = app.buttons.matching(NSPredicate(format: "label CONTAINS[c] 'Working on: k'")).firstMatch
        for _ in 0..<5 where !works.waitForExistence(timeout: 0.5) { chatGoes(by: 90) }
        XCTAssertTrue(works.exists, "and the agent has it")
        keep("live answered")
    }

    /// A finger on the captain's chat, between the missions and the box, brings down what was said before, or goes back. It rests before
    /// it lifts, so the list doesn't glide on.
    func chatGoes(by far: CGFloat) {
        let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.03, dy: 0.65))
        from.press(forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: 0, dy: far)), withVelocity: .default, thenHoldForDuration: 0.2)
    }

    /// One of the menu's, once it stands still.
    func pick(_ name: String) {
        let one = app.menuItems[name]
        XCTAssertTrue(one.waitForExistence(timeout: 5), name)
        still(one)
        one.tap()
        XCTAssertTrue(one.waitForNonExistence(timeout: 5) || name == "Select All", name)
    }

    /// What the box has once it is emptied and what was copied is pasted there.
    func pasted(in name: String) -> String {
        let box = app.textViews[name]
        if !box.stringValue.isEmpty {
            box.coordinate(withNormalizedOffset: CGVector(dx: 0.95, dy: 0.5)).tap()
            box.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: box.stringValue.count))
        }
        box.tap()
        if app.buttons["Continue"].waitForExistence(timeout: 1) { app.buttons["Continue"].tap() }
        if !app.menuItems["Paste"].waitForExistence(timeout: 1) { box.press(forDuration: 1) }
        pick("Paste")
        return box.stringValue
    }

    /// A finger that rests on a message selects the word under it. The menu is Apple's, and a handle moves an end.
    func testAFingerThatRestsOnAMessageSelectsAndCopiesIt() {
        open()
        place("Board").tap()
        card("Canvas links open in the wrong board").tap()
        let box = "Message the agent on CLW-208"
        let said = "PR is up. The lookup now prefers the board the canvas was opened from. Added a test for the double link."
        let text = app.staticTexts[said]
        XCTAssertTrue(text.waitForExistence(timeout: 5))
        still(text)
        let corner = text.coordinate(withNormalizedOffset: .zero)
        let word = corner.withOffset(CGVector(dx: 110, dy: 10))
        word.press(forDuration: 0.8)
        XCTAssertTrue(app.menuItems["Copy"].waitForExistence(timeout: 5))
        still(app.menuItems["Copy"])
        keep("selected")
        pick("Copy")
        XCTAssertEqual(pasted(in: box), "lookup")
        still(text)

        word.press(forDuration: 0.8)
        pick("Select All")
        XCTAssertTrue(app.menuItems["Copy"].waitForExistence(timeout: 5))
        still(app.menuItems["Copy"])
        keep("selected all")
        let start = corner.withOffset(CGVector(dx: 0, dy: -4))
        start.press(forDuration: 0.1, thenDragTo: start.withOffset(CGVector(dx: 90, dy: 4)), withVelocity: .slow, thenHoldForDuration: 0.2)
        XCTAssertTrue(app.menuItems["Copy"].waitForExistence(timeout: 5), "it is back once the handle is let go")
        still(app.menuItems["Copy"])
        keep("handle moved")
        pick("Copy")
        let less = pasted(in: box)
        XCTAssertTrue(said.hasSuffix(less) && less.count < said.count && less.count > 20, less)

        // One that moves scrolls, also from the text itself, and the list may glide on.
        open()
        // What stands under the messages comes after them, and moves them.
        XCTAssertTrue(app.buttons["Reviewed"].firstMatch.waitForExistence(timeout: 5))
        still(app.buttons["Reviewed"].firstMatch)
        let high = app.windows.firstMatch.frame.height, other = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Two PRs are ready'")).firstMatch
        for _ in 0..<40 where !other.exists || other.frame.minY < high * 0.3 { chatGoes(by: 50) }
        still(other)
        let was = other.frame.minY, from = other.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.2))
        from.press(forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: 0, dy: 40)))
        Thread.sleep(forTimeInterval: 1)
        XCTAssertTrue(!other.exists || other.frame.minY > was + 20, "the list goes with the finger")
        XCTAssertFalse(app.menuItems["Copy"].exists)
    }

    /// One much longer than the screen, which the chat shows cut short.
    func testAVeryLongMessageIsCopiedWhole() {
        open()
        place("Board").tap()
        card("Canvas links open in the wrong board").tap()
        let box = "Message the agent on CLW-208"
        XCTAssertTrue(app.textViews[box].waitForExistence(timeout: 5))
        let long = (1...150).map { "Line \($0) of a long note about the review step." }.joined(separator: "\n")
        UIPasteboard.general.string = long
        XCTAssertEqual(pasted(in: box), long)
        keep("long pasted")
        send()
        func hold(_ line: Int) {
            let lines = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "Line \(line) of a long note"))
            XCTAssertTrue(lines.firstMatch.waitForExistence(timeout: 5))
            Thread.sleep(forTimeInterval: 2) // Until its agent answered.
            lines.element(boundBy: lines.count - 1).coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5)).press(forDuration: 0.8)
        }
        hold(12)
        XCTAssertTrue(app.menuItems["Copy Message"].waitForExistence(timeout: 5))
        keep("long held")
        pick("Copy Message")
        XCTAssertEqual(pasted(in: box), long)
        // And as it was selected, once all of it shows: more than the screen has room for.
        send()
        let all = app.buttons.matching(identifier: "Show all")
        XCTAssertTrue(all.firstMatch.waitForExistence(timeout: 5))
        Thread.sleep(forTimeInterval: 2)
        all.element(boundBy: all.count - 1).tap()
        hold(150)
        pick("Select All")
        XCTAssertTrue(app.menuItems["Copy"].waitForExistence(timeout: 5))
        still(app.menuItems["Copy"])
        keep("long selected")
        pick("Copy")
        XCTAssertEqual(pasted(in: box), long)
    }

    func testTheMessageBoardIsWrittenToAndASheetIsPulledDown() {
        open()
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Shipping Yard'")).firstMatch.tap()
        let crew = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Crew'")).firstMatch
        XCTAssertTrue(crew.waitForExistence(timeout: 5))
        keep("yard")
        crew.tap()
        XCTAssertTrue(app.staticTexts["Message board"].waitForExistence(timeout: 5))
        keep("wall")
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'To '")).firstMatch.tap()
        let words = app.staticTexts["Write to"].firstMatch
        XCTAssertTrue(words.waitForExistence(timeout: 5))
        keep("readers")
        let title = words.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        title.press(forDuration: 0.05, thenDragTo: title.withOffset(CGVector(dx: 0, dy: 200)))
        let box = app.textViews["Write to the board's captain"]
        XCTAssertTrue(box.waitForExistence(timeout: 5), "the sheet is gone, and the message board isn't")
        box.tap()
        box.typeText("Hold it")
        send()
        XCTAssertTrue(app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Hold it'")).firstMatch.waitForExistence(timeout: 5))
        XCTAssertEqual(box.value as? String, "")
        keep("wall sent")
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
        keyboard()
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

    func inbox() -> XCUIElement { app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Inbox'")).firstMatch }
    func says(_ words: String) -> XCUIElement { app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch }

    /// The words are there after one fault. After two in a row they may be what it fails over, so they wait for the next start.
    func testWhatWasNotSentIsThereAgainAfterAFault() {
        open("-fault")
        let box = app.textViews["Message the captain"]
        box.tap()
        box.typeText("Keep this")
        for (screen, there) in [(2, "Keep this"), (3, "")] {
            XCUIDevice.shared.press(.home)
            app.activate()
            XCTAssertTrue(app.windows["Screen \(screen)"].waitForExistence(timeout: 5))
            XCTAssertTrue(box.wait(for: \.stringValue, toEqual: there, timeout: 5), "screen \(screen)")
        }
        app.terminate()
        app.launchArguments = []
        app.launch()
        XCTAssertTrue(box.wait(for: \.stringValue, toEqual: "Keep this", timeout: 20))
        keep("there again")
        send()
        XCTAssertTrue(box.wait(for: \.stringValue, toEqual: "", timeout: 5))
        app.terminate()
        app.launch()
        XCTAssertTrue(place("Board").waitForExistence(timeout: 20))
        XCTAssertEqual(box.stringValue, "", "what was sent doesn't come back")
    }

    /// Each restart leaves the memory of the view that failed. How much is printed, and it may not be more than the app can bear.
    func testWhatEachRestartLeavesInMemory() {
        open("-fault")
        var after: [Int] = []
        for screen in 1...8 {
            XCTAssertTrue(app.windows["Screen \(screen)"].waitForExistence(timeout: 5))
            sleep(1)
            after.append(Int(app.windows["Screen \(screen)"].value as? String ?? "") ?? 0)
            XCUIDevice.shared.press(.home)
            app.activate()
            if screen >= 3 { XCTAssertTrue(app.buttons["Open Clawban"].waitForExistence(timeout: 5)); app.buttons["Open Clawban"].tap() }
        }
        print("MEMORY in KB on each screen: \(after)")
        XCTAssertGreaterThan(after[0], 0)
        XCTAssertLessThan((after[7] - after[1]) / 6, 20_000, "\(after)")
    }

    func testACanvasOpensScrollsIsSharedAndCloses() {
        open()
        app.buttons["Canvas"].tap()
        let end = app.webViews.staticTexts.matching(NSPredicate(format: "label CONTAINS 'only pulled in at Review'")).firstMatch
        XCTAssertTrue(app.webViews.staticTexts["What happens at each step"].waitForExistence(timeout: 10))
        keep("canvas")
        for _ in 0..<5 where !end.isHittable { app.webViews.firstMatch.swipeUp() }
        XCTAssertTrue(end.isHittable, "it scrolls by itself")
        XCTAssertTrue(app.textViews["Ask for a change to this canvas"].exists)
        app.buttons["Share"].tap()
        XCTAssertTrue(says("Canvas").waitForExistence(timeout: 10))
        sleep(2)
        keep("shared")
        app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap()
        XCTAssertTrue(app.otherElements["ActivityListView"].waitForNonExistence(timeout: 10))
        app.buttons["Close"].firstMatch.tap()
        XCTAssertTrue(app.webViews.firstMatch.waitForNonExistence(timeout: 5))
        app.buttons["Canvas"].tap()
        XCTAssertTrue(end.waitForExistence(timeout: 5) && end.isHittable, "it is where it was left")
    }

    func testAPageWithoutItsRuleShowsNothingAndSaysSo() {
        open("-norule")
        app.buttons["Canvas"].tap()
        XCTAssertTrue(says("no rules").waitForExistence(timeout: 10))
        XCTAssertFalse(app.webViews.staticTexts.firstMatch.waitForExistence(timeout: 2))
    }

    /// The app tells the page what is on the board, sets how wide it is and asks how high. The page may copy only after a real press.
    func testWhatTheAppDoesInAPageIsNoPress() {
        // In large text the app sets the width too.
        open("-press", "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityL")
        app.buttons["Canvas"].tap()
        func said(_ when: String) -> [String] { app.webViews.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", when)).allElementsBoundByIndex.map(\.label) }
        func waits(_ when: String) { XCTAssertTrue(app.webViews.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", when)).firstMatch.waitForExistence(timeout: 10), when) }
        waits("after ")
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        waits("turned ")
        for when in ["told ", "after ", "turned "] { XCTAssertEqual(Set(said(when)), [when + "false,false,false"]) }
        app.webViews.buttons["Press"].tap()
        waits("pressed ")
        XCTAssertEqual(said("pressed "), ["pressed true,true,true"])
    }

    /// Twice the user leaves for a moment, and comes back with large text and then with the normal size again.
    func testAnOpenPageFollowsTheTextSizeAndBack() {
        open("-press", "-resizes")
        app.buttons["Canvas"].tap()
        let wide = app.webViews.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'wide '")).firstMatch
        XCTAssertTrue(wide.waitForExistence(timeout: 10))
        let began = wide.label
        XCTAssertEqual(began, "wide \(Int(app.webViews.firstMatch.frame.width)),1.00")
        XCUIDevice.shared.press(.home)
        app.activate()
        let larger = XCTNSPredicateExpectation(predicate: NSPredicate(format: "label != %@", began), object: wide)
        XCTAssertEqual(XCTWaiter.wait(for: [larger], timeout: 10), .completed, "in large text it is laid out narrower")
        XCUIDevice.shared.press(.home)
        app.activate()
        XCTAssertTrue(wide.wait(for: \.label, toEqual: began, timeout: 10), wide.label)
    }

    /// The buttons at the right, on a phone that keeps a column there for the clock: under it, also when something runs in the island.
    func testTheButtonsStandUnderTheClockAtTheRight() {
        open("-beside")
        for (from, name) in [(174.0, "clock"), (215.0, "island")] {
            for side in [UIDeviceOrientation.portrait, .landscapeLeft] {
                XCUIDevice.shared.orientation = side
                still(place("Captain"))
                XCTAssertGreaterThanOrEqual(place("Captain").frame.minY, from)
                XCTAssertGreaterThanOrEqual(place("Captain").frame.minX, app.frame.maxX - 84)
                keep("\(name), \(side == .portrait ? "tall" : "short")")
            }
            // The last one is reached by a finger, in the short column too.
            let foot = app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: app.frame.maxX - 42, dy: app.frame.maxY - 60))
            foot.press(forDuration: 0.05, thenDragTo: foot.withOffset(CGVector(dx: 0, dy: -300)))
            still(place("Settings"))
            keep("\(name), short, scrolled")
            place("Settings").tap()
            XCTAssertTrue(app.staticTexts["Settings"].waitForExistence(timeout: 5))
            app.buttons["Close"].firstMatch.tap()
            XCUIDevice.shared.orientation = .portrait
            XCUIDevice.shared.press(.home)
            app.activate()
            still(place("Captain"))
        }
    }

    /// Any web page can have such a link, so nothing is connected before the user says so.
    func testALinkToAMacAsksFirst() {
        open()
        let (key, secret) = (String(repeating: "A", count: 43), String(repeating: "A", count: 22))
        app.open(URL(string: "clawban://link?pk=\(key)&s=\(secret)&r=192.0.2.1:4500&n=Studio")!)
        XCTAssertTrue(app.alerts["Connect to “Studio”?"].waitForExistence(timeout: 10))
        keep("asks")
        app.alerts.buttons["Cancel"].tap()
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Switch board")).firstMatch.tap()
        still(app.buttons["Settings"].firstMatch)
        app.buttons["Settings"].firstMatch.tap()
        XCTAssertTrue(app.staticTexts["No Mac connected yet"].waitForExistence(timeout: 5))
    }

    /// On its side the phone shows it beside the chat.
    func testOnItsSideTheCanvasIsBesideTheChat() {
        open()
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        XCTAssertTrue(app.webViews.staticTexts["What happens at each step"].waitForExistence(timeout: 10))
        let page = app.webViews.firstMatch.frame, box = app.textViews["Message the captain"].frame
        XCTAssertLessThan(box.maxX, page.minX)
        XCTAssertTrue(app.webViews.firstMatch.isHittable)
        sleep(1)
        keep("beside")
    }

    func testAnItemsPageGoesWithTheListAndItsLinkOpens() {
        open("-links")
        inbox().tap()
        let page = app.webViews.firstMatch, all = app.buttons["Show all"]
        for _ in 0..<8 where !all.isHittable { app.swipeUp(velocity: .slow) }
        XCTAssertTrue(all.waitForExistence(timeout: 5))
        keep("item")
        let was = page.frame
        let at = page.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        at.press(forDuration: 0.05, thenDragTo: at.withOffset(CGVector(dx: 0, dy: 60)))
        XCTAssertGreaterThan(page.frame.minY, was.minY + 20, "a finger on the page moves the list")
        app.swipeUp(velocity: .slow)
        still(all)
        all.tap()
        XCTAssertTrue(all.waitForNonExistence(timeout: 5))
        let link = app.webViews.links["The template"]
        for _ in 0..<5 where !link.isHittable { app.swipeUp(velocity: .slow) }
        XCTAssertFalse(app.windows["https://example.com/by-itself"].exists)
        link.tap()
        XCTAssertTrue(app.windows["https://example.com/digest"].waitForExistence(timeout: 5))
        keep("whole item")
    }

    func testABoardIsFoundByItsNameAndPicked() {
        open()
        app.buttons["Switch board, current board Clawban"].tap()
        let field = says("Search boards")
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        keep("boards")
        XCTAssertFalse(app.textViews.firstMatch.exists, "nothing of UIKit's lies over the sheet")
        field.tap()
        keyboard()
        for key in ["o", "p", "s"] {
            let one = app.keys.matching(NSPredicate(format: "label ==[c] %@", key)).firstMatch
            XCTAssertTrue(one.waitForExistence(timeout: 5), key)
            one.tap()
        }
        XCTAssertTrue(says("Rex Runtime").waitForNonExistence(timeout: 5))
        keep("found")
        card("Field Ops").tap()
        XCTAssertTrue(app.buttons["Switch board, current board Field Ops"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.keyboards.firstMatch.exists)
    }

    /// Nobody touches anything for a minute.
    func testTheTimesGoOnByThemselves() {
        open()
        inbox().tap()
        let now = app.descendants(matching: .any).matching(NSPredicate(format: "label ENDSWITH '5m' OR label CONTAINS '5m,'")).firstMatch
        XCTAssertTrue(now.waitForExistence(timeout: 5))
        XCTAssertTrue(app.descendants(matching: .any).matching(NSPredicate(format: "label ENDSWITH '6m' OR label CONTAINS '6m,'")).firstMatch.waitForExistence(timeout: 70))
    }

    /// Everything that can be pressed has a name, a role and room for a finger, as Apple's own audit sees it.
    func testVoiceOverFindsEverythingOnEachScreen() throws {
        open()
        var kinds: XCUIAccessibilityAuditType = [.elementDetection, .hitRegion, .sufficientElementDescription, .trait]
        var found: [String] = []
        func look(_ screen: String) throws {
            // What scrolls is cut off where its list ends: under the missions, and a little over the end of the screen.
            let strip = app.buttons["All"].firstMatch
            let ends = (strip.exists ? strip.frame.maxY : -1, app.frame.maxY - 12)
            try app.performAccessibilityAudit(for: kinds) { issue in
                if issue.auditType == .hitRegion, let at = issue.element?.frame, at.width >= 44, abs(at.minY - ends.0) < 2 || abs(at.maxY - ends.1) < 1 { return true }
                found.append("\(screen): \(issue.compactDescription) \(issue.element?.label ?? "?") \(issue.element?.frame ?? .zero)")
                return true
            }
        }
        try look("captain")
        app.buttons["Canvas"].tap()
        try look("canvas")
        app.buttons["Close"].firstMatch.tap()
        inbox().tap()
        try look("inbox")
        place("Board").tap()
        try look("board")
        app.buttons["Switch board, current board Clawban"].tap()
        XCTAssertTrue(app.buttons["Settings"].waitForExistence(timeout: 5))
        app.buttons["Settings"].tap()
        XCTAssertFalse(place("Board").exists, "what is under a sheet isn't read")
        // The texts that shimmer through from under it are on the screen and rightly aren't read.
        kinds.remove(.elementDetection)
        try look("settings")
        kinds.insert(.elementDetection)
        app.buttons["Close"].firstMatch.tap()
        card("Add review step to the ship flow").tap()
        XCTAssertTrue(app.buttons["Back"].waitForExistence(timeout: 5))
        try look("card")
        XCTAssertEqual(found, [])
    }
}

extension XCUIElement {
    /// A text box says its hint while it is empty, or nothing.
    var stringValue: String { exists ? value as? String ?? "" : "nothing there" }
}
