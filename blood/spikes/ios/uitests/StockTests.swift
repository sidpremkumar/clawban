import XCTest

/// Blood's own view controller, unchanged. These record what it does; they don't ask it to be right.
final class StockTests: PhoneTest {
    /// Blood draws the field, so iOS sees a plain element.
    var drawn: XCUIElement { app.descendants(matching: .any)["New card title"].firstMatch }

    override func setUp() async throws {
        try await super.setUp()
        open(bundle: "com.sidpremkumar.clawban.ios.bloodspike.stock")
    }

    func testTyping() {
        XCTAssertTrue(drawn.waitForExistence(timeout: 5))
        note("stock: the field is element type \(drawn.elementType.rawValue)")
        drawn.tap()
        type("teh helo ")
        note("stock: 'teh helo ' became '\(drawn.value as? String ?? "")'")
        keep("stock-typing")
        drawn.doubleTap()
        sleep(1)
        note("stock: edit menu after a double tap: \(app.menuItems.allElementsBoundByIndex.map(\.label))")
        keep("stock-selection")
        app.descendants(matching: .any)["Add"].firstMatch.tap()
        note("stock: card added by the first tap on Add: \(app.buttons["teh helo, Added on this phone"].waitForExistence(timeout: 3))")
        app.descendants(matching: .any)["Add"].firstMatch.tap()
        note("stock: by the second: \(app.buttons["teh helo, Added on this phone"].waitForExistence(timeout: 3))")
        keep("stock-added")
    }

    func testScrolling() {
        XCTAssertTrue(drawn.waitForExistence(timeout: 5))
        app.swipeUp(velocity: .fast)
        let names = app.buttons.allElementsBoundByIndex.prefix(2).map(\.label)
        note("stock: the first cards after one fast flick: \(names)")
        keep("stock-scrolled")
        XCUIDevice.shared.appearance = .dark
        sleep(1)
        keep("stock-dark")
        XCUIDevice.shared.appearance = .light
        XCUIDevice.shared.orientation = .landscapeLeft
        sleep(2)
        keep("stock-landscape")
    }
}
