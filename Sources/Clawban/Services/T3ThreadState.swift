import Foundation
import os
import SQLite3

/// A thread's state read straight from T3's state database, so polling doesn't launch `t3 thread show` (a whole
/// Electron process per call). Mirrors how T3's own CLI derives it (apps/server: `threadShellFromProjection`,
/// `threadDetail`, `latestUnheldRun`):
/// - status: the newest preparing/starting/running/waiting run, else the latest run that isn't a held queued run, a
///   cancelled-before-start run that was outlived, or a silent idle-compaction run; `idle` with no runs;
/// - pending requests: runtime requests still `pending`;
/// - branch, worktree, title, settled (`settledOverride`), PRs (minus `stack-dismissed`) and updatedAt: the thread payload.
/// Read-only. Nil when the thread isn't there, the database is unreadable or its shape isn't what's expected, and the
/// caller falls back to the CLI.
enum T3ThreadState {
    private static let activityStatuses: Set<String> = ["preparing", "starting", "running", "waiting"]
    private static let knownStatuses: Set<String> = [
        "preparing", "queued", "starting", "running", "waiting", "completed", "interrupted", "failed", "cancelled",
        "rolled_back",
    ]

    struct Run: Equatable {
        var ordinal: Int
        var status: String
        var queueHeld: Bool
        var started: Bool
        var completedAt: Date?
        var silent: Bool
    }

    /// The status T3 shows for a thread with these runs (see the type comment). Nil for a status this doesn't know.
    static func status(of allRuns: [Run]) -> String? {
        let runs = allRuns.filter { !$0.silent }
        if let live = runs.filter({ activityStatuses.contains($0.status) }).max(by: { $0.ordinal < $1.ordinal }) {
            return live.status
        }
        // latestUnheldRun
        func outlivedBeforeStart(_ run: Run) -> Bool {
            guard run.status == "cancelled", !run.started, let cancelledAt = run.completedAt else { return false }
            return runs.contains { earlier in
                earlier.ordinal < run.ordinal && earlier.status != "queued"
                    && (earlier.completedAt.map { $0 >= cancelledAt } ?? true)
            }
        }
        let latest = runs.filter { !($0.status == "queued" && $0.queueHeld) && !outlivedBeforeStart($0) }
            .max(by: { $0.ordinal < $1.ordinal })
        guard let latest else { return "idle" }
        return knownStatuses.contains(latest.status) ? latest.status : nil
    }

    static func snapshot(threadID: String, dbPath: String = T3Client.stateDBPath) -> T3ThreadSnapshot? {
        guard let lease = T3Database.acquire(dbPath) else { return nil }
        defer { lease.release() }
        let db = lease.db

        guard let payloadText = rows(db, """
            SELECT payload_json FROM orchestration_v2_projection_threads WHERE thread_id = ?1 AND deleted_at IS NULL
            """, threadID)?.first?.first ?? nil,
              let payload = (try? JSONSerialization.jsonObject(with: Data(payloadText.utf8))) as? [String: Any]
        else { return nil }

        guard let runRows = rows(db, """
            SELECT r.ordinal, r.status, json_extract(r.payload_json, '$.queueHeld'),
                   json_extract(r.payload_json, '$.startedAt'), r.completed_at,
                   (r.status != 'failed'
                    AND EXISTS (SELECT 1 FROM orchestration_v2_projection_messages m
                                WHERE m.message_id = json_extract(r.payload_json, '$.userMessageId')
                                  AND json_extract(m.payload_json, '$.idleCompaction') IS NOT NULL)
                    AND NOT EXISTS (SELECT 1 FROM orchestration_v2_projection_turn_items e
                                    WHERE e.thread_id = r.thread_id AND e.run_id = r.run_id
                                      AND e.type = 'compaction' AND e.status = 'failed'))
            FROM orchestration_v2_projection_runs r WHERE r.thread_id = ?1
            """, threadID) else { return nil }
        let runs = runRows.compactMap { c -> Run? in
            guard c.count == 6, let o = c[0].flatMap(Int.init), let s = c[1] else { return nil }
            return Run(ordinal: o, status: s, queueHeld: c[2] == "1" || c[2] == "true", started: c[3] != nil,
                       completedAt: c[4].flatMap(T3Visits.parse), silent: c[5] == "1")
        }
        guard runs.count == runRows.count, let statusText = status(of: runs) else { return nil }

        guard let pendingText = rows(db, """
            SELECT count(*) FROM orchestration_v2_projection_runtime_requests WHERE thread_id = ?1 AND status = 'pending'
            """, threadID)?.first?.first ?? nil, let pending = Int(pendingText) else { return nil }

        let prs = (payload["pullRequests"] as? [[String: Any]] ?? []).compactMap { p -> PullRequestRef? in
            guard (p["source"] as? String) != "stack-dismissed", let n = p["number"] as? Int, let url = p["url"] as? String
            else { return nil }
            return PullRequestRef(number: n, url: url, state: (p["snapshot"] as? [String: Any])?["state"] as? String,
                                  repository: p["repository"] as? String)
        }
        return T3ThreadSnapshot(
            threadID: threadID,
            link: nil,   // the monitor keeps the link it already has
            status: AgentStatus(rawValue: statusText) ?? .unknown,
            pendingRequestCount: pending,
            branch: payload["branch"] as? String,
            worktreePath: payload["worktreePath"] as? String,
            pullRequests: prs,
            lastAssistantMessage: nil,
            updatedAt: (payload["updatedAt"] as? String).flatMap(T3Visits.parse),
            settled: (payload["settledOverride"] as? String) == "settled",
            title: payload["title"] as? String,
            modelSelection: T3Models.parseThreadModelSelection(payload["modelSelection"] as? [String: Any]))
    }

