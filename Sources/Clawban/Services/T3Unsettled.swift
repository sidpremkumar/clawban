import Foundation
import SQLite3

/// Threads the user unsettled in T3 (`unsettledAt` set and newer than any `settledAt`), read read-only from T3's
/// state database. Merged-PR cards aren't polled, so this is how a settled one notices it was unsettled.
enum T3Unsettled {
    /// Their thread ids. Missing or unreadable database: empty. Never writes.
    static func threadIDs(dbPath: String = T3Client.stateDBPath) -> Set<String> {
        guard let lease = T3Database.acquire(dbPath) else { return [] }
        defer { lease.release() }
        let db = lease.db
        let sql = """
            SELECT thread_id FROM orchestration_v2_projection_threads
            WHERE deleted_at IS NULL AND json_extract(payload_json, '$.unsettledAt') IS NOT NULL
              AND (json_extract(payload_json, '$.settledAt') IS NULL
                   OR json_extract(payload_json, '$.unsettledAt') > json_extract(payload_json, '$.settledAt'))
            """
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return [] }
        defer { sqlite3_finalize(stmt) }
        var out: Set<String> = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            if let id = sqlite3_column_text(stmt, 0) { out.insert(String(cString: id)) }
        }
        return out
    }
}
