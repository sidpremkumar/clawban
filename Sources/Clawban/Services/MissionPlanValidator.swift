import Foundation

/// Pure, off-MainActor validator for mission stage DAGs, `write_scopes` globs / `new:` paths, and Wave grouping.
///
/// Diagnostic codes:
/// - `PKT-GRAPH-001`: unknown or malformed stage dependency reference
/// - `PKT-GRAPH-002`: cycle in stage dependency graph (reports exact cycle path, e.g. `S1 -> S2 -> S1`)
/// - `PKT-SCOPE-001`: invalid `write_scopes` pattern (length > 1024, leading `/`, `.` / `..`, invalid `new:` path,
///   within-stage `new:` parent/child conflict, or invalid `size`)
/// - `PKT-SCOPE-002`: unordered stage pair has overlapping `write_scopes` (matching against `git ls-tree -r -z HEAD`
///   when a workspace root is available, checking `new:` vs `new:` / `new:` vs glob, and falling back to bounded
///   segment-level glob intersection when no repo tree exists)
enum MissionPlanValidator {
    static let maxGlobLength = 1024
    static let validSizes: Set<String> = ["XS", "S", "M", "L", "XL"]

    struct StageInput: Sendable {
        var title: String
        var brief: String
        var deps: [String]?
        var writeScopes: [String]?
        var size: String?
    }

    struct ValidationIssue: Error, Equatable, Hashable, Sendable {
        var code: String
        var message: String

        var formatted: String { "\(code): \(message)" }
    }

    struct ValidationResult: Sendable {
        var stages: [MissionStage]
        /// 1-based Wave number per stage ID.
        var wavesByID: [UUID: Int]
        var issues: [ValidationIssue]

        var isValid: Bool { issues.isEmpty }
    }

    // MARK: Parsed Scope

    enum ParsedScope: Equatable, Hashable, Sendable {
        case glob(normalized: String, segments: [String])
        case newPath(normalized: String, segments: [String])

        var display: String {
            switch self {
            case .glob(let n, _): n
            case .newPath(let n, _): "new: \(n)"
            }
        }
    }

    // MARK: Public Validation API

    /// Validates stage specs off the MainActor, loading the repo's `HEAD` tree when `workspaceRoot` is a git repo.
    static func validate(
        specs: [StageInput],
        workspaceRoot: String?,
        repoFileLoader: (@Sendable (String) async -> [String]?)? = nil
    ) async -> ValidationResult {
        let repoFiles: [String]?
        if let root = workspaceRoot?.trimmingCharacters(in: .whitespacesAndNewlines), !root.isEmpty {
            if let loader = repoFileLoader {
                repoFiles = await loader(root)
            } else {
                repoFiles = await loadRepoFiles(workspaceRoot: root)
            }
        } else {
            repoFiles = nil
        }
        return await Task.detached(priority: .userInitiated) {
            validateSync(specs: specs, repoFiles: repoFiles)
        }.value
    }