    /// The thread's current model selection and any provider-reported model metadata, read straight from T3's state DB.
    struct ThreadModelState: Equatable, Sendable {
        var selection: T3ThreadModelSelection
        var reported: T3ThreadModelSelection? = nil
    }

    static func modelSelection(threadID: String, dbPath: String = T3Client.stateDBPath) -> ThreadModelState? {
        guard let lease = T3Database.acquire(dbPath) else { return nil }
        defer { lease.release() }
        let db = lease.db
        guard let row = rows(db, """
            SELECT json_extract(t.payload_json, '$.modelSelection'),
                   json_extract(pt.payload_json, '$.nativeMetadata.modelSelection')
            FROM orchestration_v2_projection_threads t
            LEFT JOIN orchestration_v2_projection_provider_threads pt
              ON pt.provider_thread_id = t.active_provider_thread_id
            WHERE t.thread_id = ?1 AND t.deleted_at IS NULL
            """, threadID)?.first,
              let selection = T3Models.parseThreadModelSelection(json: row[0]) else {
            return nil
        }
        let reported = row.count > 1 ? T3Models.parseThreadModelSelection(json: row[1]) : nil
        return ThreadModelState(selection: selection, reported: reported)
    }

    /// Whether two reads of the same thread agree on everything the monitor uses.
    static func agree(_ a: T3ThreadSnapshot, _ b: T3ThreadSnapshot) -> Bool {
        a.status == b.status && a.pendingRequestCount == b.pendingRequestCount && a.branch == b.branch
            && a.worktreePath == b.worktreePath && a.title == b.title && (a.settled ?? false) == (b.settled ?? false)
            && a.pullRequests.map { [String($0.number), $0.state ?? ""] } == b.pullRequests.map { [String($0.number), $0.state ?? ""] }
    }

    private static func rows(_ db: OpaquePointer?, _ sql: String, _ threadID: String) -> [[String?]]? {
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return nil }
        defer { sqlite3_finalize(stmt) }
        sqlite3_bind_text(stmt, 1, threadID, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        var out: [[String?]] = []
        while true {
            let rc = sqlite3_step(stmt)
            if rc == SQLITE_DONE { break }
            guard rc == SQLITE_ROW else { return nil }
            out.append((0..<sqlite3_column_count(stmt)).map { i in sqlite3_column_text(stmt, i).map { String(cString: $0) } })
        }
        return out
    }
}

/// Reads thread state for the monitor: the database first, the CLI when the database can't answer, and the CLI now and
/// then anyway to catch the database layout drifting (a disagreement is logged and the CLI's answer is used).
/// The database read has no message text, so the CLI is also read whenever the status changes: the events sent on a
/// change (finished, needs input) quote the agent's last message, which must be the one it ended on, not one from an
/// earlier read.
final class T3ThreadReader: @unchecked Sendable {
    static let shared = T3ThreadReader()
    static let crossCheckInterval: TimeInterval = 5 * 60
    private static let log = Logger(subsystem: "Clawban", category: "T3ThreadReader")

    private let lock = NSLock()
    private var lastCLI: [String: Date] = [:]
    private var lastStatus: [String: AgentStatus] = [:]
    private(set) var dbReads = 0
    private(set) var cliReads = 0
    private(set) var disagreements = 0

    func read(threadID: String, now: Date = .now,
              database: (String) -> T3ThreadSnapshot? = { T3ThreadState.snapshot(threadID: $0) },
              cli: (String) async throws -> T3ThreadSnapshot = { try await T3Client.show(threadID: $0) }) async throws -> T3ThreadSnapshot {
        let db = database(threadID)
        let due = lock.withLock {
            (lastCLI[threadID].map { now.timeIntervalSince($0) >= Self.crossCheckInterval } ?? true)
                || (db != nil && lastStatus[threadID] != db?.status)
        }
        if let db, !due {
            lock.withLock { dbReads += 1 }
            return db
        }
        let truth = try await cli(threadID)
        lock.withLock {
            lastCLI[threadID] = now
            // The database's status, so a lasting disagreement doesn't send every poll to the CLI.
            lastStatus[threadID] = db?.status ?? truth.status
            cliReads += 1
        }
        if let db, !T3ThreadState.agree(db, truth) {
            lock.withLock { disagreements += 1 }
            Self.log.error("T3 database read disagrees with the CLI for a thread (db status \(db.status.rawValue, privacy: .public), CLI \(truth.status.rawValue, privacy: .public))")
        }
        return truth
    }
}
