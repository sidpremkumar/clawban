import XCTest
@testable import Clawban

/// After an update a board's agents wake lazily, when the board is shown; an agent that lost its Clawban MCP server
/// is restarted.
@MainActor
final class RestartSessionsTests: XCTestCase {
    final class Calls: @unchecked Sendable {
        private let lock = NSLock()
        private var items: [String] = []
        func add(_ s: String) { lock.lock(); items.append(s); lock.unlock() }
        var all: [String] { lock.lock(); defer { lock.unlock() }; return items }
        func reset() { lock.lock(); items = []; lock.unlock() }
    }

    final class Clock: @unchecked Sendable { var now = Date(timeIntervalSince1970: 3_000_000) }

    struct Fixture {
        var store: AppStore
        var monitor: AgentMonitor
        var calls: Calls   // "restart:<thread>" and "send:<thread>", in order
        var clock: Clock
        var boardA: UUID
        var boardB: UUID
    }

    private func fixture() -> Fixture {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-restart-\(UUID()).json")
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        let a = store.addBoard(Board(name: "A", columns: Board.personalColumns()))
        store.setMate(MateLink(threadID: "a-mate"), for: a.id)
        store.setMinion(MateLink(threadID: "a-minion"), for: a.id)
        let b = store.addBoard(Board(name: "B", columns: Board.personalColumns()))
        store.setMate(MateLink(threadID: "b-mate"), for: b.id)
        store.selectedBoardID = a.id
        let m = AgentMonitor(store: store)
        let calls = Calls(), clock = Clock()
        m.now = { clock.now }
        m.canMessageThreads = { true }
        m.canSettle = { true }
        m.currentBuild = "100"
        m.restartDefaults = UserDefaults(suiteName: "claw-restart-\(UUID())")!
        m.restartThread = { id in calls.add("restart:\(id)"); return 1 }
        m.sendToThread = { id, text in calls.add("send:\(id)") }
        m.recentTranscript = { _ in [] }
        return Fixture(store: store, monitor: m, calls: calls, clock: clock, boardA: a.id, boardB: b.id)
    }

    func testDetachCommandShape() {
        let c = T3Server.detachSessionCommand(threadID: "th-1", providerSessionID: "ps-1", commandID: "c1")
        XCTAssertEqual(c["type"] as? String, "provider-session.detach")
        XCTAssertEqual(c["threadId"] as? String, "th-1")
        XCTAssertEqual(c["providerSessionId"] as? String, "ps-1")
        XCTAssertEqual(c["reason"] as? String, "client-requested")
        XCTAssertNoThrow(try T3Server.dispatchFrame(command: c, requestID: "1"))
    }

    // MARK: Lazy wake-ups

    func testInstructionUpdatesGoOnlyToTheShownBoardAndTheOthersWaitTheirTurn() async {
        let f = fixture()
        await f.monitor.sendInstructionUpdates()
        let sends = f.calls.all.filter { $0.hasPrefix("send:") }
        XCTAssertEqual(Set(sends), ["send:a-mate", "send:a-minion"])
        XCTAssertEqual(f.store.board(f.boardA)?.mate?.instructionsVersion, MateUpdates.currentVersion)
        XCTAssertNil(f.store.board(f.boardB)?.mate?.instructionsVersion, "A hidden board keeps its old version")

        // Switching boards runs the check at once, without waiting for the interval.
        f.store.selectedBoardID = f.boardB
        await f.monitor.sendInstructionUpdates()
        XCTAssertEqual(f.calls.all.filter { $0.hasPrefix("send:") }.suffix(1), ["send:b-mate"])
        XCTAssertEqual(f.store.board(f.boardB)?.mate?.instructionsVersion, MateUpdates.currentVersion)
    }

    func testStaleSessionsRestartOncePerBuildBeforeTheInstructionMessage() async {
        let f = fixture()
        await f.monitor.sendInstructionUpdates()
        XCTAssertEqual(f.calls.all, ["restart:a-mate", "restart:a-minion", "send:a-mate", "send:a-minion"])
        XCTAssertFalse(f.calls.all.contains("restart:b-mate"), "Hidden boards aren't restarted")

        // Back to A later: already restarted for this build.
        f.store.selectedBoardID = f.boardB
        await f.monitor.sendInstructionUpdates()
        f.store.selectedBoardID = f.boardA
        await f.monitor.sendInstructionUpdates()
        XCTAssertEqual(f.calls.all.filter { $0 == "restart:a-mate" }.count, 1)
        XCTAssertEqual(f.calls.all.filter { $0 == "restart:b-mate" }.count, 1)

        // A new build restarts again, once.
        f.monitor.currentBuild = "101"
        f.store.selectedBoardID = f.boardB
        await f.monitor.sendInstructionUpdates()
        f.store.selectedBoardID = f.boardA
        await f.monitor.sendInstructionUpdates()
        XCTAssertEqual(f.calls.all.filter { $0 == "restart:a-mate" }.count, 2)
    }

    func testNoRestartWithoutAToken() async {
        let f = fixture()
        f.monitor.canSettle = { false }
        let n = await f.monitor.restartStaleSessions(of: f.store.board(f.boardA)!)
        XCTAssertEqual(n, 0)
        XCTAssertTrue(f.calls.all.isEmpty)
    }

    // MARK: Lost connection detection