    /// Synchronous pure validation (callable off MainActor or directly in unit tests with an explicit `repoFiles` snapshot).
    static func validateSync(specs: [StageInput], repoFiles: [String]?) -> ValidationResult {
        let n = specs.count
        let stageIDs = (0..<n).map { _ in UUID() }
        let usesDAG = specs.contains { $0.deps != nil }
        var issues: [ValidationIssue] = []

        // 1. PKT-GRAPH-001: resolve dep tags (S1..Sn) to stable UUIDs.
        var depIndicesByStage: [[Int]] = Array(repeating: [], count: n)
        if usesDAG {
            for i in 0..<n {
                let rawDeps = specs[i].deps ?? []
                var resolved: [Int] = []
                var seen = Set<Int>()
                for raw in rawDeps {
                    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard let targetIdx = parseStageTag(trimmed, count: n) else {
                        let rangeText = n == 1 ? "S1" : "S1..S\(n)"
                        issues.append(ValidationIssue(
                            code: "PKT-GRAPH-001",
                            message: "Stage \(stageTag(i)) depends on unknown stage \"\(trimmed)\" (valid stages: \(rangeText))."
                        ))
                        continue
                    }
                    if seen.insert(targetIdx).inserted {
                        resolved.append(targetIdx)
                    }
                }
                depIndicesByStage[i] = resolved
            }
        }

        // 2. PKT-GRAPH-002: detect cycles and report exact cycle path (e.g. S1 -> S2 -> S1).
        if usesDAG {
            let cyclePaths = findCycles(adjacency: depIndicesByStage)
            for path in cyclePaths {
                let rendered = path.map { stageTag($0) }.joined(separator: " -> ")
                issues.append(ValidationIssue(
                    code: "PKT-GRAPH-002",
                    message: "Dependency cycle detected: \(rendered)."
                ))
            }
        }

        // 3. PKT-SCOPE-001: validate sizes, globs, and `new:` paths (including within-stage `new:` prefix conflicts).
        var parsedScopesByStage: [[ParsedScope]] = Array(repeating: [], count: n)
        var normalizedScopesByStage: [[String]?] = Array(repeating: nil, count: n)
        var normalizedSizes: [String?] = Array(repeating: nil, count: n)

        for i in 0..<n {
            if let rawSize = specs[i].size {
                let trimmed = rawSize.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
                if !trimmed.isEmpty {
                    if validSizes.contains(trimmed) {
                        normalizedSizes[i] = trimmed
                    } else {
                        issues.append(ValidationIssue(
                            code: "PKT-SCOPE-001",
                            message: "Stage \(stageTag(i)) has invalid size \"\(rawSize)\" (expected one of XS, S, M, L, XL)."
                        ))
                    }
                }
            }

            if let rawScopes = specs[i].writeScopes {
                var parsed: [ParsedScope] = []
                var normalized: [String] = []
                for raw in rawScopes {
                    switch parseScope(raw, stageLabel: stageTag(i)) {
                    case .success(let scope):
                        parsed.append(scope)
                        normalized.append(scope.display)
                    case .failure(let issue):
                        issues.append(issue)
                    }
                }
                // Within-stage `new:` exact / parent-child prefix conflict check.
                let newEntries = parsed.compactMap { scope -> (normalized: String, segments: [String])? in
                    if case .newPath(let norm, let segs) = scope { return (norm, segs) }
                    return nil
                }
                if newEntries.count >= 2 {
                    for a in 0..<(newEntries.count - 1) {
                        for b in (a + 1)..<newEntries.count {
                            if pathsHavePrefixConflict(newEntries[a].segments, newEntries[b].segments) {
                                issues.append(ValidationIssue(
                                    code: "PKT-SCOPE-001",
                                    message: "Stage \(stageTag(i)) declares conflicting new: paths \"new: \(newEntries[a].normalized)\" and \"new: \(newEntries[b].normalized)\"."
                                ))
                            }
                        }
                    }
                }
                parsedScopesByStage[i] = parsed
                normalizedScopesByStage[i] = normalized.isEmpty ? nil : normalized
            }
        }

        // 4. PKT-SCOPE-002: unordered stage pair write_scopes overlap check.
        if usesDAG {
            let ancestors = computeTransitiveAncestors(adjacency: depIndicesByStage)
            let splitRepoFiles: [(path: String, segments: [String])]? = repoFiles.map { files in
                files.map { ($0, $0.split(separator: "/").map(String.init)) }
            }
            for i in 0..<n {
                guard !parsedScopesByStage[i].isEmpty else { continue }
                for j in (i + 1)..<n {
                    guard !parsedScopesByStage[j].isEmpty else { continue }
                    // Ordered if j transitively depends on i, or i transitively depends on j.
                    if ancestors[j].contains(i) || ancestors[i].contains(j) { continue }
                    if let conflict = findScopeOverlap(
                        parsedScopesByStage[i],
                        stageA: stageTag(i),
                        parsedScopesByStage[j],
                        stageB: stageTag(j),
                        splitRepoFiles: splitRepoFiles
                    ) {
                        issues.append(ValidationIssue(
                            code: "PKT-SCOPE-002",
                            message: conflict
                        ))
                    }
                }
            }
        }

        // 5. Build MissionStage records & compute 1-based Waves.
        var stages: [MissionStage] = []
        stages.reserveCapacity(n)
        for i in 0..<n {
            let depUUIDs: [UUID]? = usesDAG ? depIndicesByStage[i].map { stageIDs[$0] } : nil
            stages.append(MissionStage(
                id: stageIDs[i],
                title: specs[i].title,
                brief: specs[i].brief,
                depStageIDs: depUUIDs,
                writeScopes: normalizedScopesByStage[i],
                size: normalizedSizes[i]
            ))
        }
        let wavesByID = waves(for: stages)
        return ValidationResult(stages: stages, wavesByID: wavesByID, issues: issues)
    }

