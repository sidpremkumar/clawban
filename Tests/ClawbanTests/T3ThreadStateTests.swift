import XCTest
@testable import Clawban

final class T3ThreadStateTests: XCTestCase {
    private func run(_ o: Int, _ s: String, held: Bool = false, started: Bool = true, done: Double? = nil,
                     silent: Bool = false) -> T3ThreadState.Run {
        .init(ordinal: o, status: s, queueHeld: held, started: started,
              completedAt: done.map { Date(timeIntervalSince1970: $0) }, silent: silent)
    }

    func testNoRunsIsIdle() { XCTAssertEqual(T3ThreadState.status(of: []), "idle") }

    func testLatestRunWins() {
        XCTAssertEqual(T3ThreadState.status(of: [run(1, "completed"), run(2, "interrupted")]), "interrupted")
        XCTAssertEqual(T3ThreadState.status(of: [run(1, "failed"), run(2, "completed")]), "completed")
    }

    func testLiveRunBeatsLaterQueuedOne() {
        XCTAssertEqual(T3ThreadState.status(of: [run(1, "running"), run(2, "queued")]), "running")
        XCTAssertEqual(T3ThreadState.status(of: [run(1, "waiting"), run(2, "queued")]), "waiting")
    }

    func testHeldQueuedRunIsSkipped() {
        XCTAssertEqual(T3ThreadState.status(of: [run(1, "completed"), run(2, "queued", held: true)]), "completed")
        XCTAssertEqual(T3ThreadState.status(of: [run(1, "completed"), run(2, "queued")]), "queued")
    }

    func testSilentIdleCompactionRunsAreIgnored() {
        XCTAssertEqual(T3ThreadState.status(of: [run(1, "completed"), run(2, "running", silent: true)]), "completed")
    }

    func testCancelledBeforeStartIsSkippedWhenAnEarlierRunOutlivedIt() {
        // A steered queued message: run 2 was cancelled before it started, run 1 kept going past that.
        let runs = [run(1, "completed", done: 200), run(2, "cancelled", started: false, done: 100)]
        XCTAssertEqual(T3ThreadState.status(of: runs), "completed")
        let alone = [run(1, "completed", done: 50), run(2, "cancelled", started: false, done: 100)]
        XCTAssertEqual(T3ThreadState.status(of: alone), "cancelled")
    }

    func testUnknownStatusFallsBackToTheCLI() {
        XCTAssertNil(T3ThreadState.status(of: [run(1, "exploded")]))
    }

    func testMissingDatabaseReadsNil() {
        XCTAssertNil(T3ThreadState.snapshot(threadID: "x", dbPath: "/nonexistent/statev2.sqlite"))
    }

    private func snap(_ status: AgentStatus) -> T3ThreadSnapshot {
        T3ThreadSnapshot(threadID: "t", status: status, pendingRequestCount: 0, pullRequests: [])
    }

    func testReaderUsesTheDatabaseAndOnlyChecksTheCLIEveryFiveMinutes() async throws {
        let reader = T3ThreadReader()
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        var cliCalls = 0
        let cli: (String) async throws -> T3ThreadSnapshot = { _ in cliCalls += 1; return self.snap(.completed) }
        let db: (String) -> T3ThreadSnapshot? = { _ in self.snap(.completed) }
        _ = try await reader.read(threadID: "t", now: t0, database: db, cli: cli)
        XCTAssertEqual(cliCalls, 1, "The first read is cross-checked")
        _ = try await reader.read(threadID: "t", now: t0 + 10, database: db, cli: cli)
        _ = try await reader.read(threadID: "t", now: t0 + 200, database: db, cli: cli)
        XCTAssertEqual(cliCalls, 1, "Reads in between use the database")
        _ = try await reader.read(threadID: "t", now: t0 + 301, database: db, cli: cli)
        XCTAssertEqual(cliCalls, 2)
        XCTAssertEqual(reader.disagreements, 0)
    }

    /// The database has no message text: a run that just ended must be read from the CLI, or the "agent finished" event
    /// quotes whatever the agent said at the last CLI read (PLA-1825: "I'm checking one detail before writing the plan"
    /// instead of the plan).
    func testReaderReadsTheCLIWhenTheStatusChanges() async throws {
        let reader = T3ThreadReader()
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        var status = AgentStatus.running
        var cliCalls = 0
        let cli: (String) async throws -> T3ThreadSnapshot = { _ in
            cliCalls += 1
            var s = self.snap(status)
            s.lastAssistantMessage = status == .running ? "Checking one detail first." : "Here's the plan."
            return s
        }
        let db: (String) -> T3ThreadSnapshot? = { _ in self.snap(status) }
        _ = try await reader.read(threadID: "t", now: t0, database: db, cli: cli)
        _ = try await reader.read(threadID: "t", now: t0 + 10, database: db, cli: cli)
        XCTAssertEqual(cliCalls, 1, "Same status: the database")
        status = .completed
        let ended = try await reader.read(threadID: "t", now: t0 + 20, database: db, cli: cli)
        XCTAssertEqual(cliCalls, 2, "The run ended: the CLI, for the message it ended on")
        XCTAssertEqual(ended.lastAssistantMessage, "Here's the plan.")
        _ = try await reader.read(threadID: "t", now: t0 + 30, database: db, cli: cli)
        XCTAssertEqual(cliCalls, 2, "Still completed: back to the database")
    }

    func testALastingDisagreementDoesNotReadTheCLIEveryPoll() async throws {
        let reader = T3ThreadReader()
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        var cliCalls = 0
        let cli: (String) async throws -> T3ThreadSnapshot = { _ in cliCalls += 1; return self.snap(.running) }
        let db: (String) -> T3ThreadSnapshot? = { _ in self.snap(.completed) }
        _ = try await reader.read(threadID: "t", now: t0, database: db, cli: cli)
        _ = try await reader.read(threadID: "t", now: t0 + 10, database: db, cli: cli)
        XCTAssertEqual(cliCalls, 1)
    }

    func testReaderFallsBackToTheCLIAndTrustsItOnDisagreement() async throws {
        let reader = T3ThreadReader()
        let t0 = Date(timeIntervalSince1970: 1_000_000)
        let cli: (String) async throws -> T3ThreadSnapshot = { _ in self.snap(.running) }
        let none = try await reader.read(threadID: "a", now: t0, database: { _ in nil }, cli: cli)
        XCTAssertEqual(none.status, .running, "No database answer: the CLI's")
        let wrong = try await reader.read(threadID: "b", now: t0, database: { _ in self.snap(.completed) }, cli: cli)
        XCTAssertEqual(wrong.status, .running, "A disagreement trusts the CLI")
        XCTAssertEqual(reader.disagreements, 1)
    }
}
