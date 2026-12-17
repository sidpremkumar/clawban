import XCTest
@testable import Clawban

/// After an update, mates and minions get a fresh agent session so they see the current MCP tools.
@MainActor
final class RestartSessionsTests: XCTestCase {
    private final class Calls: @unchecked Sendable {
        private let lock = NSLock()
        private var items: [String] = []
        func add(_ s: String) { lock.lock(); items.append(s); lock.unlock() }
        var all: [String] { lock.lock(); defer { lock.unlock() }; return items }
    }

    private func monitor(calls: Calls, configure: (AppStore) -> Void) -> AgentMonitor {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-restart-\(UUID()).json")
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        let store = AppStore(fileURL: url)
        configure(store)
        let m = AgentMonitor(store: store)
        m.restartThread = { id in calls.add(id); return 1 }
        return m
    }

    func testDetachCommandShape() {
        let c = T3Server.detachSessionCommand(threadID: "th-1", providerSessionID: "ps-1", commandID: "c1")
        XCTAssertEqual(c["type"] as? String, "provider-session.detach")
        XCTAssertEqual(c["threadId"] as? String, "th-1")
        XCTAssertEqual(c["providerSessionId"] as? String, "ps-1")
        XCTAssertEqual(c["reason"] as? String, "client-requested")
        XCTAssertNoThrow(try T3Server.dispatchFrame(command: c, requestID: "1"))
    }

    func testRestartsMateAndMinionOfOpenBoardsOnly() async {
        let calls = Calls()
        let m = monitor(calls: calls) { store in
            var open = Board(name: "Open", columns: Board.personalColumns())
            open.mate = MateLink(threadID: "mate-1")
            open.minion = MateLink(threadID: "minion-1")
            store.addBoard(open)
            var done = Board(name: "Done", columns: Board.personalColumns())
            done.mate = MateLink(threadID: "mate-2")
            done.completedAt = .now
            store.addBoard(done)
        }
        let n = await m.restartCoordinatorSessions()
        XCTAssertEqual(n, 2)
        XCTAssertEqual(Set(calls.all), ["mate-1", "minion-1"])
    }

    func testRestartsOncePerBuild() async {
        let calls = Calls()
        let m = monitor(calls: calls) { store in
            var b = Board(name: "Open", columns: Board.personalColumns())
            b.mate = MateLink(threadID: "mate-1")
            store.addBoard(b)
        }
        m.canSettle = { true }
        let defaults = UserDefaults(suiteName: "claw-restart-\(UUID())")!
        await m.restartCoordinatorSessionsForNewBuild(defaults: defaults)
        await m.restartCoordinatorSessionsForNewBuild(defaults: defaults)
        XCTAssertEqual(calls.all, ["mate-1"])
    }
}