    func testMatchesTheRealErrorStrings() {
        XCTAssertTrue(ClawbanConnection.isLost("MCP server \"clawban\" connection timed out after 30000ms"))
        XCTAssertTrue(ClawbanConnection.isLost(#"{"failed_mcp_servers":[{"error":"MCP server \"clawban\" connection timed out after 30000ms","errorCode":"x"}]}"#))
        XCTAssertTrue(ClawbanConnection.isLost(#"{"failed_mcp_servers":[{"name":"clawban","error":"boom"}]}"#))
        XCTAssertTrue(ClawbanConnection.isLost(#"{"failed_mcp_servers":[{"name":\"clawban\","error":"boom"}]}"#))
        XCTAssertTrue(ClawbanConnection.isLost("MCP server \"clawban\" failed to start"))
    }

    func testIgnoresOtherServersAndOrdinaryText() {
        XCTAssertFalse(ClawbanConnection.isLost("MCP server \"vitalize\" connection timed out after 30000ms"))
        XCTAssertFalse(ClawbanConnection.isLost(#"{"failed_mcp_servers":[{"name":"vitalize"}],"other":"clawban"}"#))
        XCTAssertFalse(ClawbanConnection.isLost("The clawban board timed out waiting for CI, which failed."))
        XCTAssertFalse(ClawbanConnection.isLost("MCP server \"clawban\" connected"))
    }

    nonisolated static func item(_ n: Int, _ text: String, at: Date, tool: Bool = true) -> TranscriptItem {
        let stamp = ISO8601DateFormatter().string(from: at)
        let kind: TranscriptItem.Kind = tool
            ? .tool(TranscriptTool(kind: .mcp, summary: "ToolSearch", input: nil, output: text, page: nil))
            : .message(isUser: false, text: text, images: [], fromAgent: false)
        return TranscriptItem(id: "i\(n)", ordinal: n, status: .completed, streaming: false, updatedAt: stamp, kind: kind)
    }

    func testOnlyItemsNewerThanTheLastRestartCount() {
        let t0 = Date(timeIntervalSince1970: 3_000_000)
        let failure = "MCP server \"clawban\" connection timed out after 30000ms"
        let items = [Self.item(1, failure, at: t0), Self.item(2, "fine", at: t0 + 100, tool: false)]
        XCTAssertTrue(ClawbanConnection.lostIn(items))
        XCTAssertTrue(ClawbanConnection.lostIn(items, since: t0 - 10))
        XCTAssertFalse(ClawbanConnection.lostIn(items, since: t0 + 50))
        XCTAssertTrue(ClawbanConnection.lostIn([Self.item(3, failure, at: t0, tool: false)]), "Assistant text counts")
    }

    // MARK: Auto-restart

    func testAutoRestartDetachesThenMessagesAndRespectsTheCooldown() async {
        let f = fixture()
        let failure = "MCP server \"clawban\" connection timed out after 30000ms"
        let failedAt = f.clock.now - 30
        f.monitor.recentTranscript = { id in id == "a-mate" ? [Self.item(1, failure, at: failedAt)] : [] }
        await f.monitor.recoverLostConnections()
        XCTAssertEqual(f.calls.all, ["restart:a-mate", "send:a-mate"])

        // The same failure is older than the restart now; and the cooldown holds anyway.
        f.clock.now += 70
        await f.monitor.recoverLostConnections()
        XCTAssertEqual(f.calls.all.count, 2)

        // A fresh failure within the cooldown still waits.
        let again = f.clock.now - 5
        f.monitor.recentTranscript = { id in id == "a-mate" ? [Self.item(2, failure, at: again)] : [] }
        f.clock.now += 70
        await f.monitor.recoverLostConnections()
        XCTAssertEqual(f.calls.all.count, 2, "At most one auto-restart per 10 minutes")

        // After the cooldown a failure newer than the last restart restarts again.
        f.clock.now += AgentMonitor.autoRestartCooldown
        f.monitor.recentTranscript = { id in id == "a-mate" ? [Self.item(3, failure, at: f.clock.now - 5)] : [] }
        await f.monitor.recoverLostConnections()
        XCTAssertEqual(f.calls.all.count, 4)
    }

    func testAutoRestartIgnoresFailuresOlderThanTheLastRestart() async {
        let f = fixture()
        let failure = "MCP server \"clawban\" connection timed out after 30000ms"
        let old = f.clock.now - 5000
        // The board was shown (restart recorded now), so a failure from before it is stale.
        await f.monitor.restartStaleSessions(of: f.store.board(f.boardA)!)
        f.calls.reset()
        f.clock.now += 1000
        f.monitor.recentTranscript = { id in id == "a-mate" ? [Self.item(1, failure, at: old)] : [] }
        await f.monitor.recoverLostConnections()
        XCTAssertTrue(f.calls.all.isEmpty)
    }

    func testAutoRestartCapsAtThreePerDay() async {
        let f = fixture()
        let failure = "MCP server \"clawban\" connection timed out after 30000ms"
        for _ in 0..<5 {
            f.clock.now += AgentMonitor.autoRestartCooldown + 60
            let at = f.clock.now - 5
            f.monitor.recentTranscript = { id in id == "a-mate" ? [Self.item(1, failure, at: at)] : [] }
            await f.monitor.recoverLostConnections()
        }
        XCTAssertEqual(f.calls.all.filter { $0 == "restart:a-mate" }.count, 3)
    }
}