    // MARK: Wave Computation (Pure)

    /// Computes 1-based Wave numbers from the stage DAG (or sequential 1..n for legacy nil-`depStageIDs` stages).
    /// Pure and cycle-safe (never loops even on corrupted saved data).
    static func waves(for stages: [MissionStage]) -> [UUID: Int] {
        let numbers = waveNumbers(for: stages)
        var out: [UUID: Int] = [:]
        out.reserveCapacity(stages.count)
        for (i, st) in stages.enumerated() {
            out[st.id] = numbers[i]
        }
        return out
    }

    /// Parallel array of 1-based Wave numbers aligned with `stages.indices`.
    static func waveNumbers(for stages: [MissionStage]) -> [Int] {
        let n = stages.count
        guard n > 0 else { return [] }
        var indexByID: [UUID: Int] = [:]
        indexByID.reserveCapacity(n)
        for (i, st) in stages.enumerated() { indexByID[st.id] = i }

        var memo: [Int?] = Array(repeating: nil, count: n)
        var visiting = Set<Int>()

        func compute(_ i: Int) -> Int {
            if let cached = memo[i] { return cached }
            if !visiting.insert(i).inserted { return 1 } // defensive cycle guard
            defer { visiting.remove(i) }
            let prereqs: [Int]
            if let depIDs = stages[i].depStageIDs {
                prereqs = depIDs.compactMap { indexByID[$0] }.filter { $0 != i }
            } else {
                prereqs = i > 0 ? [i - 1] : []
            }
            let wave: Int
            if prereqs.isEmpty {
                wave = 1
            } else {
                var maxPrereq = 0
                for p in prereqs {
                    let w = compute(p)
                    if w > maxPrereq { maxPrereq = w }
                }
                wave = maxPrereq + 1
            }
            memo[i] = wave
            return wave
        }

        return (0..<n).map { compute($0) }
    }

    /// Stages grouped into ascending 1-based Waves, preserving stage order within each Wave.
    static func waveGroups(for stages: [MissionStage]) -> [(wave: Int, indices: [Int])] {
        let nums = waveNumbers(for: stages)
        var byWave: [Int: [Int]] = [:]
        for (i, w) in nums.enumerated() {
            byWave[w, default: []].append(i)
        }
        return byWave.keys.sorted().map { ($0, byWave[$0]!) }
    }

    // MARK: Runtime Scope Overlap Check

    /// Checks whether two stages' raw `writeScopes` overlap (returns a human-readable conflict description, or `nil`).
    /// Uses bounded segment-level glob intersection when `repoFiles` is nil.
    static func scopesOverlap(
        _ scopesA: [String],
        stageA: String,
        _ scopesB: [String],
        stageB: String,
        repoFiles: [String]? = nil
    ) -> String? {
        var parsedA: [ParsedScope] = []
        for raw in scopesA {
            if case .success(let p) = parseScope(raw, stageLabel: stageA) { parsedA.append(p) }
            else { return "\(stageA) has an invalid write_scope \"\(raw)\"." }
        }
        var parsedB: [ParsedScope] = []
        for raw in scopesB {
            if case .success(let p) = parseScope(raw, stageLabel: stageB) { parsedB.append(p) }
            else { return "\(stageB) has an invalid write_scope \"\(raw)\"." }
        }
        let splitRepoFiles: [(path: String, segments: [String])]? = repoFiles.map { files in
            files.map { ($0, $0.split(separator: "/").map(String.init)) }
        }
        return findScopeOverlap(parsedA, stageA: stageA, parsedB, stageB: stageB, splitRepoFiles: splitRepoFiles)
    }

    // MARK: Git Base-Tree Loader (Off MainActor)

