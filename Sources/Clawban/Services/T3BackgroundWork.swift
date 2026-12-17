import Foundation
import SQLite3

/// Work a T3 thread is still waiting on after its run ended (T3's sidebar shows the thread as "Waiting"), read
/// read-only from T3's state database. `t3 thread show` reports such a thread as `completed`, so without this a card
/// would move to In Review while its agent is still watching its PR's checks or waiting on a background task.
///
/// Mirrors T3's `derivePendingBackgroundWork`: a PR link holds the thread while it has a `watch`, isn't
/// `stack-dismissed` and isn't merged; a subagent the agent started holds it while it runs; a provider thread's pending background task holds it when the agent said it
/// awaits it (`awaited: true`) or it is a subagent / background task (plain commands and monitors don't hold).
/// T3 only counts this once the latest run has settled, so callers ignore it while the thread is running.
enum T3BackgroundWork {
    private static let threadSQL = """
        SELECT payload_json, active_provider_thread_id FROM orchestration_v2_projection_threads
        WHERE thread_id = ?1 AND deleted_at IS NULL
        """
    private static let allProvidersSQL = """
        SELECT payload_json FROM orchestration_v2_projection_provider_threads
        WHERE thread_id = ?1
        """
    private static let activeProviderSQL = """
        SELECT payload_json FROM orchestration_v2_projection_provider_threads
        WHERE thread_id = ?1 AND provider_thread_id = ?2
        """
    private static let subagentsSQL = """
        SELECT json_extract(payload_json, '$.title') FROM orchestration_v2_projection_subagents
        WHERE thread_id = ?1 AND status IN ('running', 'starting', 'queued', 'pending')
          AND updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-12 hours')
        ORDER BY started_at
        """

    /// The label for what the thread is waiting on, e.g. `Watching PR #25292`, or nil when it isn't waiting.
    /// A missing or unreadable database is nil. Never writes.
    static func label(threadID: String) -> String? {
        guard let lease = T3Database.acquire(T3Client.stateDBPath) else { return nil }
        defer { lease.release() }

        let threadRows = rows(lease, threadSQL, threadID)
        guard let thread = threadRows.first else { return nil }
        let activeProviderThread = thread.count > 1 ? thread[1] : nil
        // Like T3: only the thread's active provider thread counts, when it names one.
        let providerPayloads: [String]
        if let active = activeProviderThread {
            providerPayloads = rows(lease, activeProviderSQL, threadID, active).compactMap { $0.first ?? nil }
        } else {
            providerPayloads = rows(lease, allProvidersSQL, threadID).compactMap { $0.first ?? nil }
        }
        // Subagents the agent started that are still going (T3: "Waiting on 2 subagents"). A row that hasn't
        // moved in 12 hours is taken as abandoned, so a crashed subagent can't hold the card forever.
        let subagentTitles = rows(lease, subagentsSQL, threadID).map { ($0.first ?? nil) ?? "" }
        return summarize(threadPayload: thread.first ?? nil, providerPayloads: providerPayloads,
                         runningSubagents: subagentTitles)
    }

    private static func rows(_ lease: T3Database.Lease, _ sql: String, _ arg1: String, _ arg2: String? = nil) -> [[String?]] {
        guard let stmt = lease.preparedStatement(sql) else { return [] }
        let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        sqlite3_bind_text(stmt, 1, arg1, -1, transient)
        if let arg2 { sqlite3_bind_text(stmt, 2, arg2, -1, transient) }
        var out: [[String?]] = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            let n = sqlite3_column_count(stmt)
            out.append((0..<n).map { i in sqlite3_column_text(stmt, i).map { String(cString: $0) } })
        }
        return out
    }

    static let fallbackLabel = "Background task running"

    /// `Subagent: Triage findings 1-10`, or `2 subagents: A, B`; nil when none run.
    static func subagentLabel(_ titles: [String]) -> String? {
        guard !titles.isEmpty else { return nil }
        let named = titles.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        let label: String
        if titles.count == 1 {
            label = named.first.map { "Subagent: \($0)" } ?? "Subagent running"
        } else {
            label = named.isEmpty ? "\(titles.count) subagents running"
                : "\(titles.count) subagents: " + named.joined(separator: ", ")
        }
        return String(label.prefix(200))
    }

    /// Pure: the thread's `payload_json` and its provider threads' `payload_json` → a label, or nil.
    /// - Parameter runningSubagents: titles of the thread's subagents still running (empty title if none).
    static func summarize(threadPayload: String?, providerPayloads: [String], runningSubagents: [String] = []) -> String? {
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

        if let label = subagentLabel(runningSubagents) { return label }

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
