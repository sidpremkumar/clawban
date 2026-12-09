import XCTest
@testable import Clawban

final class AgentDriftTests: XCTestCase {
    private let t0 = Date(timeIntervalSince1970: 1_000_000)

    func testSmallUpdateTimeMoveAloneIsDrift() {
        var old = CardAgent(threadID: "t", status: .running)
        old.updatedAt = t0
        var new = old
        new.updatedAt = t0 + 5
        XCTAssertTrue(AgentMonitor.onlyUpdateTimeDrifted(new, old))
    }

    func testAnythingElseOrALargeMoveIsStored() {
        var old = CardAgent(threadID: "t", status: .running)
        old.updatedAt = t0
        var changed = old
        changed.updatedAt = t0 + 5
        changed.status = .completed
        XCTAssertFalse(AgentMonitor.onlyUpdateTimeDrifted(changed, old))
        var late = old
        late.updatedAt = t0 + 120
        XCTAssertFalse(AgentMonitor.onlyUpdateTimeDrifted(late, old))
        var none = old
        none.updatedAt = nil
        XCTAssertFalse(AgentMonitor.onlyUpdateTimeDrifted(none, old))
    }
}