    /// Loads repo-relative tracked file paths from `git ls-tree -r -z --name-only HEAD` off the MainActor.
    /// Returns `nil` if `workspaceRoot` is not a git repo, has no `HEAD`, or git fails/times out.
    static func loadRepoFiles(workspaceRoot: String, timeout: TimeInterval = 10) async -> [String]? {
        let expanded = (workspaceRoot as NSString).expandingTildeInPath
        return await Task.detached(priority: .userInitiated) {
            loadRepoFilesSync(expandedRoot: expanded, timeout: timeout)
        }.value
    }

    private static func loadRepoFilesSync(expandedRoot: String, timeout: TimeInterval) -> [String]? {
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: expandedRoot, isDirectory: &isDir), isDir.boolValue else {
            return nil
        }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        p.arguments = ["-C", expandedRoot, "ls-tree", "-r", "-z", "--name-only", "HEAD"]
        let out = Pipe()
        p.standardOutput = out
        p.standardError = FileHandle.nullDevice
        p.standardInput = FileHandle.nullDevice
        guard (try? p.run()) != nil else { return nil }
        let killer = DispatchWorkItem { if p.isRunning { p.terminate() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + timeout, execute: killer)
        let data = out.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        killer.cancel()
        guard p.terminationStatus == 0 else { return nil }
        if data.isEmpty { return [] }
        return data.split(separator: 0).compactMap { slice in
            let s = String(decoding: slice, as: UTF8.self)
            return s.isEmpty ? nil : s
        }
    }

    // MARK: Internal Graph Helpers

    private static func stageTag(_ index: Int) -> String { "S\(index + 1)" }

    private static func parseStageTag(_ raw: String, count: Int) -> Int? {
        let upper = raw.uppercased()
        guard upper.hasPrefix("S"), let num = Int(upper.dropFirst()), num >= 1, num <= count else { return nil }
        return num - 1
    }

    private static func findCycles(adjacency: [[Int]]) -> [[Int]] {
        let n = adjacency.count
        var color = Array(repeating: 0, count: n) // 0=unvisited, 1=visiting, 2=visited
        var stack: [Int] = []
        var cycles: [[Int]] = []
        var seenSignatures = Set<String>()

        func dfs(_ u: Int) {
            color[u] = 1
            stack.append(u)
            for v in adjacency[u] {
                if color[v] == 1 {
                    if let idx = stack.firstIndex(of: v) {
                        let cycle = Array(stack[idx...]) + [v]
                        let sig = cycle.map(String.init).joined(separator: ",")
                        if seenSignatures.insert(sig).inserted {
                            cycles.append(cycle)
                        }
                    }
                } else if color[v] == 0 {
                    dfs(v)
                }
            }
            stack.removeLast()
            color[u] = 2
        }

        for i in 0..<n where color[i] == 0 {
            dfs(i)
        }
        return cycles
    }

    private static func computeTransitiveAncestors(adjacency: [[Int]]) -> [Set<Int>] {
        let n = adjacency.count
        var result: [Set<Int>] = Array(repeating: [], count: n)
        for i in 0..<n {
            var visited = Set<Int>()
            var queue = adjacency[i]
            var head = 0
            while head < queue.count {
                let cur = queue[head]
                head += 1
                if visited.insert(cur).inserted {
                    queue.append(contentsOf: adjacency[cur])
                }
            }
            result[i] = visited
        }
        return result
    }

    // MARK: Scope Parsing & Validation (PKT-SCOPE-001)

    enum ScopeParseError: Error { case invalid(ValidationIssue) }

    static func parseScope(_ raw: String, stageLabel: String) -> Result<ParsedScope, ValidationIssue> {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return .failure(ValidationIssue(code: "PKT-SCOPE-001", message: "Stage \(stageLabel) has an empty write_scope entry."))
        }
        guard trimmed.count <= maxGlobLength else {
            return .failure(ValidationIssue(
                code: "PKT-SCOPE-001",
                message: "Stage \(stageLabel) has a write_scope exceeding \(maxGlobLength) characters (\(trimmed.count) chars)."
            ))
        }
        let lower = trimmed.lowercased()
        let isNew = lower.hasPrefix("new:")
        let pathPart: String
        if isNew {
            pathPart = String(trimmed.dropFirst(4)).trimmingCharacters(in: .whitespacesAndNewlines)
            guard !pathPart.isEmpty else {
                return .failure(ValidationIssue(
                    code: "PKT-SCOPE-001",
                    message: "Stage \(stageLabel) has an empty `new:` write_scope path."
                ))
            }
            if pathPart.contains("*") || pathPart.contains("?") || pathPart.contains("[") || pathPart.contains("]") {
                return .failure(ValidationIssue(
                    code: "PKT-SCOPE-001",
                    message: "Stage \(stageLabel) `new: \(pathPart)` must be a concrete path without glob wildcards."
                ))
            }
        } else {
            pathPart = trimmed
        }

