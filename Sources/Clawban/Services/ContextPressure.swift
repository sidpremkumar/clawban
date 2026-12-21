import Darwin
import Foundation
import SQLite3

/// Compaction-aware context pressure measurement for one coordinator or agent thread.
/// Thresholds follow Track 3 context health: healthy (< 65%), elevated (>= 65%), high (>= 80%).
struct ContextHealth: Equatable, Hashable, Codable, Sendable {
    enum Level: String, Codable, Hashable, Sendable {
        case healthy
        case elevated
        case high

        var label: String {
            switch self {
            case .healthy: "Healthy"
            case .elevated: "Elevated"
            case .high: "High"
            }
        }
    }

    static let elevatedPercent: Double = 65
    static let highPercent: Double = 80

    var estimatedTokens: Int
    var limitTokens: Int
    /// Percentage of `limitTokens` currently consumed (0...100+, e.g. `74.0` for 74%).
    var percent: Double
    /// `false` for exact token accounting (Claude Code JSONL `usage`), `true` for byte-based estimates (T3 / Codex / agy).
    var isApproximate: Bool

    init(estimatedTokens: Int, limitTokens: Int, percent: Double? = nil, isApproximate: Bool) {
        let clampedTokens = max(0, estimatedTokens)
        let clampedLimit = max(1, limitTokens)
        self.estimatedTokens = clampedTokens
        self.limitTokens = clampedLimit
        self.percent = max(0, percent ?? (Double(clampedTokens) / Double(clampedLimit) * 100.0))
        self.isApproximate = isApproximate
    }

    var level: Level {
        if percent >= Self.highPercent { return .high }
        if percent >= Self.elevatedPercent { return .elevated }
        return .healthy
    }

    var isHealthy: Bool { level == .healthy }
    var shouldShowPill: Bool { level != .healthy }

    /// Rounded whole percentage for compact UI labels.
    var displayPercent: Int {
        max(0, min(999, Int(percent.rounded())))
    }

    /// Pill text: `"Context ~74%"` for approximate estimates, `"Context 86%"` for exact token accounting.
    var pillLabel: String {
        isApproximate ? "Context ~\(displayPercent)%" : "Context \(displayPercent)%"
    }

    /// Compact token count summary, e.g. `"~148k / 200k"` or `"172k / 200k"`.
    var compactRatioLabel: String {
        let prefix = isApproximate ? "~" : ""
        return "\(prefix)\(Self.formatTokenCount(estimatedTokens)) / \(Self.formatTokenCount(limitTokens))"
    }

    var debugSummary: String {
        let approx = isApproximate ? "approx" : "exact"
        let tilde = isApproximate ? "~" : ""
        return "\(tilde)\(displayPercent)% \(level.rawValue) (\(compactRatioLabel), \(approx))"
    }

    static func formatTokenCount(_ tokens: Int) -> String {
        if tokens >= 1_000_000 {
            let m = Double(tokens) / 1_000_000.0
            return m == floor(m) ? "\(Int(m))M" : String(format: "%.1fM", m)
        }
        if tokens >= 1_000 {
            return "\(Int((Double(tokens) / 1_000.0).rounded()))k"
        }
        return "\(tokens)"
    }
}

/// Request descriptor handed from `@MainActor` to `ContextPressureTracker` so all I/O executes off the main thread.
struct ContextPressureRequest: Equatable, Sendable {
    var threadID: String
    var runtime: AgentRuntimeKind
    var modelSlug: String? = nil
    var provider: String? = nil
    var rex: RexAgentRef? = nil
    var workspaceRoot: String? = nil
    /// Explicit signal that the thread just completed a turn (forces Rex JSONL refresh even if growth < 20 KB).
    var turnCompleted: Bool = false
    /// Optional Codex/agy fallback transcript or capture lines when no Claude JSONL usage is available.
    var fallbackLines: [String]? = nil
}

/// Pure, non-MainActor context pressure calculation helpers for T3 SQLite and Rex transcripts.
enum ContextPressure {
    static let defaultLimitTokens = 200_000
    static let bytesPerToken = 4
    /// Minimum Claude JSONL growth before re-parsing during an active turn (bypassed on turn completion).
    static let rexDeltaGateBytes: UInt64 = 20 * 1024
    /// Maximum tail bytes read from a confined Claude JSONL file when searching for latest assistant `usage`.
    static let rexTailReadBytes: UInt64 = 512 * 1024

