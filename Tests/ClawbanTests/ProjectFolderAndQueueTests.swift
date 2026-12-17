import XCTest
import SQLite3
@testable import Clawban

final class ProjectFolderAndQueueTests: XCTestCase {
    private func link(folder: Bool?) -> T3Link {
        var l = T3Link(projectID: "p", projectTitle: "P", workspaceRoot: "/tmp/p")
        l.projectFolder = folder
        return l
    }

    func testWorktreeChoice() {
        let repo: (String) -> Bool = { _ in true }, notRepo: (String) -> Bool = { _ in false }
        XCTAssertTrue(AgentMonitor.usesWorktree(requested: nil, link: link(folder: nil), isRepo: repo))
        XCTAssertFalse(AgentMonitor.usesWorktree(requested: nil, link: link(folder: true), isRepo: repo))
        XCTAssertTrue(AgentMonitor.usesWorktree(requested: true, link: link(folder: true), isRepo: repo))
        XCTAssertFalse(AgentMonitor.usesWorktree(requested: false, link: link(folder: nil), isRepo: repo))
        // Not a git repo: never a worktree, whatever was asked.
        XCTAssertFalse(AgentMonitor.usesWorktree(requested: true, link: link(folder: nil), isRepo: notRepo))
    }

    func testOldStoreLinksStillUseWorktrees() throws {
        let json = #"{"projectID":"p","projectTitle":"P","workspaceRoot":"/x","baseBranch":"main","autoMoveCards":true}"#
        let l = try JSONDecoder().decode(T3Link.self, from: Data(json.utf8))
        XCTAssertNil(l.projectFolder)
        XCTAssertTrue(l.usesWorktrees)
    }

    func testCancelCommandShape() {
        let c = T3Server.cancelQueuedCommand(threadID: "t1", runID: "r1", commandID: "c1")
        XCTAssertEqual(c["type"] as? String, "queued-run.cancel")
        XCTAssertEqual(c["threadId"] as? String, "t1")
        XCTAssertEqual(c["runId"] as? String, "r1")
        XCTAssertEqual(c["commandId"] as? String, "c1")
    }

    func testStopCommandHoldsTheQueue() {
        let c = T3Server.interruptCommand(threadID: "t1", runID: "r1", reason: "Stopped by the user", holdQueue: true, commandID: "c1")
        XCTAssertEqual(c["type"] as? String, "run.interrupt")
        XCTAssertEqual(c["runId"] as? String, "r1")
        XCTAssertEqual(c["holdQueue"] as? Bool, true)
        XCTAssertNil(T3Server.interruptCommand(threadID: "t1", runID: "r1")["holdQueue"])
    }

    func testNewestMatchingFindsTheJustSentMessage() {
        let runs = [T3QueuedRuns.Run(runID: "a", text: "from T3"), .init(runID: "b", text: "one"),
                    .init(runID: "c", text: "one\n"), .init(runID: "d", text: nil)]
        XCTAssertEqual(T3QueuedRuns.newest(matching: "one", in: runs)?.runID, "c")
        XCTAssertEqual(T3QueuedRuns.newest(matching: "from", in: runs)?.runID, "a", "Prefix when no exact match")
        XCTAssertNil(T3QueuedRuns.newest(matching: "missing", in: runs))
        XCTAssertNil(T3QueuedRuns.newest(matching: "  ", in: runs))
    }

    func testPushCommands() {
        let queued = [T3QueuedRuns.Run(runID: "q1", text: "a"), .init(runID: "q2", text: "b")]
        let busy = T3QueuedRuns.Snapshot(queued: queued, activeRunID: "r0")

        let steer = T3QueuedRuns.commands(.steer, threadID: "t", runID: "q2", snapshot: busy)
        XCTAssertEqual(steer.map { $0["type"] as? String }, ["queued-message.promote-to-steer"])
        XCTAssertEqual(steer[0]["queuedRunId"] as? String, "q2")
        XCTAssertEqual(steer[0]["targetRunId"] as? String, "r0")
        XCTAssertEqual(steer[0]["threadId"] as? String, "t")

        // Not first in line: moved to the head, then the running turn is stopped so T3 starts it next.
        let jump = T3QueuedRuns.commands(.interrupt, threadID: "t", runID: "q2", snapshot: busy)
        XCTAssertEqual(jump.map { $0["type"] as? String }, ["queued-run.reorder", "run.interrupt"])
        XCTAssertEqual(jump[0]["runId"] as? String, "q2")
        XCTAssertEqual(jump[0]["beforeRunId"] as? String, "q1")
        XCTAssertEqual(jump[1]["runId"] as? String, "r0")
        XCTAssertNil(jump[1]["holdQueue"], "The queue must carry on to the message")

        let head = T3QueuedRuns.commands(.interrupt, threadID: "t", runID: "q1", snapshot: busy)
        XCTAssertEqual(head.map { $0["type"] as? String }, ["run.interrupt"])

        // Idle thread: just start it, whichever way.
        let idle = T3QueuedRuns.Snapshot(queued: queued, activeRunID: nil)
        for push in [T3QueuedRuns.Push.steer, .interrupt] {
            let c = T3QueuedRuns.commands(push, threadID: "t", runID: "q2", snapshot: idle)
            XCTAssertEqual(c.map { $0["type"] as? String }, ["queued-run.start"])
            XCTAssertEqual(c[0]["runId"] as? String, "q2")
        }
        for c in jump + steer { XCTAssertNoThrow(try T3Server.dispatchFrame(command: c, requestID: "1")) }
    }

