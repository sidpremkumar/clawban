import XCTest

/// Things every test does with the phone. Typing taps the keys of the software keyboard, one by one.
@MainActor
class PhoneTest: XCTestCase {
    var app: XCUIApplication!
    var field: XCUIElement { app.textFields["New card title"] }
    var add: XCUIElement { app.buttons["Add"] }

    override func setUp() async throws {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
        XCUIDevice.shared.appearance = .light
    }

    func open(_ arguments: String..., bundle: String = "com.sidpremkumar.clawban.ios.bloodspike") {
        app = XCUIApplication(bundleIdentifier: bundle)
        app.launchArguments = arguments
        app.launch()
    }

    var typed: String { field.value as? String ?? "" }

    /// Upper or lower case: iOS itself turns "Buy" into "buy" on this simulator, in a plain UITextField too.
    func card(_ title: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH[c] %@", title)).firstMatch
    }

    func type(_ text: String) {
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), "no software keyboard")
        let tip = app.buttons["Continue"]
        if tip.exists { tip.tap() }
        let shift = app.keyboards.buttons["shift"]
        for letter in text {
            if letter == " " { app.keyboards.keys["space"].tap(); continue }
            let key = app.keyboards.keys[String(letter)]
            if !key.exists { shift.tap() }
            key.tap()
        }
    }

    func keep(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    func note(_ text: String) { print("SEEN: \(text)") }
}