    private static let compactionTypes: Set<String> = ["compaction", "context_reset", "session_reset"]
    private static let succeededCompactionStatuses: Set<String> = ["completed", "succeeded", "done"]
    private static let ignoredTurnItemTypes: Set<String> = ["checkpoint", "run_interrupt_request"]

    /// Model context window limit in tokens, resolved from `T3Models` slugs / Rex CLI models (default 200k).
    static func limitTokens(forModel modelSlug: String?, provider: String? = nil) -> Int {
        guard let raw = modelSlug?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            return defaultLimitTokens
        }
        let slug = raw.lowercased()
        if slug.contains("[1m]") || slug.contains("-1m") || slug.hasSuffix("1m") {
            return 1_000_000
        }
        if slug.contains("gemini") {
            return 1_000_000
        }
        if slug.contains("gpt-4o") || slug.contains("gpt-4-turbo") {
            return 128_000
        }
        if slug.contains("claude") {
            return 200_000
        }
        if let p = provider?.lowercased(), p.contains("gemini") || p.contains("antigravity"), slug.contains("neon") || slug.contains("pro") {
            return 1_000_000
        }
        return defaultLimitTokens
    }

    // MARK: - T3 SQLite compaction-aware estimation (off MainActor)

    /// Cheap change-detection fingerprint for a T3 thread's turn items and latest run.
    /// Changes on streaming payload growth within a running turn, not only on `lastRunOrdinal`.
    struct T3Fingerprint: Equatable, Sendable {
        var itemCount: Int
        var maxOrdinal: Int
        var maxUpdatedAt: String
        var totalPayloadBytes: Int
        var latestRunOrdinal: Int
        var latestRunStatus: String
    }

    private static let fingerprintItemsSQL = """
        SELECT COUNT(*), COALESCE(MAX(ordinal), -1), COALESCE(MAX(updated_at), ''),
               COALESCE(SUM(length(payload_json)), 0)
        FROM orchestration_v2_projection_turn_items
        WHERE thread_id = ?1
        """

    private static let latestRunSQL = """
        SELECT ordinal, status
        FROM orchestration_v2_projection_runs
        WHERE thread_id = ?1
        ORDER BY ordinal DESC
        LIMIT 1
        """

    private static let compactionRowsSQL = """
        SELECT ordinal, status, payload_json
        FROM orchestration_v2_projection_turn_items
        WHERE thread_id = ?1
          AND type IN ('compaction', 'context_reset', 'session_reset')
        ORDER BY ordinal DESC
        """

    private static let postCompactionItemsSQL = """
        SELECT ordinal, type, status, payload_json
        FROM orchestration_v2_projection_turn_items
        WHERE thread_id = ?1 AND ordinal >= ?2
        ORDER BY ordinal ASC
        """

    /// Reads the lightweight change fingerprint for `threadID` from T3's state DB.
    static func readT3Fingerprint(threadID: String, dbPath: String = T3Client.stateDBPath) -> T3Fingerprint? {
        guard let lease = T3Database.acquire(dbPath) else { return nil }
        defer { lease.release() }
        return readT3FingerprintLocked(threadID: threadID, lease: lease)
    }

    static func readT3FingerprintLocked(threadID: String, lease: T3Database.Lease) -> T3Fingerprint? {
        guard let stmt = lease.preparedStatement(fingerprintItemsSQL) else { return nil }
        defer { sqlite3_reset(stmt) }
        let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        sqlite3_bind_text(stmt, 1, threadID, -1, transient)
        guard sqlite3_step(stmt) == SQLITE_ROW else { return nil }
        let itemCount = Int(sqlite3_column_int64(stmt, 0))
        let maxOrdinal = Int(sqlite3_column_int64(stmt, 1))
        let maxUpdatedAt = sqlite3_column_text(stmt, 2).map { String(cString: $0) } ?? ""
        let totalPayloadBytes = Int(sqlite3_column_int64(stmt, 3))

        var runOrdinal = -1
        var runStatus = ""
        if let runStmt = lease.preparedStatement(latestRunSQL) {
            defer { sqlite3_reset(runStmt) }
            sqlite3_bind_text(runStmt, 1, threadID, -1, transient)
            if sqlite3_step(runStmt) == SQLITE_ROW {
                runOrdinal = Int(sqlite3_column_int64(runStmt, 0))
                runStatus = sqlite3_column_text(runStmt, 1).map { String(cString: $0) } ?? ""
            }
        }
        return T3Fingerprint(
            itemCount: itemCount,
            maxOrdinal: maxOrdinal,
            maxUpdatedAt: maxUpdatedAt,
            totalPayloadBytes: totalPayloadBytes,
            latestRunOrdinal: runOrdinal,
            latestRunStatus: runStatus
        )
    }

    /// Computes compaction-aware approximate `ContextHealth` for a T3 thread from `orchestration_v2_projection_turn_items`.
    /// Ignores failed/cancelled/interrupted/in-progress compactions and sums post-compaction text bytes.
    static func measureT3FromDB(
        threadID: String,
        modelSlug: String? = nil,
        provider: String? = nil,
        dbPath: String = T3Client.stateDBPath
    ) -> ContextHealth? {
        guard let lease = T3Database.acquire(dbPath) else { return nil }
        defer { lease.release() }
        return measureT3Locked(threadID: threadID, modelSlug: modelSlug, provider: provider, lease: lease, dbPath: dbPath)
    }

    fileprivate static func measureT3Locked(
        threadID: String,
        modelSlug: String?,
        provider: String?,
        lease: T3Database.Lease,
        dbPath: String
    ) -> ContextHealth? {
        let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)

        // 1. Locate newest SUCCEEDED compaction/reset ordinal (explicitly ignoring failed compactions).
        var startOrdinal = 0
        if let compStmt = lease.preparedStatement(compactionRowsSQL) {
            defer { sqlite3_reset(compStmt) }
            sqlite3_bind_text(compStmt, 1, threadID, -1, transient)
            while sqlite3_step(compStmt) == SQLITE_ROW {
                let ord = Int(sqlite3_column_int64(compStmt, 0))
                let status = (sqlite3_column_text(compStmt, 1).map { String(cString: $0) } ?? "").lowercased()
                let payload = sqlite3_column_text(compStmt, 2).map { String(cString: $0) } ?? ""
                if isSucceededCompaction(status: status, payloadJSON: payload) {
                    startOrdinal = ord
                    break
                }
            }
        }

        // 2. Sum post-compaction text bytes across turn items at ordinal >= startOrdinal.
        guard let itemsStmt = lease.preparedStatement(postCompactionItemsSQL) else { return nil }
        defer { sqlite3_reset(itemsStmt) }
        sqlite3_bind_text(itemsStmt, 1, threadID, -1, transient)
        sqlite3_bind_int64(itemsStmt, 2, Int64(startOrdinal))

        var rowCount = 0
        var totalBytes = 0
        while sqlite3_step(itemsStmt) == SQLITE_ROW {
            rowCount += 1
            let type = (sqlite3_column_text(itemsStmt, 1).map { String(cString: $0) } ?? "").lowercased()
            let status = (sqlite3_column_text(itemsStmt, 2).map { String(cString: $0) } ?? "").lowercased()
            let payload = sqlite3_column_text(itemsStmt, 3).map { String(cString: $0) } ?? ""
            if ignoredTurnItemTypes.contains(type) { continue }
            if compactionTypes.contains(type) && !isSucceededCompaction(status: status, payloadJSON: payload) {
                continue
            }
            totalBytes += extractTurnItemTextBytes(payloadJSON: payload)
        }

        guard rowCount > 0 else { return nil }

        let resolvedModel: String?
        let resolvedProvider: String?
        if let modelSlug, !modelSlug.isEmpty {
            resolvedModel = modelSlug
            resolvedProvider = provider
        } else if let sel = readModelSelectionLocked(threadID: threadID, lease: lease) {
            resolvedModel = sel.model
            resolvedProvider = sel.provider
        } else {
            resolvedModel = nil
            resolvedProvider = provider
        }

        let limit = limitTokens(forModel: resolvedModel, provider: resolvedProvider)
        let estimatedTokens = totalBytes / bytesPerToken
        return ContextHealth(estimatedTokens: estimatedTokens, limitTokens: limit, isApproximate: true)
    }

    static func isSucceededCompaction(status: String, payloadJSON: String) -> Bool {
        let normalizedStatus = status.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard succeededCompactionStatuses.contains(normalizedStatus) else { return false }
        guard !payloadJSON.isEmpty,
              let obj = (try? JSONSerialization.jsonObject(with: Data(payloadJSON.utf8))) as? [String: Any] else {
            return true
        }
        if (obj["failed"] as? Bool) == true || (obj["ok"] as? Bool) == false || (obj["succeeded"] as? Bool) == false {
            return false
        }
        if obj["failure"] != nil || obj["error"] != nil {
            return false
        }
        if let outcome = (obj["outcome"] as? String)?.lowercased(),
           outcome == "failed" || outcome == "error" || outcome == "cancelled" {
            return false
        }
        return true
    }

    private static let modelSelectionSQL = """
        SELECT json_extract(payload_json, '$.modelSelection')
        FROM orchestration_v2_projection_threads
        WHERE thread_id = ?1 AND deleted_at IS NULL
        """

    private static func readModelSelectionLocked(threadID: String, lease: T3Database.Lease) -> T3ThreadModelSelection? {
        guard let stmt = lease.preparedStatement(modelSelectionSQL) else { return nil }
        defer { sqlite3_reset(stmt) }
        sqlite3_bind_text(stmt, 1, threadID, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        guard sqlite3_step(stmt) == SQLITE_ROW,
              let raw = sqlite3_column_text(stmt, 0).map({ String(cString: $0) }) else { return nil }
        return T3Models.parseThreadModelSelection(json: raw)
    }

    /// Extracts text byte count from a T3 turn item `payload_json`.
    static func extractTurnItemTextBytes(payloadJSON: String) -> Int {
        let data = Data(payloadJSON.utf8)
        guard let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return data.count
        }
        var bytes = 0
        let textKeys = ["text", "input", "output", "diffStr", "prompt", "result", "summary", "message"]
        for key in textKeys {
            guard let val = obj[key] else { continue }
            bytes += utf8ByteCount(of: val)
        }
        if bytes > 0 { return bytes }
        return data.count
    }

    private static func utf8ByteCount(of value: Any) -> Int {
        if let s = value as? String { return s.utf8.count }
        if let arr = value as? [Any] {
            return arr.reduce(0) { $0 + utf8ByteCount(of: $1) }
        }
        if let dict = value as? [String: Any] {
            if let text = dict["text"] as? String { return text.utf8.count }
            if let content = dict["content"] { return utf8ByteCount(of: content) }
            if JSONSerialization.isValidJSONObject(dict),
               let d = try? JSONSerialization.data(withJSONObject: dict) {
                return d.count
            }
        }
        return 0
    }

    // MARK: - Rex Claude JSONL exact usage & Codex/agy fallback (off MainActor)

    /// Parses the newest assistant turn's token usage (`input_tokens + cache_read_input_tokens + cache_creation_input_tokens`)
    /// from Claude Code JSONL bytes.
    static func parseLatestClaudeUsage(from data: Data) -> (tokens: Int, model: String?)? {
        guard !data.isEmpty else { return nil }
        let lines = data.split(separator: 0x0A, omittingEmptySubsequences: true)
        for lineSlice in lines.reversed() {
            guard lineSlice.count <= RexTranscriptReader.maxLineBytes,
                  let obj = (try? JSONSerialization.jsonObject(with: Data(lineSlice))) as? [String: Any] else {
                continue
            }
            let type = (obj["type"] as? String)?.lowercased() ?? ""
            let message = obj["message"] as? [String: Any]
            let role = (message?["role"] as? String)?.lowercased() ?? type
            guard role == "assistant" || type == "assistant" else { continue }

            let usage = (message?["usage"] as? [String: Any]) ?? (obj["usage"] as? [String: Any])
            guard let usage else { continue }

            let input = intValue(usage["input_tokens"])
            let cacheRead = intValue(usage["cache_read_input_tokens"])
            let cacheCreate = intValue(usage["cache_creation_input_tokens"])
            let hasAnyKey = usage["input_tokens"] != nil
                || usage["cache_read_input_tokens"] != nil
                || usage["cache_creation_input_tokens"] != nil
            guard hasAnyKey else { continue }
            let total = max(0, input + cacheRead + cacheCreate)
            let model = (message?["model"] as? String) ?? (obj["model"] as? String)
            return (tokens: total, model: model)
        }
        return nil
    }

    private static func intValue(_ raw: Any?) -> Int {
        if let i = raw as? Int { return i }
        if let n = raw as? NSNumber { return n.intValue }
        if let s = raw as? String, let i = Int(s) { return i }
        return 0
    }

    /// Post-reset UTF-8 byte estimate for Codex / `agy` (or transcripts without structured `usage` fields).
    /// Resets the count at the newest succeeded compaction/clear marker, ignoring failed compaction lines.
    static func estimatePostResetTextBytes(from lines: [String]) -> Int {
        var resetIndex = 0
        for (idx, line) in lines.enumerated() {
            if isSucceededResetMarkerLine(line) {
                resetIndex = idx
            }
        }
        var total = 0
        for line in lines[resetIndex...] {
            if isFailedCompactionLine(line) { continue }
            total += line.utf8.count
        }
        return total
    }

    static func measureRexFallback(lines: [String], modelSlug: String?, provider: String? = nil) -> ContextHealth {
        let bytes = estimatePostResetTextBytes(from: lines)
        let limit = limitTokens(forModel: modelSlug, provider: provider)
        return ContextHealth(estimatedTokens: bytes / bytesPerToken, limitTokens: limit, isApproximate: true)
    }

    private static func isFailedCompactionLine(_ line: String) -> Bool {
        let lower = line.lowercased()
        guard lower.contains("compaction") || lower.contains("compact") else { return false }
        return lower.contains("\"status\":\"failed\"")
            || lower.contains("\"status\": \"failed\"")
            || lower.contains("compaction failed")
            || lower.contains("\"failed\":true")
    }

    private static func isSucceededResetMarkerLine(_ line: String) -> Bool {
        if isFailedCompactionLine(line) { return false }
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        let lower = trimmed.lowercased()
        if lower == "/compact" || lower == "/clear" || lower.hasPrefix("/compact ") || lower.hasPrefix("/clear ") {
            return true
        }
        if lower.contains("context compacted") || lower.contains("conversation compacted") {
            return true
        }
        if lower.contains("\"type\":\"compaction\"") || lower.contains("\"type\": \"compaction\"")
            || lower.contains("\"type\":\"context_reset\"") || lower.contains("\"type\":\"session_reset\"") {
            return !lower.contains("\"status\":\"running\"") && !lower.contains("\"status\":\"pending\"")
        }
        return false
    }
}

