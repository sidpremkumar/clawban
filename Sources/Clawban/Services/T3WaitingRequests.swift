import Foundation
import SQLite3

/// Requests a T3 thread is blocked on (questions, approvals, sign-ins / secrets, links), read read-only from T3's
/// state database. `t3 thread show` reports `pendingRequestCount: 0` for secret requests (e.g. "log in, then
/// type done") and keeps the status `running`, so without this Clawban shows "Agent working" while the agent
/// is actually waiting on the user.
enum T3WaitingRequests {
    struct Waiting: Equatable {
        var count: Int
        /// The newest request's title, e.g. `Mythos Red Team login: open, approve, then type "done"`.
        var title: String?
    }

    static let types = ["user_input_request", "approval_request", "secret_request", "link_request"]

    static func waiting(threadID: String) -> Waiting? {
        var db: OpaquePointer?
        guard sqlite3_open_v2(T3Client.stateDBPath, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else {
            sqlite3_close(db)
            return nil
        }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 1000)
        let sql = """
            SELECT payload_json FROM orchestration_v2_projection_turn_items
            WHERE thread_id = ? AND type IN ('user_input_request','approval_request','secret_request','link_request')
              AND status IN ('waiting','pending')
            ORDER BY updated_at DESC
            """
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return nil }
        defer { sqlite3_finalize(stmt) }
        sqlite3_bind_text(stmt, 1, threadID, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        var payloads: [String] = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            if let c = sqlite3_column_text(stmt, 0) { payloads.append(String(cString: c)) }
        }
        return summarize(payloads)
    }

    /// Pure: payload JSON rows (newest first) → count and a human title.
    static func summarize(_ payloads: [String]) -> Waiting {
        let title = payloads.first.flatMap { raw -> String? in
            guard let obj = try? JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [String: Any] else { return nil }
            for key in ["title", "label", "reason"] {
                if let s = obj[key] as? String, !s.isEmpty { return s }
            }
            if let qs = obj["questions"] as? [[String: Any]], let q = qs.first {
                for key in ["header", "question", "id"] {
                    if let s = q[key] as? String, !s.isEmpty { return s }
                }
            }
            switch obj["type"] as? String {
            case "approval_request": return "Approval needed"
            case "secret_request": return "Sign-in or secret needed"
            case "link_request": return "Link needed"
            default: return "Question for you"
            }
        }
        return Waiting(count: payloads.count, title: title.map { String($0.prefix(200)) })
    }
}
