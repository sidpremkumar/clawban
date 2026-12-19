import XCTest
@testable import Clawban

@MainActor
final class MateQueueTests: XCTestCase {
    func testPendingSendIsIdentifiableAndStartsUndelivered() {
        let a = MateChat.PendingSend(text: "a", images: [], afterOrdinal: 3)
        let b = MateChat.PendingSend(text: "a", images: [], afterOrdinal: 3)
        XCTAssertNotEqual(a.id, b.id)
        XCTAssertFalse(a.delivered)
    }

    func testFreshChatHasNothingQueued() {
        let chat = MateChat(threadID: "t-\(UUID().uuidString)")
        XCTAssertTrue(chat.queue.isEmpty)
        XCTAssertFalse(chat.isSending)
    }

    /// The chat shows T3's queue, not just what was typed here: a Clawban event queued behind the captain's turn shows too.
    func testChatShowsT3sQueue() {
        let chat = MateChat(threadID: "t-\(UUID().uuidString)")
        XCTAssertTrue(chat.t3Queue.isEmpty)
        chat.loadQueue([.init(runID: "q1", text: "[Clawban] PLA-1: agent finished"), .init(runID: "q2", text: "hi")],
                       activeRunID: "r0")
        XCTAssertEqual(chat.t3Queue.map(\.runID), ["q1", "q2"])
        XCTAssertEqual(chat.activeRunID, "r0")
        XCTAssertTrue(chat.queue.isEmpty, "Nothing typed here")
    }

    func testSameTextIgnoresSurroundingSpace() {
        XCTAssertTrue(MateChat.sameText("hi\n", " hi"))
        XCTAssertFalse(MateChat.sameText("hi", ""))
        XCTAssertFalse(MateChat.sameText(nil, "hi"))
    }
}
