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
        guard let lease = T3Database.acquire(T3Client.stateDBPath) else { return [:] }
        defer { lease.release() }
        let sql = """
            SELECT r.thread_id, MAX(r.completed_at), json_extract(t.payload_json, '$.lastVisitedAt')
            FROM orchestration_v2_projection_runs r
            JOIN orchestration_v2_projection_threads t ON t.thread_id = r.thread_id AND t.deleted_at IS NULL
            WHERE r.completed_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-12 hours')
            GROUP BY r.thread_id
            """
        guard let stmt = lease.preparedStatement(sql) else { return [:] }
        var out: [String: Visit] = [:]
        while sqlite3_step(stmt) == SQLITE_ROW {
            func text(_ i: Int32) -> String? { sqlite3_column_text(stmt, i).map { String(cString: $0) } }
            guard let id = text(0) else { continue }
            out[id] = Visit(finishedAt: text(1).flatMap(parse), visitedAt: text(2).flatMap(parse))
        }
        return out
    }

    /// Fast, thread-safe UTC ISO-8601 parser (`YYYY-MM-DDTHH:MM:SS(.fff...)Z`), falling back to Foundation for offsets.
    static func parse(_ s: String) -> Date? {
        if let d = fastParseUTC(s) { return d }
        formatterLock.lock()
        defer { formatterLock.unlock() }
        return fractional.date(from: s) ?? plain.date(from: s)
    }

    private static func fastParseUTC(_ s: String) -> Date? {
        let bytes = Array(s.utf8)
        let n = bytes.count
        // Minimum: YYYY-MM-DDTHH:MM:SSZ (20 bytes)
        guard n >= 20, bytes[4] == 45, bytes[7] == 45, bytes[10] == 84 || bytes[10] == 116,
              bytes[13] == 58, bytes[16] == 58, bytes[n - 1] == 90 || bytes[n - 1] == 122 else { return nil }
        func digit(_ i: Int) -> Int? {
            let v = Int(bytes[i]) - 48
            return (0...9).contains(v) ? v : nil
        }
        guard let y0 = digit(0), let y1 = digit(1), let y2 = digit(2), let y3 = digit(3),
              let m0 = digit(5), let m1 = digit(6),
              let d0 = digit(8), let d1 = digit(9),
              let h0 = digit(11), let h1 = digit(12),
              let mi0 = digit(14), let mi1 = digit(15),
              let s0 = digit(17), let s1 = digit(18) else { return nil }
        let year = y0 * 1000 + y1 * 100 + y2 * 10 + y3
        let month = m0 * 10 + m1
        let day = d0 * 10 + d1
        let hour = h0 * 10 + h1
        let minute = mi0 * 10 + mi1
        let second = s0 * 10 + s1
        guard (1...12).contains(month), (1...31).contains(day),
              (0...23).contains(hour), (0...59).contains(minute), (0...60).contains(second) else { return nil }
        var frac = 0.0
        if n > 20 {
            guard bytes[19] == 46 else { return nil }
            var scale = 0.1
            for i in 20..<(n - 1) {
                guard let d = digit(i) else { return nil }
                frac += Double(d) * scale
                scale *= 0.1
            }
        }
        // Civil-from-days (Howard Hinnant's algorithm): exact Gregorian days since 1970-01-01.
        let y = month <= 2 ? year - 1 : year
        let era = (y >= 0 ? y : y - 399) / 400
        let yoe = y - era * 400
        let mp = month + (month > 2 ? -3 : 9)
        let doy = (153 * mp + 2) / 5 + day - 1
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
        let days = era * 146097 + doe - 719468
        let secs = Double(days) * 86400.0 + Double(hour * 3600 + minute * 60 + second) + frac
        return Date(timeIntervalSince1970: secs)
    }

    private static let formatterLock = NSLock()
    nonisolated(unsafe) private static let fractional: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()
    nonisolated(unsafe) private static let plain: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return f
    }()
}
