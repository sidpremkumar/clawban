import Foundation
import SQLite3

/// The latest run of every T3 thread as "ordinal:status", read read-only from T3's state database in one query.
/// A change means the thread started, finished or stopped a run, so the monitor only launches the (heavy) T3 CLI
/// for a thread when this moves, or now and then to catch PR and branch changes.
enum T3RunSignatures {
    /// Thread id → signature. Missing or unreadable database: empty. Never writes.
    static func latest(dbPath: String = T3Client.stateDBPath) -> [String: String] {
        var db: OpaquePointer?
        guard sqlite3_open_v2(dbPath, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else {
            sqlite3_close(db)
            return [:]
        }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 1000)
        let sql = """
            SELECT r.thread_id, r.ordinal, r.status FROM orchestration_v2_projection_runs r
            JOIN (SELECT thread_id, MAX(ordinal) AS m FROM orchestration_v2_projection_runs GROUP BY thread_id) l
              ON l.thread_id = r.thread_id AND l.m = r.ordinal
            """
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return [:] }
        defer { sqlite3_finalize(stmt) }
        var out: [String: String] = [:]
        while sqlite3_step(stmt) == SQLITE_ROW {
            guard let id = sqlite3_column_text(stmt, 0), let status = sqlite3_column_text(stmt, 2) else { continue }
            out[String(cString: id)] = "\(sqlite3_column_int64(stmt, 1)):\(String(cString: status))"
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
