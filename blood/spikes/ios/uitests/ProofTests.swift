import XCTest

/// Drives the app that scripts/proof.sh started, and waits while that takes its pictures.
final class ProofTests: PhoneTest {
    func testProof() {
        app = XCUIApplication(bundleIdentifier: "com.sidpremkumar.clawban.ios.bloodspike")
        app.activate()
        field.tap()
        type("Plant the garlic")
        note("picture typing")
        sleep(4)
        add.tap()
        XCTAssertTrue(card("Plant the garlic").waitForExistence(timeout: 3))
        note("picture list")
        sleep(4)
        card("Plant the garlic").tap()
        XCTAssertTrue(app.buttons["Back"].waitForExistence(timeout: 3))
        note("picture card")
        sleep(4)
    }
}
