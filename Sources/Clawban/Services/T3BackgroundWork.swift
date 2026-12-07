import Foundation
import SQLite3

/// Work a T3 thread is still waiting on after its run ended (T3's sidebar shows the thread as "Waiting"), read
/// read-only from T3's state database. `t3 thread show` reports such a thread as `completed`, so without this a card
/// would move to In Review while its agent is still watching its PR's checks or waiting on a background task.
///
/// Mirrors T3's `derivePendingBackgroundWork`: a PR link holds the thread while it has a `watch`, isn't
/// `stack-dismissed` and isn't merged; a provider thread's pending background task holds it when the agent said it
/// awaits it (`awaited: true`) or it is a subagent / background task (plain commands and monitors don't hold).
/// T3 only counts this once the latest run has settled, so callers ignore it while the thread is running.
enum T3BackgroundWork {
    /// The label for what the thread is waiting on, e.g. `Watching PR #25292`, or nil when it isn't waiting.
    /// A missing or unreadable database is nil. Never writes.
    static func label(threadID: String) -> String? {
        var db: OpaquePointer?
        guard sqlite3_open_v2(T3Client.stateDBPath, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else {
            sqlite3_close(db)
            return nil
        }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 1000)

        let threadRows = rows(db, """
            SELECT payload_json, active_provider_thread_id FROM orchestration_v2_projection_threads
            WHERE thread_id = ? AND deleted_at IS NULL
            """, threadID)
        guard let thread = threadRows.first else { return nil }
        let activeProviderThread = thread.count > 1 ? thread[1] : nil
        let providerRows = rows(db, """
            SELECT payload_json, provider_thread_id FROM orchestration_v2_projection_provider_threads
            WHERE thread_id = ?
            """, threadID)
        // Like T3: only the thread's active provider thread counts, when it names one.
        let providerPayloads = providerRows
            .filter { activeProviderThread == nil || ($0.count > 1 && $0[1] == activeProviderThread) }
            .compactMap { $0.first ?? nil }
        return summarize(threadPayload: thread.first ?? nil, providerPayloads: providerPayloads)
    }

    private static func rows(_ db: OpaquePointer?, _ sql: String, _ threadID: String) -> [[String?]] {
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return [] }
        defer { sqlite3_finalize(stmt) }
        sqlite3_bind_text(stmt, 1, threadID, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        var out: [[String?]] = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            let n = sqlite3_column_count(stmt)
            out.append((0..<n).map { i in sqlite3_column_text(stmt, i).map { String(cString: $0) } })
        }
        return out
    }

    static let fallbackLabel = "Background task running"

    /// Pure: the thread's `payload_json` and its provider threads' `payload_json` → a label, or nil.
    static func summarize(threadPayload: String?, providerPayloads: [String]) -> String? {
        var watched: [Int] = []
        if let raw = threadPayload,
           let obj = try? JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [String: Any],
           let prs = obj["pullRequests"] as? [[String: Any]] {
            for pr in prs {
                guard let watch = pr["watch"], !(watch is NSNull) else { continue }
                if pr["source"] as? String == "stack-dismissed" { continue }
                if (pr["snapshot"] as? [String: Any])?["state"] as? String == "merged" { continue }
                if let n = (pr["number"] as? NSNumber)?.intValue, !watched.contains(n) { watched.append(n) }
            }
        }
        if !watched.isEmpty {
            return watched.count == 1 ? "Watching PR #\(watched[0])"
                : "Watching PRs " + watched.map { "#\($0)" }.joined(separator: ", ")
        }

        for raw in providerPayloads {
            guard let obj = try? JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [String: Any],
                  let tasks = obj["pendingBackgroundTasks"] as? [[String: Any]] else { continue }
            for task in tasks {
                guard let id = task["taskId"] as? String, !id.isEmpty else { continue }
                let kind = task["kind"] as? String
                // T3 reads an unknown kind as a background task, which holds.
                let holds = task["awaited"] as? Bool == true || (kind != "command" && kind != "monitor")
                guard holds else { continue }
                let description = (task["description"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
                if let d = description, !d.isEmpty { return String(d.prefix(200)) }
                return kind == "subagent" ? "Subagent running" : fallbackLabel
            }
        }
        return nil
    }
}