    func testReorderToTheBackSendsNull() throws {
        let c = T3Server.reorderQueuedCommand(threadID: "t", runID: "q", beforeRunID: nil, commandID: "c")
        XCTAssertTrue(c["beforeRunId"] is NSNull)
        XCTAssertTrue(try T3Server.dispatchFrame(command: c, requestID: "1").contains("\"beforeRunId\":null"))
    }

    /// The queue is T3's: every queued run on the thread, with its text from the message (a queued run has no turn
    /// item yet), in queue order, and the active run to steer into.
    func testSnapshotReadsT3sQueue() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let path = dir.appendingPathComponent("state.sqlite").path
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(path, &db), SQLITE_OK)
        sqlite3_exec(db, """
            CREATE TABLE orchestration_v2_projection_runs (run_id TEXT, thread_id TEXT, ordinal INTEGER, status TEXT, payload_json TEXT);
            CREATE TABLE orchestration_v2_projection_messages (message_id TEXT, thread_id TEXT, payload_json TEXT);
            CREATE TABLE orchestration_v2_projection_turn_items (thread_id TEXT, type TEXT, payload_json TEXT);
            INSERT INTO orchestration_v2_projection_runs VALUES ('r1', 'm', 1, 'completed', '{"userMessageId":"u1"}');
            INSERT INTO orchestration_v2_projection_runs VALUES ('r2', 'm', 2, 'running', '{"userMessageId":"u2"}');
            INSERT INTO orchestration_v2_projection_runs VALUES ('r4', 'm', 4, 'queued', '{"userMessageId":"u4","queuePosition":1}');
            INSERT INTO orchestration_v2_projection_runs VALUES ('r3', 'm', 3, 'queued', '{"userMessageId":"u3","queuePosition":2}');
            INSERT INTO orchestration_v2_projection_runs VALUES ('r5', 'm', 5, 'queued', '{"userMessageId":"u5","queuePosition":3}');
            INSERT INTO orchestration_v2_projection_runs VALUES ('x1', 'other', 1, 'queued', '{"userMessageId":"x"}');
            INSERT INTO orchestration_v2_projection_messages VALUES ('u3', 'm', '{"text":"[Clawban] PLA-1: agent finished"}');
            INSERT INTO orchestration_v2_projection_messages VALUES ('u4', 'm', '{"text":"typed in T3","createdBy":"user"}');
            INSERT INTO orchestration_v2_projection_messages VALUES ('u5', 'm', '{"text":"task done","delegatedCompletion":{"parentRunId":"r1"}}');
            """, nil, nil, nil)
        sqlite3_close(db)

        let snap = T3QueuedRuns.snapshot(threadID: "m", dbPath: path)
        XCTAssertEqual(snap.activeRunID, "r2")
        XCTAssertEqual(snap.queued.map(\.runID), ["r4", "r3", "r5"], "Queue order, not run order")
        XCTAssertEqual(snap.queued.map(\.text), ["typed in T3", "[Clawban] PLA-1: agent finished", "task done"])
        XCTAssertEqual(snap.queued.map(\.isClawbanEvent), [false, true, false])
        XCTAssertEqual(snap.queued.map(\.automatic), [false, false, true])

        XCTAssertEqual(T3QueuedRuns.snapshot(threadID: "none", dbPath: path), T3QueuedRuns.Snapshot())
        XCTAssertEqual(T3QueuedRuns.snapshot(threadID: "m", dbPath: dir.appendingPathComponent("missing").path),
                       T3QueuedRuns.Snapshot())
    }
}
