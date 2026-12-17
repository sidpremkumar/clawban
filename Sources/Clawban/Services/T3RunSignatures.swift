import Foundation
import SQLite3

/// The latest run of every T3 thread as "ordinal:status", read read-only from T3's state database in one query.
/// A change means the thread started, finished or stopped a run, so the monitor only launches the (heavy) T3 CLI
/// for a thread when this moves, or now and then to catch PR and branch changes.
enum T3RunSignatures {
    /// Thread id → signature. When `threadIDs` is provided, scopes the query via `WHERE thread_id IN (...)` so
    /// SQLite uses the thread index instead of scanning all historical runs across every T3 thread.
    static func latest(threadIDs: [String]? = nil, dbPath: String = T3Client.stateDBPath) -> [String: String] {
        if let threadIDs, threadIDs.isEmpty { return [:] }
        guard let lease = T3Database.acquire(dbPath) else { return [:] }
        defer { lease.release() }
        let db = lease.db
        var out: [String: String] = [:]

        guard let threadIDs else {
            let sql = """
                SELECT r.thread_id, r.ordinal, r.status FROM orchestration_v2_projection_runs r
                JOIN (SELECT thread_id, MAX(ordinal) AS m FROM orchestration_v2_projection_runs GROUP BY thread_id) l
                  ON l.thread_id = r.thread_id AND l.m = r.ordinal
                """
            guard let stmt = lease.preparedStatement(sql) else { return [:] }
            while sqlite3_step(stmt) == SQLITE_ROW {
                guard let id = sqlite3_column_text(stmt, 0), let status = sqlite3_column_text(stmt, 2) else { continue }
                out[String(cString: id)] = "\(sqlite3_column_int64(stmt, 1)):\(String(cString: status))"
            }
            return out
        }

        let unique = Array(Set(threadIDs))
        let chunkSize = T3Database.inClauseChunkSize
        let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        var start = 0
        while start < unique.count {
            let end = min(start + chunkSize, unique.count)
            let slice = unique[start..<end]
            let placeholders = Array(repeating: "?", count: slice.count).joined(separator: ",")
            let sql = """
                SELECT r.thread_id, r.ordinal, r.status FROM orchestration_v2_projection_runs r
                JOIN (SELECT thread_id, MAX(ordinal) AS m FROM orchestration_v2_projection_runs
                      WHERE thread_id IN (\(placeholders)) GROUP BY thread_id) l
                  ON l.thread_id = r.thread_id AND l.m = r.ordinal
                """
            var stmt: OpaquePointer?
            if sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt {
                defer { sqlite3_finalize(stmt) }
                for (offset, tid) in slice.enumerated() {
                    sqlite3_bind_text(stmt, Int32(offset + 1), tid, -1, transient)
                }
                while sqlite3_step(stmt) == SQLITE_ROW {
                    guard let id = sqlite3_column_text(stmt, 0), let status = sqlite3_column_text(stmt, 2) else { continue }
                    out[String(cString: id)] = "\(sqlite3_column_int64(stmt, 1)):\(String(cString: status))"
                }
            }
            start = end
        }
        return out
    }

    /// Whether to launch the CLI for a thread now: never read, its latest run changed, or `interval` has passed.
    static func needsRefresh(lastRefresh: Date?, now: Date, signature: String?, lastSignature: String?,
                             interval: TimeInterval) -> Bool {
        guard let lastRefresh else { return true }
        if signature != lastSignature { return true }
        return now.timeIntervalSince(lastRefresh) >= interval
    }
}
