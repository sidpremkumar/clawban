import Foundation
import SQLite3

/// Threads the user unsettled in T3 (`unsettledAt` set and newer than any `settledAt`), read read-only from T3's
/// state database. Merged-PR cards aren't polled, so this is how a settled one notices it was unsettled.
enum T3Unsettled {
    /// Their thread ids. When `candidates` is provided, checks only those threads via `thread_id IN (...)` so
    /// SQLite hits the primary key instead of scanning every thread in the database.
    static func threadIDs(among candidates: [String]? = nil, dbPath: String = T3Client.stateDBPath) -> Set<String> {
        if let candidates, candidates.isEmpty { return [] }
        guard let lease = T3Database.acquire(dbPath) else { return [] }
        defer { lease.release() }
        let db = lease.db
        var out: Set<String> = []

        guard let candidates else {
            let sql = """
                SELECT thread_id FROM orchestration_v2_projection_threads
                WHERE deleted_at IS NULL AND json_extract(payload_json, '$.unsettledAt') IS NOT NULL
                  AND (json_extract(payload_json, '$.settledAt') IS NULL
                       OR json_extract(payload_json, '$.unsettledAt') > json_extract(payload_json, '$.settledAt'))
                """
            guard let stmt = lease.preparedStatement(sql) else { return [] }
            while sqlite3_step(stmt) == SQLITE_ROW {
                if let id = sqlite3_column_text(stmt, 0) { out.insert(String(cString: id)) }
            }
            return out
        }

        let unique = Array(Set(candidates))
        let chunkSize = T3Database.inClauseChunkSize
        let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        var start = 0
        while start < unique.count {
            let end = min(start + chunkSize, unique.count)
            let slice = unique[start..<end]
            let placeholders = Array(repeating: "?", count: slice.count).joined(separator: ",")
            let sql = """
                SELECT thread_id FROM orchestration_v2_projection_threads
                WHERE thread_id IN (\(placeholders)) AND deleted_at IS NULL
                  AND json_extract(payload_json, '$.unsettledAt') IS NOT NULL
                  AND (json_extract(payload_json, '$.settledAt') IS NULL
                       OR json_extract(payload_json, '$.unsettledAt') > json_extract(payload_json, '$.settledAt'))
                """
            var stmt: OpaquePointer?
            if sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt {
                defer { sqlite3_finalize(stmt) }
                for (offset, tid) in slice.enumerated() {
                    sqlite3_bind_text(stmt, Int32(offset + 1), tid, -1, transient)
                }
                while sqlite3_step(stmt) == SQLITE_ROW {
                    if let id = sqlite3_column_text(stmt, 0) { out.insert(String(cString: id)) }
                }
            }
            start = end
        }
        return out
    }
}
