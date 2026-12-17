import XCTest
@testable import Clawban

final class UpdateTrackTests: XCTestCase {
    private let info: [String: Any] = ["ClawbanBetaFeedURL": "https://example.com/beta/appcast.xml"]

    func testStableCopiesUseTheBuiltInFeed() {
        XCTAssertNil(UpdateTrack.feedURL(beta: false, info: info))
    }

    func testBetaCopiesReadTheBetaFeed() {
        XCTAssertEqual(UpdateTrack.feedURL(beta: true, info: info), "https://example.com/beta/appcast.xml")
    }

    func testABuildWithoutABetaFeedStaysOnStable() {
        XCTAssertNil(UpdateTrack.feedURL(beta: true, info: [:]))
        XCTAssertNil(UpdateTrack.feedURL(beta: true, info: ["ClawbanBetaFeedURL": ""]))
        XCTAssertNil(UpdateTrack.feedURL(beta: true, info: nil))
    }
}
