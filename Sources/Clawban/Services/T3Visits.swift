import Foundation
import SQLite3

/// When each T3 thread's latest run finished and when the user last opened it in T3, read read-only from T3's
/// state database. Feeds the sidebar's "Recently Finished" group: runs that ended since the user last looked.
enum T3Visits {
    struct Visit: Equatable {
        var finishedAt: Date?
        var visitedAt: Date?
    }

    /// How long a finished run stays in "Recently Finished" if the user never opens it.
    static let window: TimeInterval = 12 * 3600

    /// Threads with a run that finished within `window`, by thread id. Missing or unreadable database: empty.
    /// Never writes.
    static func recent() -> [String: Visit] {
        var db: OpaquePointer?
        guard sqlite3_open_v2(T3Client.stateDBPath, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else {
            sqlite3_close(db)
            return [:]
        }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 1000)
        let sql = """
            SELECT r.thread_id, MAX(r.completed_at), json_extract(t.payload_json, '$.lastVisitedAt')
            FROM orchestration_v2_projection_runs r
            JOIN orchestration_v2_projection_threads t ON t.thread_id = r.thread_id AND t.deleted_at IS NULL
            WHERE r.completed_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-12 hours')
            GROUP BY r.thread_id
            """
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return [:] }
        defer { sqlite3_finalize(stmt) }
        var out: [String: Visit] = [:]
        while sqlite3_step(stmt) == SQLITE_ROW {
            func text(_ i: Int32) -> String? { sqlite3_column_text(stmt, i).map { String(cString: $0) } }
            guard let id = text(0) else { continue }
            out[id] = Visit(finishedAt: text(1).flatMap(parse), visitedAt: text(2).flatMap(parse))
        }
        return out
    }

    static func parse(_ s: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: s) { return d }
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: s)
    }
}
