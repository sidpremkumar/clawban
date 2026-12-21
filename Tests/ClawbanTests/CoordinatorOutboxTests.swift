import XCTest
@testable import Clawban

/// The coordinator outbox (`CoordinatorOutbox`): failed sends wait and go again, then become dead letters; and what
/// `CoordinatorObligations` derives from them. Every send is a fake and the clock is set by hand.
@MainActor
final class CoordinatorOutboxTests: XCTestCase {
    private var dir: URL!
    private let t0 = Date(timeIntervalSince1970: 2_000_000)

    override func setUp() {
        super.setUp()
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-outbox-\(UUID())")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    // MARK: The outbox value

    func testOutboxRoundTripsThroughDiskInAFileOnlyTheUserCanRead() throws {
        var box = CoordinatorOutbox()
        let pr = UUID()
        box.enqueue("waiting", for: "mate", prEventIDs: [pr])
        let waiting = try XCTUnwrap(box.takeDue(now: t0).first)
        box.failed(waiting.id, error: "down", now: t0)
        box.enqueue("fresh", for: "mate")
        box.enqueue("going", for: "minion")
        let going = try XCTUnwrap(box.takeDue(now: t0 + 1).first)
        XCTAssertEqual(going.threadID, "minion")
        box.addDeadLetter(threadID: "mate", lines: ["lost"], error: "refused", failedAt: t0)

        let url = dir.appendingPathComponent("nested/outbox.json")
        try CoordinatorOutbox.save(box.snapshot, to: url)
        let mode = try XCTUnwrap(FileManager.default.attributesOfItem(atPath: url.path)[.posixPermissions] as? NSNumber)
        XCTAssertEqual(mode.intValue, 0o600)

        let loaded = try XCTUnwrap(CoordinatorOutbox.load(from: url))
        XCTAssertEqual(loaded.snapshot, box.snapshot)
        XCTAssertEqual(loaded.pending["mate"]?.lines, ["fresh"])
        XCTAssertEqual(loaded.deadLetters.map(\.lines), [["lost"]])
        let kept = try XCTUnwrap(loaded.retrying.first { $0.id == waiting.id })
        XCTAssertEqual(kept.attempts, 1)
        XCTAssertEqual(kept.nextAttemptAt, t0 + 30)
        XCTAssertEqual(kept.prEventIDs, [pr])
        // The send that was in flight comes back due at once, marked as possibly received.
        let interrupted = try XCTUnwrap(loaded.retrying.first { $0.id == going.id })
        XCTAssertNil(interrupted.nextAttemptAt)
        XCTAssertEqual(interrupted.failedSends, 1)
        XCTAssertEqual(interrupted.attempts, 0, "Quitting mid-send costs no attempt")
        XCTAssertTrue(loaded.inFlight.isEmpty)

        // A second save replaces the file whole and leaves no temporary file behind.
        try CoordinatorOutbox.save(CoordinatorOutbox().snapshot, to: url)
        XCTAssertEqual(CoordinatorOutbox.load(from: url)?.snapshot, CoordinatorOutbox.Snapshot())
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: url.deletingLastPathComponent().path), ["outbox.json"])
        XCTAssertNil(CoordinatorOutbox.load(from: dir.appendingPathComponent("missing.json")))
        try Data("not json".utf8).write(to: url)
        XCTAssertNil(CoordinatorOutbox.load(from: url), "A damaged file is ignored, not a crash")
    }

    func testRetryDelayDoublesAndNeverPassesFiveMinutes() {
        XCTAssertEqual((1...4).map { CoordinatorOutbox.retryDelay(afterAttempts: $0) }, [30, 60, 120, 240])
        XCTAssertEqual(CoordinatorOutbox.retryDelay(afterAttempts: 5), 300)
        XCTAssertEqual(CoordinatorOutbox.retryDelay(afterAttempts: 40), CoordinatorOutbox.maxRetryDelay)
        XCTAssertEqual(CoordinatorOutbox.maxRetryDelay, 300)
        XCTAssertEqual(CoordinatorOutbox.maxAttempts, 5)
    }

    func testLinesBatchPerThreadAndASuccessfulSendEmptiesTheOutbox() {
        var box = CoordinatorOutbox()
        box.enqueue("a", for: "mate")
        box.enqueue(["b", "c"], for: "mate")
        box.enqueue("x", for: "minion")
        let due = box.takeDue(now: t0)
        XCTAssertEqual(due.map(\.threadID), ["mate", "minion"])
        XCTAssertEqual(due[0].lines, ["a", "b", "c"])
        XCTAssertTrue(box.hasLive(for: "mate"), "In flight still counts")
        XCTAssertTrue(box.takeDue(now: t0).isEmpty, "Nothing is sent twice")
        due.forEach { box.succeeded($0.id) }
        XCTAssertFalse(box.hasLive(for: "mate"))
        XCTAssertTrue(box.deadLetters.isEmpty)
    }

    func testFailedSendWaitsOutItsBackoffThenGoesAgainWithNewLinesBehindIt() throws {
        var box = CoordinatorOutbox()
        box.enqueue("first", for: "mate")
        let batch = try XCTUnwrap(box.takeDue(now: t0).first)
        XCTAssertEqual(box.failed(batch.id, error: "down", now: t0), .retry(at: t0 + 30))
        XCTAssertEqual(box.nextRetryAt, t0 + 30)

        box.enqueue("second", for: "mate")
        box.enqueue("other", for: "minion")
        let early = box.takeDue(now: t0 + 29)
        XCTAssertEqual(early.map(\.threadID), ["minion"], "The mate's new line waits behind its failed batch")

        let again = try XCTUnwrap(box.takeDue(now: t0 + 30).first)
        XCTAssertEqual(again.id, batch.id)
        XCTAssertEqual(again.lines, ["first", "second"], "Oldest first, in one message")
        XCTAssertEqual(again.attempts, 1)
        XCTAssertEqual(box.failed(again.id, error: "down", now: t0 + 30), .retry(at: t0 + 90), "Second wait is 60s")
    }

    func testFifthFailureDeadLettersInsteadOfDropping() throws {
        var box = CoordinatorOutbox()
        box.enqueue("PR #7 merged", for: "minion")
        var now = t0
        var outcomes: [CoordinatorOutbox.Failure] = []
        for _ in 0..<CoordinatorOutbox.maxAttempts {
            let batch = try XCTUnwrap(box.takeDue(now: now).first)
            let outcome = box.failed(batch.id, error: "T3 is down", now: now)
            outcomes.append(outcome)
            if case .retry(let at) = outcome { now = at }
        }
        XCTAssertEqual(outcomes.last, .deadLettered)
        XCTAssertEqual(outcomes.dropLast().count, 4)
        XCTAssertEqual(now.timeIntervalSince(t0), 30 + 60 + 120 + 240, "Five sends over seven and a half minutes")
        XCTAssertEqual(box.deadLetters.count, 1)
        XCTAssertEqual(box.deadLetters[0].lines, ["PR #7 merged"], "The lines are kept")
        XCTAssertEqual(box.deadLetters[0].attempts, 5)
        XCTAssertEqual(box.deadLetters[0].lastError, "T3 is down")
        XCTAssertNil(box.nextRetryAt)
        XCTAssertTrue(box.takeDue(now: now + 86_400).isEmpty, "A dead letter isn't sent on its own")
        XCTAssertFalse(box.hasLive(for: "minion"))
    }

    func testRetryingDeadLettersSendsThemAgainAheadOfNewerLines() throws {
        var box = CoordinatorOutbox()
        box.addDeadLetter(threadID: "minion", lines: ["old"], error: "down", failedAt: t0)
        box.addDeadLetter(threadID: "elsewhere", lines: ["not mine"], error: "down", failedAt: t0)
        box.enqueue("new", for: "minion")
        XCTAssertEqual(box.retryDeadLetters(for: ["minion", "mate"], now: t0 + 600), 1)
        XCTAssertEqual(box.deadLetters.map(\.threadID), ["elsewhere"], "Other boards' dead letters stay")
        let batch = try XCTUnwrap(box.takeDue(now: t0 + 600).first)
        XCTAssertEqual(batch.lines, ["old", "new"])
        XCTAssertEqual(batch.attempts, 0, "A fresh set of attempts")
        box.succeeded(batch.id)
        XCTAssertFalse(box.hasLive(for: "minion"))
        XCTAssertEqual(box.retryDeadLetters(for: ["minion"], now: t0 + 700), 0)
    }

    func testDroppingAThreadForgetsItsBatchesAndReportsTheirPREvents() throws {
        var box = CoordinatorOutbox()
        let pr = UUID()
        let later = UUID()
        box.enqueue("merged", for: "mate", prEventIDs: [pr])
        let batch = try XCTUnwrap(box.takeDue(now: t0).first)
        box.failed(batch.id, error: "down", now: t0)
        box.enqueue("later", for: "mate", prEventIDs: [later])
        XCTAssertEqual(box.drop(threadID: "mate"), [pr, later])
        XCTAssertFalse(box.hasLive(for: "mate"))
        XCTAssertEqual(box.failed(batch.id, error: "late", now: t0), .gone, "A send that finishes after the drop changes nothing")
    }

    func testPREventsAreBoundToTheirOwnLinesNotToWhateverIsQueuedAtSendTime() throws {
        var box = CoordinatorOutbox()
        let first = UUID(), second = UUID(), other = UUID()
        box.enqueue("PR #1 merged", for: "minion", prEventIDs: [first])
        box.enqueue("PR #9 merged", for: "mate", prEventIDs: [other])
        let sent = box.takeDue(now: t0)
        let minion = try XCTUnwrap(sent.first { $0.threadID == "minion" })
        XCTAssertEqual(minion.prEventIDs, [first])
        XCTAssertEqual(sent.first { $0.threadID == "mate" }?.prEventIDs, [other])

        // Queued while the first send is in flight: it isn't that batch's to acknowledge.
        box.enqueue("PR #2 merged", for: "minion", prEventIDs: [second])
        XCTAssertEqual(box.inFlight.first { $0.id == minion.id }?.prEventIDs, [first])
        box.succeeded(minion.id)
        XCTAssertEqual(box.takeDue(now: t0).map(\.prEventIDs), [[second]])
    }

    func testDeferredBatchKeepsItsAttemptsAndNeverDeadLetters() throws {
        var box = CoordinatorOutbox()
        box.enqueue("PR #7 merged", for: "rex-captain")
        var now = t0
        for _ in 0..<40 {
            let batch = try XCTUnwrap(box.takeDue(now: now).first)
            let at = try XCTUnwrap(box.deferred(batch.id, reason: "The pane is waiting on the user", now: now))
            XCTAssertEqual(at, now + CoordinatorOutbox.deferDelay, "A fixed minute, not a growing wait")
            now = at
        }
        XCTAssertTrue(box.deadLetters.isEmpty, "A busy thread is not a dead thread")
        let batch = try XCTUnwrap(box.takeDue(now: now).first)
        XCTAssertEqual(batch.attempts, 0)
        XCTAssertEqual(batch.failedSends, 0, "Never sent, so not a possible duplicate")
        XCTAssertEqual(batch.deferrals, 40)
        XCTAssertEqual(box.failed(batch.id, error: "down", now: now), .retry(at: now + 30), "A real failure still counts from one")
    }

    func testMoveReaddressesWaitingLinesAndDeadLettersToTheNewThread() throws {
        var box = CoordinatorOutbox()
        let pr = UUID()
        box.enqueue("old-1", for: "old", prEventIDs: [pr])
        let batch = try XCTUnwrap(box.takeDue(now: t0).first)
        box.failed(batch.id, error: "down", now: t0)
        box.enqueue("old-2", for: "old")
        box.enqueue("new-1", for: "new")
        box.addDeadLetter(threadID: "old", lines: ["dead"], error: "down", failedAt: t0)
        box.move(from: "old", to: "new")
        XCTAssertFalse(box.hasLive(for: "old"))
        XCTAssertEqual(box.threadIDs, ["new"])
        XCTAssertEqual(box.deadLetters.map(\.threadID), ["new"])
        let moved = try XCTUnwrap(box.takeDue(now: t0 + 30).first)
        XCTAssertEqual(moved.threadID, "new")
        XCTAssertEqual(moved.lines, ["old-1", "old-2", "new-1"], "The old thread's lines first, in order")
        XCTAssertEqual(moved.prEventIDs, [pr])
        XCTAssertEqual(moved.failedSends, 1)
    }

    // MARK: AgentMonitor.flushMateOutbox

    final class Sends: @unchecked Sendable {
        private let lock = NSLock()
        private var _texts: [String] = []
        private var _attempts = 0
        private var _fail = true
        var texts: [String] { lock.withLock { _texts } }
        var attempts: Int { lock.withLock { _attempts } }
        var fail: Bool { get { lock.withLock { _fail } } set { lock.withLock { _fail = newValue } } }
        /// Counts the attempt; returns whether it should throw.
        func attempt(_ text: String) -> Bool {
            lock.withLock {
                _attempts += 1
                if !_fail { _texts.append(text) }
                return _fail
            }
        }
    }
    final class Clock: @unchecked Sendable { var now = Date(timeIntervalSince1970: 2_000_000) }
    struct Down: LocalizedError { var errorDescription: String? { "T3 is down" } }

    private func monitorSetup() -> (AppStore, AgentMonitor, Board, Clock, Sends) {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let b = store.addBoard(Board(name: "Plans", columns: Board.personalColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        store.setMinion(MateLink(threadID: "minion-1"), for: b.id)
        let monitor = AgentMonitor(store: store)
        let clock = Clock(), sends = Sends()
        monitor.now = { clock.now }
        monitor.mateBatchDelay = .seconds(3600)
        monitor.sendToThread = { _, text in if sends.attempt(text) { throw Down() } }
        return (store, monitor, store.board(b.id)!, clock, sends)
    }

    private func flush(_ monitor: AgentMonitor) async throws {
        monitor.flushMateOutbox()
        try await Task.sleep(for: .milliseconds(60))
    }

    func testFailedSendIsRetriedAfterItsBackoffAndThenDelivered() async throws {
        let (_, monitor, board, clock, sends) = monitorSetup()
        monitor.queueForMate("minion-1", "TRL-1: PR #7 merged.")
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 1)
        XCTAssertTrue(monitor.coordinatorDeadLetters.isEmpty)

        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 1, "Not before the 30s backoff is over")

        monitor.queueForMate("minion-1", "TRL-2: the agent finished.")
        sends.fail = false
        clock.now += 30
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 2)
        XCTAssertEqual(sends.texts.count, 1, "One message carries the failed line and the new one")
        XCTAssertTrue(sends.texts[0].hasPrefix(CoordinatorOutbox.retriedNote + "\n"), "Marked as possibly a duplicate")
        XCTAssertTrue(sends.texts[0].hasPrefix("[Clawban]"), "Still reads as a Clawban event")
        XCTAssertTrue(sends.texts[0].contains("PR #7 merged"), sends.texts[0])
        XCTAssertTrue(sends.texts[0].contains("the agent finished"), sends.texts[0])
        XCTAssertTrue(monitor.obligations(for: board).isEmpty)

        clock.now += 3600
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 2, "Delivered once, never again")
    }

    func testWaitingBatchesAndDeadLettersSurviveARestart() async throws {
        let (store, monitor, board, clock, sends) = monitorSetup()
        let url = dir.appendingPathComponent("outbox.json")
        monitor.loadOutbox(from: url)
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path), "Nothing queued, nothing written")
        monitor.seedDeadLetter(threadID: "mate-1", lines: ["TRL-9: checks failed."], error: "T3 is down", failedAt: clock.now)
        monitor.queueForMate("minion-1", "TRL-1: PR #7 merged.")
        try await flush(monitor)
        await monitor.flushOutboxPersistence()
        XCTAssertEqual(sends.attempts, 1, "Failed once: waits 30s")

        // Clawban quits and starts again 10 minutes later.
        let again = AgentMonitor(store: store)
        let later = Sends()
        later.fail = false
        again.now = { clock.now }
        again.mateBatchDelay = .seconds(3600)
        again.sendToThread = { _, text in if later.attempt(text) { throw Down() } }
        clock.now += 600
        again.loadOutbox(from: url)
        XCTAssertEqual(again.coordinatorDeadLetters.map(\.lines), [["TRL-9: checks failed."]])
        XCTAssertEqual(again.obligations(for: board).map(\.isDeadLetter), [true], "The dead letter is back in the pill")
        try await flush(again)
        await again.flushOutboxPersistence()
        XCTAssertEqual(later.texts.count, 1, "The waiting batch goes out; the dead letter waits for the user")
        XCTAssertTrue(later.texts[0].hasPrefix(CoordinatorOutbox.retriedNote), later.texts[0])
        XCTAssertTrue(later.texts[0].contains("PR #7 merged"), later.texts[0])

        // Delivered: a third start has only the dead letter left.
        let saved = try XCTUnwrap(CoordinatorOutbox.load(from: url))
        XCTAssertTrue(saved.retrying.isEmpty)
        XCTAssertEqual(saved.deadLetters.count, 1)
    }

    func testDeadLettersAreCappedAtMaxNewestEvictingOldest() throws {
        var box = CoordinatorOutbox()
        let total = CoordinatorOutbox.maxDeadLetters + 25
        for i in 0..<total {
            box.addDeadLetter(threadID: "mate-\(i)", lines: ["line-\(i)"], error: "down", failedAt: t0 + Double(i))
        }
        XCTAssertEqual(box.deadLetters.count, CoordinatorOutbox.maxDeadLetters)
        XCTAssertEqual(box.deadLetters.first?.lines, ["line-25"], "Oldest dead letters must be evicted first")
        XCTAssertEqual(box.deadLetters.last?.lines, ["line-\(total - 1)"], "Newest dead letter must be preserved")

        // Trigger one more dead letter through the real 5-attempt failure path -> stays capped and evicts line-25.
        box.enqueue("via-failed", for: "minion-cap")
        var now = t0 + 10_000
        for _ in 0..<CoordinatorOutbox.maxAttempts {
            let batch = try XCTUnwrap(box.takeDue(now: now).first)
            if case .retry(let at) = box.failed(batch.id, error: "down", now: now) { now = at }
        }
        XCTAssertEqual(box.deadLetters.count, CoordinatorOutbox.maxDeadLetters)
        XCTAssertEqual(box.deadLetters.first?.lines, ["line-26"])
        XCTAssertEqual(box.deadLetters.last?.lines, ["via-failed"])

        // Loading an oversized pre-cap snapshot also trims to the newest maxDeadLetters entries.
        let oversized = (0..<(CoordinatorOutbox.maxDeadLetters + 10)).map { i in
            CoordinatorOutbox.Batch(id: UUID(), threadID: "t-\(i)", lines: ["snap-\(i)"], attempts: 5, failedSends: 5)
        }
        let trimmed = CoordinatorOutbox(snapshot: CoordinatorOutbox.Snapshot(deadLetters: oversized))
        XCTAssertEqual(trimmed.deadLetters.count, CoordinatorOutbox.maxDeadLetters)
        XCTAssertEqual(trimmed.deadLetters.first?.lines, ["snap-10"])
        XCTAssertEqual(trimmed.deadLetters.last?.lines, ["snap-\(CoordinatorOutbox.maxDeadLetters + 9)"])
    }

    func testOutboxPersistsAsynchronouslyOffMainThreadPreservingOrderAndPermissions() async throws {
        final class WriteProbe: @unchecked Sendable {
            private let lock = NSLock()
            private var _sawMainThread = false
            private var _writeCount = 0
            var sawMainThread: Bool { lock.withLock { _sawMainThread } }
            var writeCount: Int { lock.withLock { _writeCount } }
            func record(isMain: Bool) {
                lock.withLock {
                    if isMain { _sawMainThread = true }
                    _writeCount += 1
                }
            }
        }

        let (_, monitor, _, clock, _) = monitorSetup()
        let url = dir.appendingPathComponent("async/outbox.json")
        let probe = WriteProbe()
        monitor.outboxWriter = { snapshot, targetURL in
            probe.record(isMain: Thread.isMainThread)
            try CoordinatorOutbox.save(snapshot, to: targetURL)
        }
        monitor.loadOutbox(from: url)

        // Rapid burst on @MainActor must coalesce off-main and persist the final state with 0600 permissions.
        for i in 0..<20 {
            monitor.seedDeadLetter(threadID: "mate-1", lines: ["burst-\(i)"], error: "down", failedAt: clock.now + Double(i))
        }
        await monitor.flushOutboxPersistence()

        XCTAssertFalse(probe.sawMainThread, "Outbox persistence must never run synchronously on MainActor")
        XCTAssertGreaterThanOrEqual(probe.writeCount, 1)
        let mode = try XCTUnwrap(FileManager.default.attributesOfItem(atPath: url.path)[.posixPermissions] as? NSNumber)
        XCTAssertEqual(mode.intValue, 0o600)

        let loaded = try XCTUnwrap(CoordinatorOutbox.load(from: url))
        XCTAssertEqual(loaded.deadLetters.count, 20)
        XCTAssertEqual(loaded.deadLetters.last?.lines, ["burst-19"])
    }

    func testFiveFailedSendsDeadLetterAndRetryOutboxDeliversThem() async throws {
        let (_, monitor, board, clock, sends) = monitorSetup()
        monitor.queueForMate("minion-1", "TRL-1: PR #7 merged.")
        for _ in 0..<CoordinatorOutbox.maxAttempts {
            try await flush(monitor)
            clock.now += CoordinatorOutbox.maxRetryDelay
        }
        XCTAssertEqual(sends.attempts, 5)
        XCTAssertEqual(monitor.coordinatorDeadLetters.count, 1)
        XCTAssertEqual(monitor.coordinatorDeadLetters.first?.lines, ["TRL-1: PR #7 merged."])

        clock.now += 3600
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 5, "A dead letter waits for the user")

        let open = monitor.obligations(for: board)
        XCTAssertEqual(open.count, 1)
        XCTAssertEqual(open.first?.title, "1 event never reached the minion")
        XCTAssertEqual(open.first?.detail, "Failed 5 sends: T3 is down")
        XCTAssertEqual(open.first?.action, .retryOutbox)

        sends.fail = false
        XCTAssertEqual(monitor.retryDeadLetters(boardID: board.id), 1)
        try await Task.sleep(for: .milliseconds(60))
        XCTAssertEqual(sends.texts.count, 1)
        XCTAssertTrue(sends.texts[0].contains("PR #7 merged"), sends.texts[0])
        XCTAssertTrue(monitor.coordinatorDeadLetters.isEmpty)
        XCTAssertTrue(monitor.obligations(for: board).isEmpty)
    }

    func testRetryOutboxThatFailsAgainGoesBackToBackoffNotToTheFloor() async throws {
        let (_, monitor, board, clock, sends) = monitorSetup()
        monitor.seedDeadLetter(threadID: "mate-1", lines: ["TRL-3 needs input."], error: "down", failedAt: clock.now)
        XCTAssertEqual(monitor.retryDeadLetters(boardID: board.id), 1)
        try await Task.sleep(for: .milliseconds(60))
        XCTAssertEqual(sends.attempts, 1)
        XCTAssertTrue(monitor.coordinatorDeadLetters.isEmpty, "Waiting for its next attempt, not dead")
        sends.fail = false
        clock.now += 30
        try await flush(monitor)
        XCTAssertEqual(sends.texts.count, 1)
    }

    func testCompletingTheBoardDropsItsDeadLetters() async throws {
        let (_, monitor, board, clock, _) = monitorSetup()
        monitor.canSettle = { false }
        monitor.seedDeadLetter(threadID: "minion-1", lines: ["x"], error: "down", failedAt: clock.now)
        monitor.seedDeadLetter(threadID: "other-board", lines: ["y"], error: "down", failedAt: clock.now)
        _ = await monitor.completeBoard(board.id)
        XCTAssertEqual(monitor.coordinatorDeadLetters.map(\.threadID), ["other-board"])
    }

    func testT3DownDefersTheBatchWithoutSpendingAttempts() async throws {
        let (_, monitor, board, clock, sends) = monitorSetup()
        sends.fail = false
        var up = false
        monitor.outboxT3Gate = { up }
        monitor.queueForMate("minion-1", "TRL-1: PR #7 merged.")
        for _ in 0..<12 {
            try await flush(monitor)
            clock.now += CoordinatorOutbox.deferDelay
        }
        XCTAssertEqual(sends.attempts, 0, "Nothing is sent while T3 can't take it")
        XCTAssertTrue(monitor.coordinatorDeadLetters.isEmpty, "and twelve minutes of T3 being down dead-letters nothing")
        XCTAssertTrue(monitor.obligations(for: board).isEmpty)

        up = true
        try await flush(monitor)
        XCTAssertEqual(sends.texts.count, 1)
        XCTAssertFalse(sends.texts[0].contains("(retried)"), "It was never sent before, so it's no duplicate")
    }

    func testReplacingACoordinatorThreadDropsWhatWaitedForTheOldOne() async throws {
        let (store, monitor, board, clock, sends) = monitorSetup()
        monitor.queueForMate("minion-1", "TRL-1: PR #7 merged.")
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 1, "Failed once; waits to retry")
        monitor.seedDeadLetter(threadID: "mate-1", lines: ["x"], error: "down", failedAt: clock.now)
        XCTAssertEqual(monitor.obligations(for: store.board(board.id)!).count, 1)

        store.setMinion(MateLink(threadID: "minion-2"), for: board.id)
        store.setMate(MateLink(threadID: "mate-2"), for: board.id)
        sends.fail = false
        clock.now += 3600
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 1, "Nothing is retried against the replaced minion thread")
        XCTAssertTrue(monitor.coordinatorDeadLetters.isEmpty, "and the old captain's dead letter isn't left hidden")
        XCTAssertNil(monitor.obligationsByBoard[board.id])
    }

    func testALateFailureAfterBoardCompletionResurrectsNothing() async throws {
        let (_, monitor, board, clock, sends) = monitorSetup()
        monitor.canSettle = { false }
        let gate = Sends()
        monitor.sendToThread = { _, text in
            _ = sends.attempt(text)
            while gate.fail { try await Task.sleep(for: .milliseconds(5)) }
            throw Down()
        }
        monitor.queueForMate("minion-1", "TRL-1: PR #7 merged.")
        monitor.flushMateOutbox()
        try await Task.sleep(for: .milliseconds(30))
        XCTAssertEqual(sends.attempts, 1, "In flight")
        _ = await monitor.completeBoard(board.id)
        gate.fail = false
        try await Task.sleep(for: .milliseconds(60))
        clock.now += 3600
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 1, "The failed send isn't queued again for a completed board")
        XCTAssertTrue(monitor.coordinatorDeadLetters.isEmpty)
    }

    func testOpenMissionMateIsNotSettledWhileABatchForItWaitsToRetry() async throws {
        let (store, monitor, board, clock, sends) = monitorSetup()
        var mission = Mission(title: "Offline mode", goal: "g")
        mission.phase = .done
        mission.mate = MateLink(threadID: "mm-1")
        mission.updatedAt = clock.now.addingTimeInterval(-3600)
        store.updateMissions(boardID: board.id) { $0 = [mission] }
        let settled = Sends()
        settled.fail = false
        monitor.canSettle = { true }
        monitor.settleThread = { id, _ in _ = settled.attempt(id) }
        monitor.queueForMate("mm-1", "Mission done.")
        try await flush(monitor)
        XCTAssertEqual(sends.attempts, 1)
        await monitor.settleFinishedMissionMates()
        XCTAssertTrue(settled.texts.isEmpty, "Its done message hasn't reached it yet")

        sends.fail = false
        clock.now += 30
        try await flush(monitor)
        await monitor.settleFinishedMissionMates()
        XCTAssertEqual(settled.texts, ["mm-1"])
    }

    func testObligationsSnapshotIsPublishedWhenADeadLetterAppearsAndWhenItClears() async throws {
        let (_, monitor, board, clock, sends) = monitorSetup()
        XCTAssertNil(monitor.obligationsByBoard[board.id])
        monitor.seedDeadLetter(threadID: "minion-1", lines: ["x"], error: "down", failedAt: clock.now)
        XCTAssertEqual(monitor.obligationsByBoard[board.id]?.map(\.isDeadLetter), [true])
        sends.fail = false
        monitor.retryDeadLetters(boardID: board.id)
        XCTAssertNil(monitor.obligationsByBoard[board.id], "Cleared as soon as it is back in line")
    }

    // MARK: Obligations

    private func board(minion: Bool = true) -> Board {
        var b = Board(name: "Infra", columns: [])
        b.mate = MateLink(threadID: "m-1")
        if minion { b.minion = MateLink(threadID: "n-1") }
        return b
    }

    private func deadLetter(_ thread: String, lines: [String] = ["a", "b"]) -> CoordinatorOutbox.Batch {
        var box = CoordinatorOutbox()
        box.addDeadLetter(threadID: thread, lines: lines, error: "connection refused", failedAt: t0)
        return box.deadLetters[0]
    }

    func testDeadLettersOfThisBoardsThreadsAreObligations() {
        var b = board()
        var mission = Mission(title: "Offline mode", goal: "g")
        mission.mate = MateLink(threadID: "mm-1")
        b.missions = [mission]
        let open = CoordinatorObligations.open(
            board: b, deadLetters: [deadLetter("n-1"), deadLetter("mm-1", lines: ["a"]), deadLetter("someone-else")],
            mateRun: nil, now: t0 + 60)
        XCTAssertEqual(open.map(\.title), ["2 events never reached the minion",
                                          "1 event never reached the mate of \"Offline mode\""])
        XCTAssertTrue(open.allSatisfy { $0.action == .retryOutbox && $0.isDeadLetter })
        XCTAssertEqual(CoordinatorObligations.summary(open), "2 undelivered")
    }

    func testInboxItemIsAnObligationTenMinutesAfterItReachedTheCaptain() {
        var b = board()
        let item = InboxItem(kind: .decision, summary: "Which DB?", detail: "d", createdAt: t0, digestedAt: t0 + 20)
        b.inbox = [item]
        let stall = CoordinatorObligations.triageStall
        XCTAssertTrue(CoordinatorObligations.open(board: b, deadLetters: [], mateRun: nil, now: t0 + 20 + stall - 1).isEmpty)
        let open = CoordinatorObligations.open(board: b, deadLetters: [], mateRun: nil, now: t0 + 20 + stall)
        XCTAssertEqual(open.map(\.id), ["inbox-\(item.id)"])
        XCTAssertEqual(open.first?.action, .resendDigest)
        XCTAssertEqual(open.first?.kind, .untriagedInbox(itemID: item.id, runFailed: false))
        XCTAssertEqual(CoordinatorObligations.summary(open), "1 untriaged")

        var never = item
        never.digestedAt = nil
        b.inbox = [never]
        XCTAssertEqual(CoordinatorObligations.open(board: b, deadLetters: [], mateRun: nil, now: t0 + stall).first?.detail,
                       "Not sent to the captain yet, filed 10m ago")
    }

    func testFailedCaptainRunMakesTheItemAnObligationAtOnce() {
        var b = board()
        let item = InboxItem(kind: .action, summary: "Merge it", detail: "d", createdAt: t0, digestedAt: t0 + 20)
        b.inbox = [item]
        let failed = InboxActions.LatestRun(active: false, endedAt: t0 + 40, completed: false)
        let open = CoordinatorObligations.open(board: b, deadLetters: [], mateRun: failed, now: t0 + 60)
        XCTAssertEqual(open.first?.kind, .untriagedInbox(itemID: item.id, runFailed: true))
        XCTAssertEqual(open.first?.detail, "The captain's run failed after it got this")

        let before = InboxActions.LatestRun(active: false, endedAt: t0 + 10, completed: false)
        XCTAssertTrue(CoordinatorObligations.open(board: b, deadLetters: [], mateRun: before, now: t0 + 60).isEmpty,
                      "A run that failed before the item arrived says nothing about it")
        let running = InboxActions.LatestRun(active: true, endedAt: nil, completed: false)
        XCTAssertTrue(CoordinatorObligations.open(board: b, deadLetters: [], mateRun: running, now: t0 + 60).isEmpty)
    }

    func testReviewedHeldResolvedAndUntriagedBoardsOweNothing() {
        let late = t0 + 3600
        var reviewed = InboxItem(kind: .decision, summary: "r", detail: "d", createdAt: t0, digestedAt: t0)
        reviewed.reviewedAt = t0 + 30
        var held = InboxItem(kind: .decision, summary: "h", detail: "d", createdAt: t0, digestedAt: t0)
        held.discussedAt = t0 + 30
        var resolved = InboxItem(kind: .decision, summary: "x", detail: "d", createdAt: t0, digestedAt: t0)
        resolved.resolvedAt = t0 + 30
        var b = board()
        b.inbox = [reviewed, held, resolved]
        XCTAssertTrue(CoordinatorObligations.open(board: b, deadLetters: [], mateRun: nil, now: late).isEmpty)

        var solo = board(minion: false)
        solo.inbox = [InboxItem(kind: .decision, summary: "s", detail: "d", createdAt: t0)]
        XCTAssertTrue(CoordinatorObligations.open(board: solo, deadLetters: [], mateRun: nil, now: late).isEmpty,
                      "No captain triage on this board: the user is notified by the clock instead")

        var done = board()
        done.inbox = [InboxItem(kind: .decision, summary: "s", detail: "d", createdAt: t0, digestedAt: t0)]
        done.completedAt = t0
        XCTAssertTrue(CoordinatorObligations.open(board: done, deadLetters: [deadLetter("n-1")], mateRun: nil, now: late).isEmpty)
    }

    func testMissionDecisionsWaitingOnTheUserAreNotObligations() {
        var b = board()
        var mission = Mission(title: "Offline mode", goal: "g")
        mission.phase = .planning
        mission.questions = [MissionQuestion(question: "Sync on cellular?", askedAt: t0)]
        b.missions = [mission]
        XCTAssertEqual(b.inboxNeedsUserCount, 1, "The sidebar badge counts it")
        XCTAssertTrue(CoordinatorObligations.open(board: b, deadLetters: [], mateRun: nil, now: t0 + 86_400).isEmpty,
                      "so the pill doesn't count it again")
    }
}
