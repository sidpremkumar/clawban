import Foundation
import SQLite3

/// A thread's queued turns (messages sent while it was busy), read read-only from T3's state database. This is T3's
/// own queue, so it holds everything waiting on the thread: what the user typed in Clawban or in T3, Clawban's event
/// messages to a captain, and what a captain or minion sent an agent. Each can be steered in, sent now or taken back.
enum T3QueuedRuns {
    struct Run: Equatable, Identifiable {
        var runID: String
        /// The queued message's text, when T3 has recorded it.
        var text: String?
        /// An automatic delivery (a delegated task finishing, a T3 notification): T3 won't steer it in or start it early.
        var automatic = false

        var id: String { runID }

        /// One of Clawban's `[Clawban] …` event messages to a captain or minion.
        var isClawbanEvent: Bool { text?.hasPrefix("[Clawban]") == true }
    }

    /// What the thread is running and what waits behind it.
    struct Snapshot: Equatable {
        var queued: [Run] = []
        /// The run a steer goes into or a send-now interrupts. Nil when the thread is idle.
        var activeRunID: String?
    }

    /// Run statuses T3 counts as in progress (`isActiveRun`); an interrupt or steer targets one of these.
    static let activeStatuses = ["preparing", "starting", "running", "waiting"]

    /// The thread's queued runs (oldest first) and its active run. Missing or unreadable database: empty. Never writes.
    static func snapshot(threadID: String, dbPath: String = T3Client.stateDBPath) -> Snapshot {
        guard let lease = T3Database.acquire(dbPath) else { return Snapshot() }
        defer { lease.release() }
        // The text is on the message (`projection_messages`): a queued run has no user_message turn item until it starts.
        let queuedSQL = """
            SELECT r.run_id,
                   COALESCE(json_extract(m.payload_json, '$.text'),
                            (SELECT json_extract(t.payload_json, '$.text') FROM orchestration_v2_projection_turn_items t
                             WHERE t.thread_id = r.thread_id AND t.type = 'user_message'
                               AND json_extract(t.payload_json, '$.messageId') = json_extract(r.payload_json, '$.userMessageId')
                             LIMIT 1)),
                   (json_extract(m.payload_json, '$.notification') IS NOT NULL
                    OR json_extract(m.payload_json, '$.delegatedCompletion') IS NOT NULL)
            FROM orchestration_v2_projection_runs r
            LEFT JOIN orchestration_v2_projection_messages m ON m.message_id = json_extract(r.payload_json, '$.userMessageId')
            WHERE r.thread_id = ?1 AND r.status = 'queued'
            ORDER BY COALESCE(json_extract(r.payload_json, '$.queuePosition'), 1e9), r.ordinal
            """
        var out = Snapshot()
        query(lease.db, queuedSQL, threadID) { stmt in
            guard let id = sqlite3_column_text(stmt, 0) else { return }
            out.queued.append(Run(runID: String(cString: id), text: sqlite3_column_text(stmt, 1).map { String(cString: $0) },
                                  automatic: sqlite3_column_int(stmt, 2) != 0))
        }
        let statuses = activeStatuses.map { "'\($0)'" }.joined(separator: ",")
        query(lease.db, """
            SELECT run_id FROM orchestration_v2_projection_runs
            WHERE thread_id = ?1 AND status IN (\(statuses)) ORDER BY ordinal DESC LIMIT 1
            """, threadID) { stmt in
            out.activeRunID = sqlite3_column_text(stmt, 0).map { String(cString: $0) }
        }
        return out
    }

    private static func query(_ db: OpaquePointer?, _ sql: String, _ threadID: String, row: (OpaquePointer?) -> Void) {
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return }
        defer { sqlite3_finalize(stmt) }
        sqlite3_bind_text(stmt, 1, threadID, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        while sqlite3_step(stmt) == SQLITE_ROW { row(stmt) }
    }

    /// The newest queued run carrying `message` (what was just sent), so it can be pushed through right away.
    static func newest(matching message: String, in runs: [Run]) -> Run? {
        let want = message.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !want.isEmpty else { return nil }
        return runs.last { $0.text?.trimmingCharacters(in: .whitespacesAndNewlines) == want }
            ?? runs.last { $0.text?.trimmingCharacters(in: .whitespacesAndNewlines).hasPrefix(want) == true }
    }

    // MARK: Steer, send now

    enum Push: String {
        /// Into the running turn, like T3's "Send now" on a queued message: the agent reads it between steps.
        case steer
        /// Stop the running turn and start this message as the next one, ahead of anything else queued.
        case interrupt
    }

    /// The T3 commands that push queued run `runID` through now. Idle thread: just start it. Pure, tested.
    ///
    /// T3 won't start a queued run while another is active, so an interrupt first moves the run to the head of the
    /// queue, then stops the active run; T3 starts the head of the queue once the stop lands (`T3Server.push` starts
    /// it itself if T3 doesn't).
    static func commands(_ push: Push, threadID: String, runID: String, snapshot: Snapshot) -> [[String: Any]] {
        guard let active = snapshot.activeRunID else {
            return [T3Server.startQueuedCommand(threadID: threadID, runID: runID)]
        }
        switch push {
        case .steer:
            return [T3Server.promoteToSteerCommand(threadID: threadID, queuedRunID: runID, targetRunID: active)]
        case .interrupt:
            var out: [[String: Any]] = []
            if let head = snapshot.queued.first?.runID, head != runID {
                out.append(T3Server.reorderQueuedCommand(threadID: threadID, runID: runID, beforeRunID: head))
            }
            out.append(T3Server.interruptCommand(threadID: threadID, runID: active))
            return out
        }
    }
}
