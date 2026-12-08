import XCTest
@testable import Clawban

@MainActor
final class MasterQueueTests: XCTestCase {
    func testPendingSendIsIdentifiableAndStartsUndelivered() {
        let a = MasterChat.PendingSend(text: "a", images: [], afterOrdinal: 3)
        let b = MasterChat.PendingSend(text: "a", images: [], afterOrdinal: 3)
        XCTAssertNotEqual(a.id, b.id)
        XCTAssertFalse(a.delivered)
    }

    func testFreshChatHasNothingQueued() {
        let chat = MasterChat(threadID: "t-\(UUID().uuidString)")
        XCTAssertTrue(chat.queue.isEmpty)
        XCTAssertFalse(chat.isSending)
    }
}