/// Actor-serialized, off-MainActor context pressure tracker for both T3 threads and Rex sessions.
/// - T3: invalidates whenever turn items stream or runs change (not only on `lastRunOrdinal`).
/// - Rex (Claude): reuses `RexTranscriptReader.openConfinedClaudeTranscript` with a 20 KB `fstat` delta gate
///   OR immediate refresh on turn completion (`turnCompleted` / hook state transition to idle/completed/waiting).
actor ContextPressureTracker {
    private struct T3CacheEntry {
        var fingerprint: ContextPressure.T3Fingerprint
        var modelSlug: String?
        var health: ContextHealth
    }

    private struct RexCacheEntry {
        var path: String
        var inode: UInt64
        var lastParsedSize: UInt64
        var lastHookState: RexTier1HookState?
        var lastHookUpdatedAt: Date?
        var health: ContextHealth?
    }

    private var t3Cache: [String: T3CacheEntry] = [:]
    private var rexCache: [String: RexCacheEntry] = [:]
    private var rexParseCounts: [String: Int] = [:]

    /// Number of times Claude JSONL bytes were actually read & parsed for `threadID` (used in tests for the 20 KB gate).
    func rexParseCount(for threadID: String) -> Int {
        rexParseCounts[threadID] ?? 0
    }

    /// Clears cached state for a thread (e.g. after recycle or removal).
    func invalidate(threadID: String) {
        t3Cache[threadID] = nil
        rexCache[threadID] = nil
    }

    /// Measures a batch of coordinator/agent requests off MainActor.
    func measureBatch(
        _ requests: [ContextPressureRequest],
        rexTelemetry: RexTelemetry? = nil,
        dbPath: String = T3Client.stateDBPath,
        claudeProjectsRoot: URL = RexTranscriptReader.defaultClaudeProjectsRoot
    ) -> [String: ContextHealth] {
        var out: [String: ContextHealth] = [:]
        for req in requests {
            if let health = measure(req, rexTelemetry: rexTelemetry, dbPath: dbPath, claudeProjectsRoot: claudeProjectsRoot) {
                out[req.threadID] = health
            }
        }
        return out
    }

    /// Measures one T3 or Rex thread off MainActor.
    func measure(
        _ req: ContextPressureRequest,
        rexTelemetry: RexTelemetry? = nil,
        dbPath: String = T3Client.stateDBPath,
        claudeProjectsRoot: URL = RexTranscriptReader.defaultClaudeProjectsRoot
    ) -> ContextHealth? {
        switch req.runtime {
        case .t3:
            return measureT3(threadID: req.threadID, modelSlug: req.modelSlug, provider: req.provider, dbPath: dbPath)
        case .rex:
            return measureRex(req, rexTelemetry: rexTelemetry, claudeProjectsRoot: claudeProjectsRoot)
        }
    }

    /// Measures a T3 thread using a cheap fingerprint check before scanning post-compaction rows.
    func measureT3(
        threadID: String,
        modelSlug: String? = nil,
        provider: String? = nil,
        dbPath: String = T3Client.stateDBPath
    ) -> ContextHealth? {
        guard let lease = T3Database.acquire(dbPath) else { return t3Cache[threadID]?.health }
        defer { lease.release() }
        guard let fp = ContextPressure.readT3FingerprintLocked(threadID: threadID, lease: lease),
              fp.itemCount > 0 else {
            t3Cache[threadID] = nil
            return nil
        }
        if let cached = t3Cache[threadID], cached.fingerprint == fp, cached.modelSlug == modelSlug {
            return cached.health
        }
        guard let health = ContextPressure.measureT3Locked(
            threadID: threadID,
            modelSlug: modelSlug,
            provider: provider,
            lease: lease,
            dbPath: dbPath
        ) else {
            return nil
        }
        t3Cache[threadID] = T3CacheEntry(fingerprint: fp, modelSlug: modelSlug, health: health)
        return health
    }

    /// Measures a Rex session using confined Claude JSONL file descriptors (20 KB delta gate OR turn-completion refresh),
    /// falling back to post-reset byte estimation for Codex/agy.
    func measureRex(
        _ req: ContextPressureRequest,
        rexTelemetry: RexTelemetry? = nil,
        transcriptPathOverride: String? = nil,
        hookSnapshotOverride: RexTelemetry.HookSnapshot? = nil,
        claudeProjectsRoot: URL = RexTranscriptReader.defaultClaudeProjectsRoot
    ) -> ContextHealth? {
        let hookSnap = hookSnapshotOverride ?? req.rex.flatMap {
            rexTelemetry?.readHookSnapshot(agentID: $0.agentID, blockID: $0.blockID)
        }
        let cli = req.rex?.cli ?? hookSnap?.provider ?? .claude

        if cli == .claude,
           let transcriptPath = transcriptPathOverride ?? hookSnap?.transcriptPath,
           !transcriptPath.isEmpty,
           let workspaceRoot = req.workspaceRoot, !workspaceRoot.isEmpty {
            if let exact = measureConfinedClaudeJSONL(
                threadID: req.threadID,
                candidatePath: transcriptPath,
                workspaceRoot: workspaceRoot,
                modelSlug: req.modelSlug ?? req.rex?.model,
                hookSnap: hookSnap,
                turnCompleted: req.turnCompleted,
                claudeProjectsRoot: claudeProjectsRoot
            ) {
                return exact
            }
        }

        // Codex / agy / Claude without usage JSONL fallback: post-reset byte estimation.
        if let lines = req.fallbackLines, !lines.isEmpty {
            let health = ContextPressure.measureRexFallback(
                lines: lines,
                modelSlug: req.modelSlug ?? req.rex?.model,
                provider: cli.rawValue
            )
            return health
        }

        return rexCache[req.threadID]?.health
    }

    private func measureConfinedClaudeJSONL(
        threadID: String,
        candidatePath: String,
        workspaceRoot: String,
        modelSlug: String?,
        hookSnap: RexTelemetry.HookSnapshot?,
        turnCompleted: Bool,
        claudeProjectsRoot: URL
    ) -> ContextHealth? {
        guard let fd = RexTranscriptReader.openConfinedClaudeTranscript(
            candidatePath: candidatePath,
            workspaceRoot: workspaceRoot,
            claudeProjectsRoot: claudeProjectsRoot
        ) else {
            return nil
        }
        defer { Darwin.close(fd) }

        var st = stat()
        guard fstat(fd, &st) == 0, st.st_size >= 0 else { return nil }
        let fileSize = UInt64(st.st_size)
        let inode = UInt64(st.st_ino)

        let prev = rexCache[threadID]
        let isSameFile = prev?.path == candidatePath && prev?.inode == inode
        let deltaBytes: UInt64 = (isSameFile && fileSize >= (prev?.lastParsedSize ?? 0))
            ? (fileSize - (prev?.lastParsedSize ?? 0))
            : fileSize

        // Detect turn completion either explicitly (`turnCompleted == true`) or via hook state transition/update into completed/waiting/failed.
        let hookState = hookSnap?.state
        let hookTurnCompleted: Bool = {
            guard let state = hookState else { return false }
            let isTerminalTurnState = (state == .completed || state == .waiting || state == .failed)
            guard isTerminalTurnState else { return false }
            if let prevState = prev?.lastHookState, prevState == .running {
                return true
            }
            if let updated = hookSnap?.updatedAt, let prevUpdated = prev?.lastHookUpdatedAt, updated > prevUpdated {
                return true
            }
            return false
        }()

        let shouldParse: Bool
        if !isSameFile || prev?.health == nil || fileSize < (prev?.lastParsedSize ?? 0) {
            shouldParse = true
        } else if deltaBytes >= ContextPressure.rexDeltaGateBytes {
            shouldParse = true
        } else if (turnCompleted || hookTurnCompleted) && fileSize != (prev?.lastParsedSize ?? 0) {
            shouldParse = true
        } else {
            shouldParse = false
        }

        if !shouldParse {
            if var updatedPrev = prev {
                updatedPrev.lastHookState = hookState ?? updatedPrev.lastHookState
                updatedPrev.lastHookUpdatedAt = hookSnap?.updatedAt ?? updatedPrev.lastHookUpdatedAt
                rexCache[threadID] = updatedPrev
            }
            return prev?.health
        }

        // Read tail of confined FD to find the latest assistant `usage` entry.
        let readBytes = Int(min(fileSize, ContextPressure.rexTailReadBytes))
        guard readBytes > 0 else { return prev?.health }
        let offset = fileSize - UInt64(readBytes)
        guard lseek(fd, off_t(offset), SEEK_SET) >= 0 else { return prev?.health }

        var buf = Data(count: readBytes)
        var totalRead = 0
        let ok: Bool = buf.withUnsafeMutableBytes { raw in
            guard let base = raw.baseAddress else { return false }
            while totalRead < readBytes {
                let n = Darwin.read(fd, base.advanced(by: totalRead), readBytes - totalRead)
                if n > 0 {
                    totalRead += n
                } else if n == 0 {
                    break
                } else {
                    if errno == EINTR { continue }
                    return false
                }
            }
            return true
        }
        guard ok else { return prev?.health }
        buf.count = totalRead
        rexParseCounts[threadID, default: 0] += 1

        // If we sought mid-file, drop the potentially truncated first line.
        let parseData: Data
        if offset > 0, let firstNL = buf.firstIndex(of: 0x0A), buf.index(after: firstNL) < buf.endIndex {
            parseData = Data(buf[buf.index(after: firstNL)...])
        } else {
            parseData = buf
        }

        let health: ContextHealth?
        if let usage = ContextPressure.parseLatestClaudeUsage(from: parseData) {
            let limit = ContextPressure.limitTokens(forModel: usage.model ?? modelSlug, provider: "claude")
            health = ContextHealth(estimatedTokens: usage.tokens, limitTokens: limit, isApproximate: false)
        } else {
            health = prev?.health
        }

        rexCache[threadID] = RexCacheEntry(
            path: candidatePath,
            inode: inode,
            lastParsedSize: fileSize,
            lastHookState: hookState,
            lastHookUpdatedAt: hookSnap?.updatedAt,
            health: health
        )
        return health
    }
}
