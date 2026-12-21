import XCTest
@testable import Clawban

final class MateDebugTests: XCTestCase {
    func testReportShowsInboxStateAndNeverDigested() {
        var board = Board(name: "Infra", columns: [])
        board.mate = MateLink(threadID: "m-1")
        board.inbox = [InboxItem(kind: .action, summary: "Apply it", detail: "x")]
        let now = Date()
        let text = MateDebug.report(board: board, chatItems: [], context: .init(
            now: now, t3Reachable: true, canMessage: true, lastDigestCheck: nil, lastDigestAttempt: nil,
            mateRun: .init(active: false, endedAt: now.addingTimeInterval(-600)), minionRun: nil))
        XCTAssertTrue(text.contains("\"Infra\""))
        XCTAssertTrue(text.contains("NOT digested to captain"))
        XCTAssertTrue(text.contains("captain quiet now: yes"))
        XCTAssertTrue(text.contains("m-1"))
    }

    func testReportListsPREventsForThisBoardsThreadsOnly() {
        var board = Board(name: "Infra", columns: [])
        board.mate = MateLink(threadID: "m-1")
        board.minion = MateLink(threadID: "n-1")
        let now = Date()
        var log = PREventLog(startedAt: now.addingTimeInterval(-7200))
        log.add(at: now.addingTimeInterval(-600), threadID: "n-1", number: 7, what: "merged", via: .card, outcome: .delivered)
        log.add(at: now.addingTimeInterval(-300), threadID: "n-1", number: 8, what: "merged", via: .watch, outcome: .failed)
        log.add(at: now.addingTimeInterval(-60), threadID: "other-board", number: 9, what: "merged", via: .card)
        let text = MateDebug.report(board: board, chatItems: [], context: .init(
            now: now, t3Reachable: true, canMessage: true, lastDigestCheck: nil, lastDigestAttempt: nil,
            mateRun: nil, minionRun: nil, prEvents: log))
        XCTAssertTrue(text.contains("PR events sent (newest first):\n- #8 merged → minion · 5m ago"), text)
        XCTAssertTrue(text.contains("· watch · failed\n- #7 merged → minion · 10m ago"), text)
        XCTAssertFalse(text.contains("#9"), text)
    }

    func testReportSaysWhenNoPREventsWereSent() {
        var board = Board(name: "Infra", columns: [])
        board.minion = MateLink(threadID: "n-1")
        let now = Date()
        let text = MateDebug.report(board: board, chatItems: [], context: .init(
            now: now, t3Reachable: true, canMessage: true, lastDigestCheck: nil, lastDigestAttempt: nil,
            mateRun: nil, minionRun: nil, prEvents: PREventLog(startedAt: now.addingTimeInterval(-7200))))
        XCTAssertTrue(text.contains("- none since Clawban started 2h ago"), text)
    }

    func testPREventLogKeepsTheNewestAndSummarizesOnlyPREvents() {
        var log = PREventLog()
        for i in 0..<(PREventLog.limit + 5) { log.add(at: Date(), threadID: "t", number: i, what: "merged", via: .card) }
        XCTAssertEqual(log.entries.count, PREventLog.limit)
        XCTAssertEqual(log.entries.first?.number, 5)
        XCTAssertNil(PREventLog.summary(.completed(lastMessage: nil)))
        XCTAssertEqual(PREventLog.summary(.prChanged(PullRequestRef(number: 3, url: "u"), title: nil, .readyToMerge))?.what, "ready to merge")
    }

    func testClipFlattensAndCuts() {
        XCTAssertEqual(MateDebug.clip("a\nb", 10), "a ⏎ b")
        XCTAssertEqual(MateDebug.clip(String(repeating: "x", count: 30), 5), "xxxxx…")
    }

    func testReportListsObligationsAndDeadLetterCounts() {
        var board = Board(name: "Infra", columns: [])
        board.mate = MateLink(threadID: "m-1")
        board.minion = MateLink(threadID: "n-1")
        let now = Date()
        board.inbox = [InboxItem(kind: .decision, summary: "Which DB?", detail: "x",
                                 createdAt: now.addingTimeInterval(-1300), digestedAt: now.addingTimeInterval(-1200))]
        var box = CoordinatorOutbox()
        box.addDeadLetter(threadID: "n-1", lines: ["a", "b"], error: "connection refused", failedAt: now.addingTimeInterval(-300))
        box.addDeadLetter(threadID: "other-board", lines: ["c"], error: "x", failedAt: now)
        let text = MateDebug.report(board: board, chatItems: [], context: .init(
            now: now, t3Reachable: false, canMessage: true, lastDigestCheck: nil, lastDigestAttempt: nil,
            mateRun: nil, minionRun: nil, deadLetters: box.deadLetters))
        XCTAssertTrue(text.contains("obligations (2 open, 1 dead-lettered batch, 2 undelivered events):"), text)
        XCTAssertTrue(text.contains("- 2 events never reached the minion · Failed 5 sends: connection refused · since 5m ago"), text)
        XCTAssertTrue(text.contains("- Decision awaits captain triage: Which DB? · Sent to the captain 20m ago, not triaged"), text)
        XCTAssertTrue(text.contains("dead letter → minion (n-1): 2 lines · 5 attempts · last failed 5m ago"), text)
        XCTAssertFalse(text.contains("other-board"), text)
    }

    func testReportSaysWhenNothingIsOwed() {
        var board = Board(name: "Infra", columns: [])
        board.mate = MateLink(threadID: "m-1")
        let text = MateDebug.report(board: board, chatItems: [], context: .init(
            now: Date(), t3Reachable: true, canMessage: true, lastDigestCheck: nil, lastDigestAttempt: nil,
            mateRun: nil, minionRun: nil))
        XCTAssertTrue(text.contains("obligations (0 open, 0 dead-lettered batches, 0 undelivered events):\n- none"), text)
    }
}