        guard pathPart.count <= maxGlobLength else {
            return .failure(ValidationIssue(
                code: "PKT-SCOPE-001",
                message: "Stage \(stageLabel) write_scope \"\(pathPart.prefix(40))…\" exceeds \(maxGlobLength) characters."
            ))
        }
        if pathPart.hasPrefix("/") || pathPart.hasPrefix("~") {
            return .failure(ValidationIssue(
                code: "PKT-SCOPE-001",
                message: "Stage \(stageLabel) write_scope \"\(trimmed)\" must be repo-relative (no leading `/` or `~`)."
            ))
        }
        if pathPart.contains("\\") || pathPart.contains("\0") {
            return .failure(ValidationIssue(
                code: "PKT-SCOPE-001",
                message: "Stage \(stageLabel) write_scope \"\(trimmed)\" contains an invalid path character."
            ))
        }
        let rawSegments = pathPart.split(separator: "/", omittingEmptySubsequences: false).map(String.init)
        for seg in rawSegments {
            if seg.isEmpty {
                return .failure(ValidationIssue(
                    code: "PKT-SCOPE-001",
                    message: "Stage \(stageLabel) write_scope \"\(trimmed)\" has an empty path segment (no `//` or trailing `/`)."
                ))
            }
            if seg == "." || seg == ".." {
                return .failure(ValidationIssue(
                    code: "PKT-SCOPE-001",
                    message: "Stage \(stageLabel) write_scope \"\(trimmed)\" cannot contain `.` or `..` path segments."
                ))
            }
            if !isNew, !isValidGlobSegment(seg) {
                return .failure(ValidationIssue(
                    code: "PKT-SCOPE-001",
                    message: "Stage \(stageLabel) write_scope \"\(trimmed)\" has an invalid glob character class in segment \"\(seg)\"."
                ))
            }
        }
        return .success(isNew ? .newPath(normalized: pathPart, segments: rawSegments) : .glob(normalized: pathPart, segments: rawSegments))
    }

    /// True when `a` and `b` are equal or one is a strict directory ancestor of the other.
    static func pathsHavePrefixConflict(_ a: [String], _ b: [String]) -> Bool {
        let common = min(a.count, b.count)
        guard common > 0 else { return false }
        for k in 0..<common {
            if a[k] != b[k] { return false }
        }
        return true
    }

    // MARK: Scope Overlap Detection (PKT-SCOPE-002)

    private static func findScopeOverlap(
        _ scopesA: [ParsedScope],
        stageA: String,
        _ scopesB: [ParsedScope],
        stageB: String,
        splitRepoFiles: [(path: String, segments: [String])]?
    ) -> String? {
        var globsA: [(normalized: String, segments: [String])] = []
        var newsA: [(normalized: String, segments: [String])] = []
        for s in scopesA {
            switch s {
            case .glob(let n, let segs): globsA.append((n, segs))
            case .newPath(let n, let segs): newsA.append((n, segs))
            }
        }
        var globsB: [(normalized: String, segments: [String])] = []
        var newsB: [(normalized: String, segments: [String])] = []
        for s in scopesB {
            switch s {
            case .glob(let n, let segs): globsB.append((n, segs))
            case .newPath(let n, let segs): newsB.append((n, segs))
            }
        }

        // 1. `new:` vs `new:` (exact match or parent/child prefix conflict).
        for a in newsA {
            for b in newsB {
                if pathsHavePrefixConflict(a.segments, b.segments) {
                    return "Unordered stages \(stageA) and \(stageB) declare conflicting new: paths (\"new: \(a.normalized)\" vs \"new: \(b.normalized)\"). Add a dependency or separate their paths."
                }
            }
        }

        // 2. `new:` vs glob (both directions).
        for nA in newsA {
            for gB in globsB {
                if newPathConflictsWithGlob(newSegments: nA.segments, globSegments: gB.segments) {
                    return "Unordered stages \(stageA) and \(stageB) have overlapping write_scopes on \"\(nA.normalized)\" (\(stageA): \"new: \(nA.normalized)\", \(stageB): \"\(gB.normalized)\"). Add a dependency or narrow write_scopes."
                }
            }
        }
        for nB in newsB {
            for gA in globsA {
                if newPathConflictsWithGlob(newSegments: nB.segments, globSegments: gA.segments) {
                    return "Unordered stages \(stageA) and \(stageB) have overlapping write_scopes on \"\(nB.normalized)\" (\(stageA): \"\(gA.normalized)\", \(stageB): \"new: \(nB.normalized)\"). Add a dependency or narrow write_scopes."
                }
            }
        }

        // 3. glob vs glob.
        guard !globsA.isEmpty, !globsB.isEmpty else { return nil }
        if let files = splitRepoFiles {
            // Base-tree expansion against `git ls-tree -r -z HEAD` naming the exact conflicting file.
            var matchedA = Array(repeating: false, count: globsA.count)
            var matchedB = Array(repeating: false, count: globsB.count)
            for file in files {
                var firstA: Int?
                for idx in globsA.indices where firstA == nil || !matchedA[idx] {
                    if globMatchesPath(pattern: globsA[idx].segments, path: file.segments) {
                        matchedA[idx] = true
                        if firstA == nil { firstA = idx }
                    }
                }
                var firstB: Int?
                for idx in globsB.indices where (firstA != nil && firstB == nil) || !matchedB[idx] {
                    if globMatchesPath(pattern: globsB[idx].segments, path: file.segments) {
                        matchedB[idx] = true
                        if firstB == nil { firstB = idx }
                    }
                }
                if let aIdx = firstA, let bIdx = firstB {
                    return "Unordered stages \(stageA) and \(stageB) have overlapping write_scopes on \"\(file.path)\" (\(stageA): \"\(globsA[aIdx].normalized)\", \(stageB): \"\(globsB[bIdx].normalized)\"). Add a dependency or narrow write_scopes."
                }
            }
            // Fallback for untracked/new directories: when neither glob matched any tracked HEAD file,
            // run segment-level glob intersection so overlapping globs over new directories still trigger PKT-SCOPE-002.
            for i in globsA.indices where !matchedA[i] {
                for j in globsB.indices where !matchedB[j] {
                    if globsIntersect(globsA[i].segments, globsB[j].segments) {
                        return "Unordered stages \(stageA) and \(stageB) have overlapping write_scopes (\"\(globsA[i].normalized)\" intersects \"\(globsB[j].normalized)\"). Add a dependency or narrow write_scopes."
                    }
                }
            }
            return nil
        } else {
            // Fallback: bounded segment-level glob intersection when no repo snapshot exists.
            for gA in globsA {
                for gB in globsB {
                    if globsIntersect(gA.segments, gB.segments) {
                        return "Unordered stages \(stageA) and \(stageB) have overlapping write_scopes (\"\(gA.normalized)\" intersects \"\(gB.normalized)\"). Add a dependency or narrow write_scopes."
                    }
                }
            }
            return nil
        }
    }

    /// True if a `new:` path conflicts with a glob pattern:
    /// - the glob matches the `new:` path directly, OR
    /// - the glob can match any descendant under `new:` (i.e. intersects `<newPath>/**`), OR
    /// - the glob matches a strict ancestor path of `new:` (file-vs-directory collision).
    static func newPathConflictsWithGlob(newSegments: [String], globSegments: [String]) -> Bool {
        if globMatchesPath(pattern: globSegments, path: newSegments) { return true }
        if globsIntersect(globSegments, newSegments + ["**"]) { return true }
        if newSegments.count > 1 {
            for k in 1..<newSegments.count {
                if globMatchesPath(pattern: globSegments, path: Array(newSegments[0..<k])) {
                    return true
                }
            }
        }
        return false
    }

    // MARK: Bounded Segment-Level Glob Matcher & Intersector

    /// Matches a repo-relative glob against a concrete repo-relative path (segment-level DP, O(P * S)).
    static func globMatchesPath(pattern: [String], path: [String]) -> Bool {
        let m = pattern.count, n = path.count
        var dp = Array(repeating: Array(repeating: false, count: n + 1), count: m + 1)
        dp[m][n] = true
        for i in stride(from: m - 1, through: 0, by: -1) {
            if pattern[i] == "**" {
                dp[i][n] = dp[i + 1][n]
            }
        }
        for i in stride(from: m - 1, through: 0, by: -1) {
            for j in stride(from: n - 1, through: 0, by: -1) {
                if pattern[i] == "**" {
                    dp[i][j] = dp[i + 1][j] || dp[i][j + 1]
                } else {
                    dp[i][j] = segmentMatches(pattern: pattern[i], literal: path[j]) && dp[i + 1][j + 1]
                }
            }
        }
        return dp[0][0]
    }

    /// Bounded segment-level glob intersection: true iff there exists a path matching both `a` and `b`.
    static func globsIntersect(_ a: [String], _ b: [String]) -> Bool {
        let m = a.count, n = b.count
        var dp = Array(repeating: Array(repeating: false, count: n + 1), count: m + 1)
        dp[m][n] = true
        for i in stride(from: m - 1, through: 0, by: -1) {
            if a[i] == "**" { dp[i][n] = dp[i + 1][n] }
        }
        for j in stride(from: n - 1, through: 0, by: -1) {
            if b[j] == "**" { dp[m][j] = dp[m][j + 1] }
        }
        for i in stride(from: m - 1, through: 0, by: -1) {
            for j in stride(from: n - 1, through: 0, by: -1) {
                if a[i] == "**" {
                    dp[i][j] = dp[i + 1][j] || dp[i][j + 1]
                } else if b[j] == "**" {
                    dp[i][j] = dp[i][j + 1] || dp[i + 1][j]
                } else {
                    dp[i][j] = segmentsIntersect(a[i], b[j]) && dp[i + 1][j + 1]
                }
            }
        }
        return dp[0][0]
    }

    // MARK: Single-Segment Tokenization, Matching & Intersection

    private enum SegToken: Equatable {
        case star
        case anyChar
        case literal(Character)
        case charClass(CharClass)
    }

    private struct CharClass: Equatable {
        var negated: Bool
        var singles: Set<Character>
        var ranges: [(ClosedRange<UInt32>)]

        static func == (lhs: CharClass, rhs: CharClass) -> Bool {
            lhs.negated == rhs.negated && lhs.singles == rhs.singles && lhs.ranges.count == rhs.ranges.count
                && zip(lhs.ranges, rhs.ranges).allSatisfy { $0 == $1 }
        }

        func matches(_ ch: Character) -> Bool {
            guard ch != "/" else { return false }
            let hit: Bool
            if singles.contains(ch) {
                hit = true
            } else if let scalar = ch.unicodeScalars.first, ch.unicodeScalars.count == 1 {
                hit = ranges.contains { $0.contains(scalar.value) }
            } else {
                hit = false
            }
            return negated ? !hit : hit
        }

        func intersects(_ other: CharClass) -> Bool {
            // Check explicit candidates from both classes plus printable ASCII (covers negated classes).
            for c in singles where other.matches(c) { return true }
            for c in other.singles where matches(c) { return true }
            for r in ranges {
                if let u = UnicodeScalar(r.lowerBound), other.matches(Character(u)) { return true }
                if let u = UnicodeScalar(r.upperBound), other.matches(Character(u)) { return true }
            }
            for r in other.ranges {
                if let u = UnicodeScalar(r.lowerBound), matches(Character(u)) { return true }
                if let u = UnicodeScalar(r.upperBound), matches(Character(u)) { return true }
            }
            for code: UInt32 in 32...126 where code != 47 { // printable ASCII excluding '/'
                if let u = UnicodeScalar(code) {
                    let ch = Character(u)
                    if matches(ch) && other.matches(ch) { return true }
                }
            }
            return false
        }
    }

    private static func isValidGlobSegment(_ seg: String) -> Bool {
        tokenizeSegment(seg) != nil
    }

    private static func tokenizeSegment(_ seg: String) -> [SegToken]? {
        let chars = Array(seg)
        var tokens: [SegToken] = []
        tokens.reserveCapacity(chars.count)
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if c == "*" {
                if tokens.last != .star { tokens.append(.star) }
                i += 1
            } else if c == "?" {
                tokens.append(.anyChar)
                i += 1
            } else if c == "[" {
                i += 1
                var negated = false
                if i < chars.count && (chars[i] == "!" || chars[i] == "^") {
                    negated = true
                    i += 1
                }
                var singles = Set<Character>()
                var ranges: [ClosedRange<UInt32>] = []
                var closed = false
                var count = 0
                while i < chars.count {
                    if chars[i] == "]" && count > 0 {
                        closed = true
                        i += 1
                        break
                    }
                    let startChar = chars[i]
                    if i + 2 < chars.count && chars[i + 1] == "-" && chars[i + 2] != "]" {
                        let endChar = chars[i + 2]
                        if let s1 = startChar.unicodeScalars.first, startChar.unicodeScalars.count == 1,
                           let s2 = endChar.unicodeScalars.first, endChar.unicodeScalars.count == 1,
                           s1.value <= s2.value {
                            ranges.append(s1.value...s2.value)
                        } else {
                            return nil
                        }
                        i += 3
                        count += 1
                    } else {
                        singles.insert(startChar)
                        i += 1
                        count += 1
                    }
                }
                guard closed, count > 0 else { return nil }
                tokens.append(.charClass(CharClass(negated: negated, singles: singles, ranges: ranges)))
            } else {
                tokens.append(.literal(c))
                i += 1
            }
        }
        return tokens
    }

    static func segmentMatches(pattern: String, literal: String) -> Bool {
        guard let tokens = tokenizeSegment(pattern) else { return false }
        let chars = Array(literal)
        let m = tokens.count, n = chars.count
        var dp = Array(repeating: Array(repeating: false, count: n + 1), count: m + 1)
        dp[m][n] = true
        for i in stride(from: m - 1, through: 0, by: -1) {
            if tokens[i] == .star { dp[i][n] = dp[i + 1][n] }
        }
        for i in stride(from: m - 1, through: 0, by: -1) {
            for j in stride(from: n - 1, through: 0, by: -1) {
                switch tokens[i] {
                case .star:
                    dp[i][j] = dp[i + 1][j] || dp[i][j + 1]
                case .anyChar:
                    dp[i][j] = dp[i + 1][j + 1]
                case .literal(let c):
                    dp[i][j] = (c == chars[j]) && dp[i + 1][j + 1]
                case .charClass(let cls):
                    dp[i][j] = cls.matches(chars[j]) && dp[i + 1][j + 1]
                }
            }
        }
        return dp[0][0]
    }

    static func segmentsIntersect(_ a: String, _ b: String) -> Bool {
        guard let t1 = tokenizeSegment(a), let t2 = tokenizeSegment(b) else { return false }
        let m = t1.count, n = t2.count
        var dp = Array(repeating: Array(repeating: false, count: n + 1), count: m + 1)
        dp[m][n] = true
        for i in stride(from: m - 1, through: 0, by: -1) {
            if t1[i] == .star { dp[i][n] = dp[i + 1][n] }
        }
        for j in stride(from: n - 1, through: 0, by: -1) {
            if t2[j] == .star { dp[m][j] = dp[m][j + 1] }
        }
        for i in stride(from: m - 1, through: 0, by: -1) {
            for j in stride(from: n - 1, through: 0, by: -1) {
                if t1[i] == .star {
                    dp[i][j] = dp[i + 1][j] || dp[i][j + 1]
                } else if t2[j] == .star {
                    dp[i][j] = dp[i][j + 1] || dp[i + 1][j]
                } else {
                    dp[i][j] = singleTokensIntersect(t1[i], t2[j]) && dp[i + 1][j + 1]
                }
            }
        }
        return dp[0][0]
    }

    private static func singleTokensIntersect(_ a: SegToken, _ b: SegToken) -> Bool {
        switch (a, b) {
        case (.anyChar, _), (_, .anyChar):
            return true
        case (.literal(let c1), .literal(let c2)):
            return c1 == c2
        case (.literal(let c), .charClass(let cls)), (.charClass(let cls), .literal(let c)):
            return cls.matches(c)
        case (.charClass(let c1), .charClass(let c2)):
            return c1.intersects(c2)
        case (.star, _), (_, .star):
            return true
        }
    }
}
