import Darwin
import Foundation

/// Alias exposing the 7-rule worktree safety guard directly alongside `WorktreeManager`.
typealias SafeWorktreeGuard = WorktreeManager

/// Direct Clove / git worktree lifecycle manager and 7-rule safe worktree guard for Rex boards and Board Settings
/// manual sweeps. Never reads or modifies `<repo>/t3.json` (D1, D3) and never touches T3's `Clove.swift` commands.
enum WorktreeManager {
    static let cloveCreateTimeout: TimeInterval = 60
    static let removeOrGitTimeout: TimeInterval = 30
    static let dirtyCheckTimeout: TimeInterval = 5
    static let lsofTimeout: TimeInterval = 5
    static let ghLookupTimeout: TimeInterval = 10
    static let diskUsageTimeout: TimeInterval = 3

    struct CreatedWorktree: Equatable, Sendable {
        var path: String
        var branch: String
        var kind: WorktreeKind
    }

    // MARK: - 7-Rule Safe Worktree Guard Models

    struct CheckFailure: Error, Equatable, Sendable {
        var message: String
        init(_ message: String) { self.message = message }
    }

    struct SafetyPolicy: Equatable, Sendable {
        /// When true, enforces PR-dependent Rules 1 (strictly MERGED PR + HEAD == merged headRefOid)
        /// and 7 (no top-2-level file modified after mergedAt).
        /// Set false for launch-failure rollbacks and explicit user "settle & remove" so abandoned work can be cleaned
        /// while still enforcing dirty, unpushed, lsof, lock, main-root, and allowed-root protections.
        var requireMergedPR: Bool

        init(requireMergedPR: Bool = true) {
            self.requireMergedPR = requireMergedPR
        }

        static let strict = SafetyPolicy(requireMergedPR: true)
        static let localOnly = SafetyPolicy(requireMergedPR: false)
    }

    struct OccupantProcess: Equatable, Hashable, Sendable {
        var pid: Int32
        var command: String
        var cwd: String
    }

    struct PRVerification: Equatable, Hashable, Sendable {
        var url: String?
        var state: String
        var headSHA: String?
        var mergedAt: Date?
    }

    struct GitWorktreeEntry: Equatable, Hashable, Sendable {
        var path: String
        var canonicalPath: String?
        var headSHA: String?
        var branch: String?
        var isBare: Bool = false
        var isDetached: Bool = false
        var isLocked: Bool = false
        var lockReason: String?
        var isPrunable: Bool = false
    }

    struct CloveCloneEntry: Equatable, Hashable, Sendable {
        var path: String
        var branch: String?
        var name: String?
    }

    enum SafetyViolation: Equatable, Hashable, Sendable {
        // Rule 1 (when requireMergedPR == true)
        case missingBranch
        case noMatchingPR(branch: String)
        case closedNotMerged(url: String?)
        case prNotMerged(state: String, url: String?)
        case ambiguousPRMatch(count: Int, branch: String)
        case prLookupFailed(String)
        case missingMergedHeadSHA(url: String?)
        case headSHAMismatch(worktreeHEAD: String, mergedHeadSHA: String)
        case headReadFailed(String)

        // Rule 2
        case dirtyWorktree(changeCount: Int)
        case dirtyCheckFailed(String)

        // Rule 3
        case unpushedCommits(count: Int)
        case unpushedCheckFailed(String)

        // Rule 4 (HARD: never bypassed by force)
        case occupiedByProcess(OccupantProcess)
        case occupantCheckFailed(String)

        // Rule 5 (HARD: never bypassed by force)
        case isMainRepoRoot
        case worktreeLocked(reason: String?)
        case lockCheckFailed(String)

        // Rule 6 (HARD: never bypassed by force)
        case unresolvablePath(String)
        case outsideAllowedRoot(path: String, repoRoot: String)

        // Rule 7 (when requireMergedPR == true)
        case modifiedAfterMerge(file: String, modifiedAt: Date, mergedAt: Date)
        case missingMergedAt(url: String?)

        /// Rule number (1...7) this violation corresponds to.
        var ruleNumber: Int {
            switch self {
            case .missingBranch, .noMatchingPR, .closedNotMerged, .prNotMerged, .ambiguousPRMatch,
                 .prLookupFailed, .missingMergedHeadSHA, .headSHAMismatch, .headReadFailed:
                return 1
            case .dirtyWorktree, .dirtyCheckFailed:
                return 2
            case .unpushedCommits, .unpushedCheckFailed:
                return 3
            case .occupiedByProcess, .occupantCheckFailed:
                return 4
            case .isMainRepoRoot, .worktreeLocked, .lockCheckFailed:
                return 5
            case .unresolvablePath, .outsideAllowedRoot:
                return 6
            case .modifiedAfterMerge, .missingMergedAt:
                return 7
            }
        }

        /// Hard protections that even `force == true` must NEVER bypass (main repo root, worktree lock,
        /// live-process occupancy, and canonical path confinement).
        var isHardProtection: Bool {
            switch self {
            case .occupiedByProcess, .occupantCheckFailed,
                 .isMainRepoRoot, .worktreeLocked, .lockCheckFailed,
                 .unresolvablePath, .outsideAllowedRoot:
                return true
            default:
                return false
            }
        }

        /// Concise, user-facing reason shown in Board Settings (`Kept: <summary>`) and error messages.
        var summary: String {
            switch self {
            case .missingBranch:
                return "Detached HEAD (no branch to verify PR)"
            case .noMatchingPR(let branch):
                return "No PR found for branch \(branch)"
            case .closedNotMerged:
                return "PR closed without merge"
            case .prNotMerged(let state, _):
                return "PR is \(state.lowercased()), not merged"
            case .ambiguousPRMatch(let count, let branch):
                return "Ambiguous PR match (\(count) PRs for \(branch))"
            case .prLookupFailed(let detail):
                return "PR check failed: \(detail)"
            case .missingMergedHeadSHA:
                return "Merged PR is missing head commit SHA"
            case .headSHAMismatch(let head, let merged):
                return "HEAD (\(head.prefix(7))) does not match merged PR (\(merged.prefix(7)))"
            case .headReadFailed(let detail):
                return "Could not read HEAD: \(detail)"
            case .dirtyWorktree(let count):
                return count == 1 ? "1 uncommitted change" : "\(count) uncommitted changes"
            case .dirtyCheckFailed(let detail):
                return "Working tree check failed: \(detail)"
            case .unpushedCommits(let count):
                return count == 1 ? "1 unpushed commit" : "\(count) unpushed commits"
            case .unpushedCheckFailed(let detail):
                return "Unpushed commit check failed: \(detail)"
            case .occupiedByProcess(let proc):
                return "Occupied by \(proc.command) (pid \(proc.pid))"
            case .occupantCheckFailed(let detail):
                return "Process check failed: \(detail)"
            case .isMainRepoRoot:
                return "Main repository root"
            case .worktreeLocked(let reason):
                if let reason, !reason.isEmpty {
                    return "Worktree is locked (\(reason))"
                }
                return "Worktree is locked"
            case .lockCheckFailed(let detail):
                return "Lock check failed: \(detail)"
            case .unresolvablePath(let path):
                return "Unresolvable path: \(path)"
            case .outsideAllowedRoot:
                return "Outside allowed worktree root"
            case .modifiedAfterMerge(let file, _, _):
                return "File modified after merge (\(file))"
            case .missingMergedAt:
                return "Merged PR is missing merge timestamp"
            }
        }
    }

    struct SafetyReport: Equatable, Sendable {
        var repoRoot: String
        var worktreePath: String
        var canonicalRepoRoot: String?
        var canonicalWorktreePath: String?
        var branch: String?
        var headSHA: String?
        var policy: SafetyPolicy
        var pr: PRVerification?
        var violations: [SafetyViolation]

        var isSafe: Bool { violations.isEmpty }
        var hasHardViolation: Bool { violations.contains(where: \.isHardProtection) }
        var hardViolations: [SafetyViolation] { violations.filter(\.isHardProtection) }
        var primaryReason: String? { violations.first?.summary }

        /// True when the only violations are live-process occupancy (used by Rex preflight BEFORE closing the target pane).
        var isSafeIgnoringOccupancy: Bool {
            violations.allSatisfy { v in
                if case .occupiedByProcess = v { return true }
                return false
            }
        }
    }

    struct WorktreeCandidate: Identifiable, Equatable, Sendable {
        var id: String { canonicalPath }
        var path: String
        var canonicalPath: String
        var branch: String?
        var kind: WorktreeKind
        var isTrackedByClawban: Bool
        var cardTitle: String?
        var diskBytes: UInt64?
        var safety: SafetyReport

        /// Passes all 7 safety rules (strict merged PR).
        var isRemovable: Bool { safety.isSafe }

        /// Default sweep selection (Tanner A4): ONLY Clawban-tracked worktrees whose PR is strictly MERGED
        /// and verified by all 7 rules. Untracked and closed-unmerged worktrees are never pre-selected.
        var isDefaultSelected: Bool { isTrackedByClawban && safety.isSafe }
    }

    struct SweepIssue: Equatable, Sendable {
        var path: String
        var branch: String?
        var reason: String
    }

    struct SweepResult: Equatable, Sendable {
        var removedPaths: [String] = []
        var skipped: [SweepIssue] = []
        var failed: [SweepIssue] = []
        var reclaimedBytes: UInt64 = 0
    }

    enum WorktreeError: LocalizedError, Equatable {
        case invalidRef(String)
        case invalidRepo(String)
        case dirtyWorktree(String)
        case forkedClone(String)
        case unsafeWorktree(SafetyReport)
        case commandFailed(String)

        var errorDescription: String? {
            switch self {
            case .invalidRef(let r):
                return "Invalid git ref \"\(r)\"."
            case .invalidRepo(let p):
                return "Repository path is not a valid git repository: \(p)"
            case .dirtyWorktree(let p):
                return "Worktree has uncommitted changes and was not deleted: \(p)"
            case .forkedClone(let detail):
                return detail
            case .unsafeWorktree(let report):
                let reasons = report.violations.map(\.summary).joined(separator: "; ")
                return "Refusing to remove worktree \(report.worktreePath): \(reasons.isEmpty ? "safety check failed" : reasons)"
            case .commandFailed(let detail):
                return detail
            }
        }
    }

    // MARK: - Canonical Path & Ref Helpers

    /// Single unified git ref validator (`\A[A-Za-z0-9][A-Za-z0-9._/-]{0,119}\z`), rejecting newlines, `..`, `@{`,
    /// `//`, `.lock`, leading `-`, and trailing `.` or `/`.
    static func isValidRef(_ ref: String) -> Bool {
        let bytes = Array(ref.utf8)
        guard !bytes.isEmpty, bytes.count <= 120 else { return false }
        func isAlnum(_ b: UInt8) -> Bool {
            (b >= 48 && b <= 57) || (b >= 65 && b <= 90) || (b >= 97 && b <= 122)
        }
        func isAllowed(_ b: UInt8) -> Bool {
            isAlnum(b) || b == 46 || b == 95 || b == 47 || b == 45 // . _ / -
        }
        guard isAlnum(bytes[0]), bytes.allSatisfy(isAllowed) else { return false }
        if ref.contains("..") || ref.contains("@{") || ref.contains("//") { return false }
        if ref.hasSuffix(".lock") || ref.hasSuffix(".") || ref.hasSuffix("/") { return false }
        for component in ref.split(separator: "/") {
            if component.hasPrefix(".") || component.hasSuffix(".lock") { return false }
        }
        return true
    }

    /// Standardized path components of a canonical `realpath` path (e.g. `["/", "private", "tmp", "repo"]`).
    static func pathComponents(_ absolutePath: String) -> [String] {
        URL(fileURLWithPath: absolutePath).standardizedFileURL.pathComponents
    }

    /// True iff `childComponents` equals `parentComponents` or is nested beneath it by path components
    /// (never naive string prefix matching, so `/tmp/repo` never matches `/tmp/repo-other`).
    static func isSameOrDescendant(path childComponents: [String], of parentComponents: [String]) -> Bool {
        guard !parentComponents.isEmpty, childComponents.count >= parentComponents.count else { return false }
        return Array(childComponents.prefix(parentComponents.count)) == parentComponents
    }

    /// True iff `childComponents` is strictly inside `parentComponents` (at least one component deeper).
    static func isStrictDescendant(path childComponents: [String], of parentComponents: [String]) -> Bool {
        guard !parentComponents.isEmpty, childComponents.count > parentComponents.count else { return false }
        return Array(childComponents.prefix(parentComponents.count)) == parentComponents
    }

    /// Allowed worktree container roots owned by `canonicalRepoRoot`:
    /// `<repo>.clove/`, `<repo>.worktrees/`, and `<repo>/.claude/worktrees/`.
    static func allowedWorktreeRoots(forCanonicalRepo canonicalRepoRoot: String) -> [String] {
        let repoURL = URL(fileURLWithPath: canonicalRepoRoot)
        let parent = repoURL.deletingLastPathComponent()
        let repoName = repoURL.lastPathComponent
        let candidates = [
            parent.appendingPathComponent("\(repoName).clove", isDirectory: true).path,
            parent.appendingPathComponent("\(repoName).worktrees", isDirectory: true).path,
            repoURL.appendingPathComponent(".claude/worktrees", isDirectory: true).path,
        ]
        return candidates.map { TrustedBinaryLocator.canonicalPath($0) ?? URL(fileURLWithPath: $0).standardizedFileURL.path }
    }

    /// True iff `canonicalWorktreePath` is strictly nested inside one of `canonicalRepoRoot`'s allowed worktree roots.
    static func isInsideAllowedWorktreeRoot(canonicalWorktreePath: String, canonicalRepoRoot: String) -> Bool {
        let wtComponents = pathComponents(canonicalWorktreePath)
        for root in allowedWorktreeRoots(forCanonicalRepo: canonicalRepoRoot) {
            if isStrictDescendant(path: wtComponents, of: pathComponents(root)) {
                return true
            }
        }
        return false
    }

    // MARK: - CLI Arg Builders

    /// Builds `clove -C <repo> new <branch> --base <base> [--no-setup] --json` arguments.
    static func cloveCreateArgs(repoRoot: String, branch: String, baseBranch: String, approveCloveSteps: Bool) -> [String] {
        var args = ["-C", repoRoot, "new", branch, "--base", baseBranch]
        if !approveCloveSteps { args.append("--no-setup") }
        args.append("--json")
        return args
    }

    /// Builds `clove -C <repo> rm [--no-teardown] [--force] [--keep-forks] -- <worktreePath>` arguments.
    static func cloveRemoveArgs(repoRoot: String, worktreePath: String, approveCloveSteps: Bool,
                                force: Bool, keepForks: Bool) -> [String] {
        var args = ["-C", repoRoot, "rm"]
        if !approveCloveSteps { args.append("--no-teardown") }
        if force { args.append("--force") }
        if keepForks { args.append("--keep-forks") }
        args += ["--", worktreePath]
        return args
    }

    /// Builds `git -C <repo> worktree add -b <branch> -- <worktreePath> <baseBranch>` arguments.
    static func gitCreateArgs(repoRoot: String, branch: String, baseBranch: String, targetPath: String) -> [String] {
        ["-C", repoRoot, "worktree", "add", "-b", branch, "--", targetPath, baseBranch]
    }

    /// Builds `git -C <repo> worktree remove [--force] -- <worktreePath>` arguments.
    static func gitRemoveArgs(repoRoot: String, worktreePath: String, force: Bool) -> [String] {
        var args = ["-C", repoRoot, "worktree", "remove"]
        if force { args.append("--force") }
        args += ["--", worktreePath]
        return args
    }

    static func parseCloveCreateJSON(_ data: Data) -> String? {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        let raw = (obj["path"] as? String) ?? (obj["worktree_path"] as? String) ?? (obj["dir"] as? String)
            ?? ((obj["clone"] as? [String: Any])?["path"] as? String)
        guard let raw, !raw.isEmpty else { return nil }
        return raw
    }

    static func isBranchExistsError(_ output: ProcessOutput) -> Bool {
        let combined = (output.stderr + "\n" + output.stdout).lowercased()
        return combined.contains("already exists") || combined.contains("branch_already_exists")
    }

    static func isForkedCloneError(_ output: ProcessOutput) -> Bool {
        let combined = (output.stderr + "\n" + output.stdout).lowercased()
        return combined.contains("--keep-forks") || combined.contains("forked") || combined.contains("has forks")
    }

    static func suffixedBranch(_ branch: String, suffix: String = SecureFileIO.randomHex(byteCount: 2)) -> String {
        let maxBase = max(1, 120 - suffix.count - 1)
        let trimmed = String(branch.prefix(maxBase)).trimmingCharacters(in: CharacterSet(charactersIn: "/."))
        return "\(trimmed)-\(suffix)"
    }

    /// Default path for `git worktree add` fallback: `<parent>/<repo>.worktrees/<sanitized-branch>`.
    static func defaultGitWorktreePath(repoRoot: String, branch: String) -> String {
        let url = URL(fileURLWithPath: repoRoot)
        let parent = url.deletingLastPathComponent()
        let repoName = url.lastPathComponent
        let slug = branch.replacingOccurrences(of: "/", with: "-")
        return parent.appendingPathComponent("\(repoName).worktrees", isDirectory: true)
            .appendingPathComponent(slug).path
    }

    // MARK: - Subprocess Output Parsers

    /// Parses non-recursive `lsof -F pcn -d cwd` output into live process cwd records, explicitly ignoring `Finder`.
    static func parseLsofCwdOutput(_ stdout: String) -> [OccupantProcess] {
        var results: [OccupantProcess] = []
        var currentPID: Int32?
        var currentCommand: String?
        var currentFD: String?

        for rawLine in stdout.split(omittingEmptySubsequences: true, whereSeparator: \.isNewline) {
            let line = String(rawLine)
            guard let prefix = line.first else { continue }
            let value = String(line.dropFirst())
            switch prefix {
            case "p":
                currentPID = Int32(value)
                currentCommand = nil
                currentFD = nil
            case "c":
                currentCommand = value
            case "f":
                currentFD = value
            case "n":
                guard let pid = currentPID, let cmd = currentCommand else { continue }
                guard currentFD == nil || currentFD == "cwd" else { continue }
                guard cmd != "Finder" else { continue }
                guard value.hasPrefix("/") else { continue }
                results.append(OccupantProcess(pid: pid, command: cmd, cwd: value))
            default:
                continue
            }
        }
        return results
    }

    /// Parses `git worktree list --porcelain` stanzas into structured worktree entries.
    static func parseGitWorktreeListPorcelain(_ stdout: String) -> [GitWorktreeEntry] {
        var entries: [GitWorktreeEntry] = []
        var current: GitWorktreeEntry?

        func flush() {
            if let entry = current {
                entries.append(entry)
                current = nil
            }
        }

        let normalized = stdout.replacingOccurrences(of: "\r\n", with: "\n")
        for line in normalized.components(separatedBy: "\n") {
            if line.isEmpty {
                flush()
                continue
            }
            if line.hasPrefix("worktree ") {
                flush()
                let rawPath = String(line.dropFirst("worktree ".count))
                current = GitWorktreeEntry(
                    path: rawPath,
                    canonicalPath: TrustedBinaryLocator.canonicalPath(rawPath)
                )
            } else if line.hasPrefix("HEAD ") {
                current?.headSHA = String(line.dropFirst("HEAD ".count)).trimmingCharacters(in: .whitespacesAndNewlines)
            } else if line.hasPrefix("branch ") {
                let ref = String(line.dropFirst("branch ".count)).trimmingCharacters(in: .whitespacesAndNewlines)
                if ref.hasPrefix("refs/heads/") {
                    current?.branch = String(ref.dropFirst("refs/heads/".count))
                } else {
                    current?.branch = ref
                }
            } else if line == "bare" {
                current?.isBare = true
            } else if line == "detached" {
                current?.isDetached = true
            } else if line == "locked" {
                current?.isLocked = true
            } else if line.hasPrefix("locked ") {
                current?.isLocked = true
                let reason = String(line.dropFirst("locked ".count)).trimmingCharacters(in: .whitespacesAndNewlines)
                current?.lockReason = reason.isEmpty ? nil : reason
            } else if line == "prunable" || line.hasPrefix("prunable ") {
                current?.isPrunable = true
            }
        }
        flush()
        return entries
    }

    /// Parses `clove -C <repo> ls --json` output (array of clone objects, `{"clones":[...]}`, `{"worktrees":[...]}`,
    /// or array of path strings).
    static func parseCloveListJSON(_ data: Data) -> [CloveCloneEntry] {
        guard let raw = try? JSONSerialization.jsonObject(with: data) else { return [] }
        let items: [Any]
        if let arr = raw as? [Any] {
            items = arr
        } else if let dict = raw as? [String: Any],
                  let arr = (dict["clones"] as? [Any]) ?? (dict["worktrees"] as? [Any]) ?? (dict["items"] as? [Any]) {
            items = arr
        } else {
            return []
        }
        var out: [CloveCloneEntry] = []
        for item in items {
            if let s = item as? String, !s.isEmpty {
                out.append(CloveCloneEntry(path: (s as NSString).expandingTildeInPath, branch: nil, name: nil))
            } else if let obj = item as? [String: Any] {
                let rawPath = (obj["path"] as? String)
                    ?? (obj["worktree_path"] as? String)
                    ?? (obj["dir"] as? String)
                    ?? ((obj["clone"] as? [String: Any])?["path"] as? String)
                guard let rawPath, !rawPath.isEmpty else { continue }
                let expanded = (rawPath as NSString).expandingTildeInPath
                let branch = (obj["branch"] as? String) ?? (obj["head_branch"] as? String)
                let name = obj["name"] as? String
                out.append(CloveCloneEntry(path: expanded, branch: branch, name: name))
            }
        }
        return out
    }

    /// Parses `gh pr list --head <branch> --state all --json state,headRefOid,mergedAt,url`.
    /// Returns `nil` when JSON is malformed so callers fail safe.
    static func parseGHPRListJSON(_ data: Data) -> [PRVerification]? {
        guard let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { return nil }
        return arr.map { obj in
            let state = (obj["state"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let rawSHA = (obj["headRefOid"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            let headSHA = (rawSHA?.isEmpty ?? true) ? nil : rawSHA
            let mergedAt = (obj["mergedAt"] as? String).flatMap { parseISO8601($0) }
            let rawURL = (obj["url"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            let url = (rawURL?.isEmpty ?? true) ? nil : rawURL
            return PRVerification(url: url, state: state, headSHA: headSHA, mergedAt: mergedAt)
        }
    }

    private static func parseISO8601(_ string: String) -> Date? {
        let trimmed = string.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let withFrac = ISO8601DateFormatter()
        withFrac.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = withFrac.date(from: trimmed) { return d }
        let standard = ISO8601DateFormatter()
        standard.formatOptions = [.withInternetDateTime]
        return standard.date(from: trimmed)
    }

    /// Parses `du -sk <path>` stdout (`<kilobytes>\t<path>`) into bytes.
    static func parseDuKilobytes(_ stdout: String) -> UInt64? {
        guard let firstToken = stdout.split(whereSeparator: { $0.isWhitespace }).first,
              let kb = UInt64(firstToken) else { return nil }
        return kb * 1024
    }

    // MARK: - Live Process & File Modification Checks

    /// Runs non-recursive `lsof -F pcn -d cwd` (~15 ms, O(processes)) with a 5 s timeout.
    /// Fails closed on missing binary, non-zero exit, or timeout.
    static func liveProcessOccupants(
        lsofPath: String? = TrustedBinaryLocator.locateLsof(),
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async -> Result<[OccupantProcess], CheckFailure> {
        guard let lsofPath else {
            return .failure(CheckFailure("lsof binary not found in trusted locations."))
        }
        let out = await runner(lsofPath, ["-F", "pcn", "-d", "cwd"], nil, nil, nil, lsofTimeout)
        if out.timedOut {
            return .failure(CheckFailure("lsof timed out after \(Int(lsofTimeout))s."))
        }
        if out.status != 0 {
            let detail = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            return .failure(CheckFailure(detail.isEmpty ? "lsof failed (exit \(out.status))." : detail))
        }
        return .success(parseLsofCwdOutput(out.stdout))
    }

    /// Finds the first non-Finder live process whose canonical cwd is equal to or inside `canonicalWorktreePath`.
    static func matchingOccupant(
        forCanonicalWorktree canonicalWorktreePath: String,
        in occupants: [OccupantProcess]
    ) -> OccupantProcess? {
        let wtComponents = pathComponents(canonicalWorktreePath)
        var resolvedCache: [String: [String]] = [:]
        for proc in occupants {
            guard proc.command != "Finder" else { continue }
            let comps: [String]
            if let cached = resolvedCache[proc.cwd] {
                comps = cached
            } else {
                let resolved = TrustedBinaryLocator.canonicalPath(proc.cwd) ?? proc.cwd
                let c = pathComponents(resolved)
                resolvedCache[proc.cwd] = c
                comps = c
            }
            if isSameOrDescendant(path: comps, of: wtComponents) {
                return proc
            }
        }
        return nil
    }

    /// Rule 7 check: inspects regular files in the top 2 directory levels of `canonicalWorktreePath`
    /// (ignoring `.git` and `.DS_Store`, never following symlinks) and returns the first file modified after `mergedAt`.
    static func firstFileModifiedAfter(
        _ mergedAt: Date,
        inWorktree canonicalWorktreePath: String
    ) -> (file: String, modifiedAt: Date)? {
        let fm = FileManager.default
        let rootURL = URL(fileURLWithPath: canonicalWorktreePath, isDirectory: true)
        guard let level1 = try? fm.contentsOfDirectory(atPath: rootURL.path) else { return nil }

        func regularFileMTime(at path: String) -> (isDir: Bool, isRegular: Bool, mtime: Date?) {
            var st = stat()
            guard lstat(path, &st) == 0 else { return (false, false, nil) }
            let kind = st.st_mode & S_IFMT
            if kind == S_IFLNK { return (false, false, nil) }
            let ts = TimeInterval(st.st_mtimespec.tv_sec) + TimeInterval(st.st_mtimespec.tv_nsec) / 1_000_000_000.0
            return (kind == S_IFDIR, kind == S_IFREG, Date(timeIntervalSince1970: ts))
        }

        for name1 in level1.sorted() {
            if name1 == ".DS_Store" || name1 == ".git" { continue }
            let path1 = rootURL.appendingPathComponent(name1).path
            let info1 = regularFileMTime(at: path1)
            if info1.isRegular, let mtime = info1.mtime, mtime > mergedAt {
                return (name1, mtime)
            }
            if info1.isDir, let level2 = try? fm.contentsOfDirectory(atPath: path1) {
                for name2 in level2.sorted() {
                    if name2 == ".DS_Store" || name2 == ".git" { continue }
                    let path2 = (path1 as NSString).appendingPathComponent(name2)
                    let info2 = regularFileMTime(at: path2)
                    if info2.isRegular, let mtime = info2.mtime, mtime > mergedAt {
                        return ("\(name1)/\(name2)", mtime)
                    }
                }
            }
        }
        return nil
    }

    /// Queries `git -C <canonicalRepo> worktree list --porcelain` with a 5 s timeout.
    static func listGitWorktrees(
        canonicalRepoRoot: String,
        gitPath: String? = TrustedBinaryLocator.locateGit(),
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async -> Result<[GitWorktreeEntry], CheckFailure> {
        guard let gitPath else {
            return .failure(CheckFailure("git executable not found in trusted locations."))
        }
        let out = await runner(gitPath, ["-C", canonicalRepoRoot, "worktree", "list", "--porcelain"],
                               nil, nil, nil, dirtyCheckTimeout)
        if out.timedOut {
            return .failure(CheckFailure("git worktree list timed out."))
        }
        if out.status != 0 {
            let detail = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            return .failure(CheckFailure(detail.isEmpty ? "git worktree list failed (exit \(out.status))." : detail))
        }
        return .success(parseGitWorktreeListPorcelain(out.stdout))
    }

    /// Evaluates all 7 safety rules for `worktreePath` under `repoRoot` with the requested `policy`.
    static func evaluateSafety(
        repoRoot: String,
        worktreePath: String,
        policy: SafetyPolicy = .strict,
        branchHint: String? = nil,
        knownPRs: [PRDetails] = [],
        prefetchedGitWorktrees: Result<[GitWorktreeEntry], CheckFailure>? = nil,
        prefetchedOccupants: Result<[OccupantProcess], CheckFailure>? = nil,
        gitPath: String? = TrustedBinaryLocator.locateGit(),
        lsofPath: String? = TrustedBinaryLocator.locateLsof(),
        ghPath: String? = TrustedBinaryLocator.locateGH(),
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async -> SafetyReport {
        var violations: [SafetyViolation] = []

        // Rule 6 (part 1): Canonicalize repoRoot and worktreePath; reject unknown/unresolvable paths.
        guard let canonicalRepo = TrustedBinaryLocator.canonicalPath(repoRoot) else {
            return SafetyReport(
                repoRoot: repoRoot,
                worktreePath: worktreePath,
                canonicalRepoRoot: nil,
                canonicalWorktreePath: TrustedBinaryLocator.canonicalPath(worktreePath),
                branch: branchHint,
                headSHA: nil,
                policy: policy,
                pr: nil,
                violations: [.unresolvablePath(repoRoot)]
            )
        }
        guard worktreePath.hasPrefix("/"), let canonicalWT = TrustedBinaryLocator.canonicalPath(worktreePath) else {
            return SafetyReport(
                repoRoot: repoRoot,
                worktreePath: worktreePath,
                canonicalRepoRoot: canonicalRepo,
                canonicalWorktreePath: nil,
                branch: branchHint,
                headSHA: nil,
                policy: policy,
                pr: nil,
                violations: [.unresolvablePath(worktreePath)]
            )
        }

        let repoComponents = pathComponents(canonicalRepo)
        let wtComponents = pathComponents(canonicalWT)

        // Rule 5 (part 1): Not the main repository root (canonical path component check; also refuse ancestor of repo).
        if wtComponents == repoComponents || isSameOrDescendant(path: repoComponents, of: wtComponents) {
            violations.append(.isMainRepoRoot)
        }

        // Rule 6 (part 2): Canonical path resolves strictly inside an allowed worktree root owned by repoRoot.
        if !isInsideAllowedWorktreeRoot(canonicalWorktreePath: canonicalWT, canonicalRepoRoot: canonicalRepo) {
            violations.append(.outsideAllowedRoot(path: canonicalWT, repoRoot: canonicalRepo))
        }

        // Rule 5 (part 2): Not locked via `git worktree list --porcelain`.
        let wtListResult: Result<[GitWorktreeEntry], CheckFailure>
        if let prefetchedGitWorktrees {
            wtListResult = prefetchedGitWorktrees
        } else {
            wtListResult = await listGitWorktrees(canonicalRepoRoot: canonicalRepo, gitPath: gitPath, runner: runner)
        }
        var matchedEntry: GitWorktreeEntry?
        switch wtListResult {
        case .success(let entries):
            if let entry = entries.first(where: {
                let entryPath = $0.canonicalPath ?? TrustedBinaryLocator.canonicalPath($0.path) ?? $0.path
                return pathComponents(entryPath) == wtComponents
            }) {
                matchedEntry = entry
                if entry.isLocked {
                    violations.append(.worktreeLocked(reason: entry.lockReason))
                }
            }
        case .failure(let err):
            violations.append(.lockCheckFailed(err.message))
        }

        // Rule 4: No live process holds cwd inside the worktree via non-recursive `lsof -F pcn -d cwd` (ignoring Finder).
        let occupantsResult: Result<[OccupantProcess], CheckFailure>
        if let prefetchedOccupants {
            occupantsResult = prefetchedOccupants
        } else {
            occupantsResult = await liveProcessOccupants(lsofPath: lsofPath, runner: runner)
        }
        switch occupantsResult {
        case .success(let occupants):
            if let proc = matchingOccupant(forCanonicalWorktree: canonicalWT, in: occupants) {
                violations.append(.occupiedByProcess(proc))
            }
        case .failure(let err):
            violations.append(.occupantCheckFailed(err.message))
        }

        // Rule 2: `git -C <path> status --porcelain --untracked-files=all` is empty.
        if let gitPath {
            let statusOut = await runner(gitPath, ["-C", canonicalWT, "status", "--porcelain", "--untracked-files=all"],
                                         nil, nil, nil, dirtyCheckTimeout)
            if statusOut.timedOut {
                violations.append(.dirtyCheckFailed("git status timed out."))
            } else if statusOut.status != 0 {
                let detail = statusOut.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
                violations.append(.dirtyCheckFailed(detail.isEmpty ? "git status failed (exit \(statusOut.status))." : detail))
            } else {
                let lines = statusOut.stdout
                    .split(omittingEmptySubsequences: true, whereSeparator: \.isNewline)
                    .filter { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
                if !lines.isEmpty {
                    violations.append(.dirtyWorktree(changeCount: lines.count))
                }
            }
        } else {
            violations.append(.dirtyCheckFailed("git executable not found in trusted locations."))
        }

        // Resolve HEAD & branch for Rules 1, 3, and 7.
        var headSHA: String? = matchedEntry?.headSHA
        var unbornHEAD = false
        var branch: String? = branchHint ?? matchedEntry?.branch

        if let gitPath {
            if headSHA == nil || headSHA?.isEmpty == true {
                let headOut = await runner(gitPath, ["-C", canonicalWT, "rev-parse", "--verify", "--quiet", "HEAD"],
                                           nil, nil, nil, dirtyCheckTimeout)
                if headOut.timedOut {
                    if policy.requireMergedPR {
                        violations.append(.headReadFailed("git rev-parse HEAD timed out."))
                    }
                } else if headOut.status == 0 {
                    let sha = headOut.stdout.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !sha.isEmpty { headSHA = sha }
                } else {
                    unbornHEAD = true
                }
            }
            if branch == nil || branch?.isEmpty == true {
                let brOut = await runner(gitPath, ["-C", canonicalWT, "symbolic-ref", "--short", "HEAD"],
                                         nil, nil, nil, dirtyCheckTimeout)
                if brOut.status == 0 && !brOut.timedOut {
                    let b = brOut.stdout.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !b.isEmpty { branch = b }
                }
            }
        }

        // Rule 1 (when requireMergedPR == true): PR is strictly MERGED and worktree HEAD == PR headRefOid.
        var verifiedPR: PRVerification?
        var verifiedMergedHead = false

        if policy.requireMergedPR {
            if let branch, !branch.isEmpty {
                let prResolution = await resolvePR(
                    branch: branch,
                    canonicalRepoRoot: canonicalRepo,
                    knownPRs: knownPRs,
                    ghPath: ghPath,
                    runner: runner
                )
                switch prResolution {
                case .success(let pr):
                    verifiedPR = pr
                    let upperState = pr.state.uppercased()
                    if upperState == "CLOSED" {
                        violations.append(.closedNotMerged(url: pr.url))
                    } else if upperState != "MERGED" {
                        violations.append(.prNotMerged(state: pr.state, url: pr.url))
                    } else {
                        guard let mergedSHA = pr.headSHA, !mergedSHA.isEmpty else {
                            violations.append(.missingMergedHeadSHA(url: pr.url))
                            break
                        }
                        guard let wtHEAD = headSHA, !wtHEAD.isEmpty else {
                            violations.append(.headReadFailed("Worktree has no HEAD commit."))
                            break
                        }
                        if wtHEAD.lowercased() == mergedSHA.lowercased() {
                            verifiedMergedHead = true
                        } else {
                            violations.append(.headSHAMismatch(worktreeHEAD: wtHEAD, mergedHeadSHA: mergedSHA))
                        }
                    }
                case .failure(let violation):
                    violations.append(violation)
                }
            } else {
                violations.append(.missingBranch)
            }
        }

        // Rule 3: Zero unpushed commits (`git rev-list @{u}..HEAD` or `--not --remotes`, unless Rule 1 verified HEAD == mergedHeadSHA).
        if !verifiedMergedHead {
            if unbornHEAD {
                // Zero commits exist on an unborn branch -> zero unpushed commits.
            } else if let gitPath {
                let upstreamOut = await runner(gitPath, ["-C", canonicalWT, "rev-list", "--count", "@{u}..HEAD"],
                                               nil, nil, nil, dirtyCheckTimeout)
                if upstreamOut.timedOut {
                    violations.append(.unpushedCheckFailed("git rev-list @{u}..HEAD timed out."))
                } else if upstreamOut.status == 0 {
                    if let count = Int(upstreamOut.stdout.trimmingCharacters(in: .whitespacesAndNewlines)) {
                        if count > 0 { violations.append(.unpushedCommits(count: count)) }
                    } else {
                        violations.append(.unpushedCheckFailed("Unexpected output from git rev-list @{u}..HEAD."))
                    }
                } else {
                    // No upstream tracking branch configured; verify HEAD is reachable from remotes.
                    let remotesOut = await runner(gitPath, ["-C", canonicalWT, "rev-list", "--count", "HEAD", "--not", "--remotes"],
                                                  nil, nil, nil, dirtyCheckTimeout)
                    if remotesOut.timedOut {
                        violations.append(.unpushedCheckFailed("git rev-list --not --remotes timed out."))
                    } else if remotesOut.status == 0 {
                        if let count = Int(remotesOut.stdout.trimmingCharacters(in: .whitespacesAndNewlines)) {
                            if count > 0 { violations.append(.unpushedCommits(count: count)) }
                        } else {
                            violations.append(.unpushedCheckFailed("Unexpected output from git rev-list --not --remotes."))
                        }
                    } else {
                        let detail = remotesOut.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
                        violations.append(.unpushedCheckFailed(detail.isEmpty ? "git rev-list failed (exit \(remotesOut.status))." : detail))
                    }
                }
            } else {
                violations.append(.unpushedCheckFailed("git executable not found in trusted locations."))
            }
        }

        // Rule 7 (when requireMergedPR == true and PR is MERGED): no file in top 2 directory levels modified after mergedAt.
        if policy.requireMergedPR, let pr = verifiedPR, pr.state.uppercased() == "MERGED" {
            if let mergedAt = pr.mergedAt {
                if let hit = firstFileModifiedAfter(mergedAt, inWorktree: canonicalWT) {
                    violations.append(.modifiedAfterMerge(file: hit.file, modifiedAt: hit.modifiedAt, mergedAt: mergedAt))
                }
            } else {
                violations.append(.missingMergedAt(url: pr.url))
            }
        }

        return SafetyReport(
            repoRoot: repoRoot,
            worktreePath: worktreePath,
            canonicalRepoRoot: canonicalRepo,
            canonicalWorktreePath: canonicalWT,
            branch: branch,
            headSHA: headSHA,
            policy: policy,
            pr: verifiedPR,
            violations: violations
        )
    }

    private enum PRResolutionResult {
        case success(PRVerification)
        case failure(SafetyViolation)
    }

    private static func resolvePR(
        branch: String,
        canonicalRepoRoot: String,
        knownPRs: [PRDetails],
        ghPath: String?,
        runner: ProcessRunner.Handler
    ) async -> PRResolutionResult {
        let cachedMatches = knownPRs.filter { $0.headRefName == branch }
        if cachedMatches.count > 1 {
            return .failure(.ambiguousPRMatch(count: cachedMatches.count, branch: branch))
        }
        if let single = cachedMatches.first {
            let upper = single.state.uppercased()
            // Use cached PR directly unless a merged PR is missing headSHA or mergedAt (older cache entry).
            if upper != "MERGED" || (single.headSHA != nil && single.mergedAt != nil) {
                return .success(PRVerification(
                    url: single.url,
                    state: upper,
                    headSHA: single.headSHA,
                    mergedAt: single.mergedAt
                ))
            }
        }

        guard isValidRef(branch) else {
            return .failure(.prLookupFailed("Unsafe branch name \"\(branch)\"."))
        }
        guard let ghPath else {
            // If we had a merged cached PR missing headSHA/mergedAt and gh is unavailable, return it so caller flags missing field.
            if let single = cachedMatches.first {
                return .success(PRVerification(
                    url: single.url,
                    state: single.state.uppercased(),
                    headSHA: single.headSHA,
                    mergedAt: single.mergedAt
                ))
            }
            return .failure(.prLookupFailed("gh CLI not found in trusted locations."))
        }

        let out = await runner(
            ghPath,
            ["pr", "list", "--head", branch, "--state", "all", "--json", "state,headRefOid,mergedAt,url"],
            canonicalRepoRoot,
            nil,
            nil,
            ghLookupTimeout
        )
        if out.timedOut {
            return .failure(.prLookupFailed("gh pr list timed out."))
        }
        guard out.status == 0 else {
            let detail = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            return .failure(.prLookupFailed(detail.isEmpty ? "gh pr list failed (exit \(out.status))." : detail))
        }
        guard let parsed = parseGHPRListJSON(Data(out.stdout.utf8)) else {
            return .failure(.prLookupFailed("Malformed JSON from gh pr list."))
        }
        if parsed.isEmpty {
            return .failure(.noMatchingPR(branch: branch))
        }
        if parsed.count > 1 {
            return .failure(.ambiguousPRMatch(count: parsed.count, branch: branch))
        }
        return .success(parsed[0])
    }

    // MARK: - Create & Remove

    /// Creates a new worktree via `clove -C <repo> new` (when enabled, installed, and repo initialized) or falls back
    /// to `git worktree add`. Automatically retries once with a unique branch suffix on branch-exists collision.
    static func create(
        repoRoot: String,
        branch: String,
        baseBranch: String,
        useClove: Bool,
        approveCloveSteps: Bool = false,
        cloveInitialized: Bool = true,
        clovePath: String? = TrustedBinaryLocator.locateClove(),
        gitPath: String? = TrustedBinaryLocator.locateGit(),
        suffixGenerator: () -> String = { SecureFileIO.randomHex(byteCount: 2) },
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async throws -> CreatedWorktree {
        guard isValidRef(branch) else { throw WorktreeError.invalidRef(branch) }
        guard isValidRef(baseBranch) else { throw WorktreeError.invalidRef(baseBranch) }
        guard let canonicalRepo = TrustedBinaryLocator.canonicalPath(repoRoot) else {
            throw WorktreeError.invalidRepo(repoRoot)
        }

        if useClove, cloveInitialized, let clovePath {
            var currentBranch = branch
            for attempt in 0..<2 {
                let args = cloveCreateArgs(repoRoot: canonicalRepo, branch: currentBranch,
                                           baseBranch: baseBranch, approveCloveSteps: approveCloveSteps)
                let out = await runner(clovePath, args, nil, nil, nil, cloveCreateTimeout)
                if out.status == 0 {
                    guard let wtPath = parseCloveCreateJSON(Data(out.stdout.utf8)) else {
                        throw WorktreeError.commandFailed("`clove new` succeeded but did not return a worktree path.")
                    }
                    return CreatedWorktree(path: wtPath, branch: currentBranch, kind: .clove)
                }
                if attempt == 0 && isBranchExistsError(out) {
                    currentBranch = suffixedBranch(branch, suffix: suffixGenerator())
                    continue
                }
                let msg = out.timedOut ? "`clove new` timed out after \(Int(cloveCreateTimeout))s."
                    : (out.stderr.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                       ? "`clove new` failed (exit \(out.status))."
                       : out.stderr.trimmingCharacters(in: .whitespacesAndNewlines))
                throw WorktreeError.commandFailed(msg)
            }
        }

        guard let gitPath else {
            throw WorktreeError.commandFailed("git executable not found in trusted locations.")
        }
        var currentBranch = branch
        for attempt in 0..<2 {
            let target = defaultGitWorktreePath(repoRoot: canonicalRepo, branch: currentBranch)
            let parentDir = URL(fileURLWithPath: target).deletingLastPathComponent()
            try? FileManager.default.createDirectory(at: parentDir, withIntermediateDirectories: true)
            let args = gitCreateArgs(repoRoot: canonicalRepo, branch: currentBranch,
                                     baseBranch: baseBranch, targetPath: target)
            let out = await runner(gitPath, args, nil, nil, nil, removeOrGitTimeout)
            if out.status == 0 {
                return CreatedWorktree(path: target, branch: currentBranch, kind: .git)
            }
            if attempt == 0 && isBranchExistsError(out) {
                currentBranch = suffixedBranch(branch, suffix: suffixGenerator())
                continue
            }
            let msg = out.timedOut ? "`git worktree add` timed out after \(Int(removeOrGitTimeout))s."
                : (out.stderr.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                   ? "`git worktree add` failed (exit \(out.status))."
                   : out.stderr.trimmingCharacters(in: .whitespacesAndNewlines))
            throw WorktreeError.commandFailed(msg)
        }
        throw WorktreeError.commandFailed("Couldn't create worktree.")
    }

    /// Checks whether `worktreePath` has uncommitted changes via `git -C <path> status --porcelain --untracked-files=all` (5 s timeout).
    static func isDirty(
        worktreePath: String,
        gitPath: String? = TrustedBinaryLocator.locateGit(),
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async -> Bool {
        guard let gitPath else { return true }
        let out = await runner(gitPath, ["-C", worktreePath, "status", "--porcelain", "--untracked-files=all"],
                               nil, nil, nil, dirtyCheckTimeout)
        if out.status != 0 || out.timedOut { return true } // fail safe: treat unreadable worktree as dirty
        return !out.stdout.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    /// Removes a Clove or git worktree after evaluating the 7-rule safety guard.
    ///
    /// Even `force == true` NEVER bypasses main-repo-root, `git worktree lock`, live-process occupancy, or
    /// canonical allowed-root protections. Surfaces `WorktreeError.forkedClone` when Clove refuses deletion
    /// due to dependent forks so UI can offer `--keep-forks`.
    static func remove(
        repoRoot: String,
        worktreePath: String,
        kind: WorktreeKind,
        approveCloveSteps: Bool = false,
        force: Bool = false,
        keepForks: Bool = false,
        policy: SafetyPolicy = .localOnly,
        branchHint: String? = nil,
        knownPRs: [PRDetails] = [],
        precomputedReport: SafetyReport? = nil,
        clovePath: String? = TrustedBinaryLocator.locateClove(),
        gitPath: String? = TrustedBinaryLocator.locateGit(),
        lsofPath: String? = TrustedBinaryLocator.locateLsof(),
        ghPath: String? = TrustedBinaryLocator.locateGH(),
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async throws {
        guard kind != .none else { return }
        guard worktreePath.hasPrefix("/") else {
            throw WorktreeError.commandFailed("Refusing to remove non-absolute worktree path: \(worktreePath)")
        }

        let report: SafetyReport
        if let precomputedReport {
            report = precomputedReport
        } else {
            report = await evaluateSafety(
                repoRoot: repoRoot,
                worktreePath: worktreePath,
                policy: policy,
                branchHint: branchHint,
                knownPRs: knownPRs,
                gitPath: gitPath,
                lsofPath: lsofPath,
                ghPath: ghPath,
                runner: runner
            )
        }

        // Hard protections are NEVER bypassed, even when force == true.
        if report.hasHardViolation {
            throw WorktreeError.unsafeWorktree(report)
        }

        if !force && !report.isSafe {
            if !policy.requireMergedPR, report.violations.contains(where: {
                if case .dirtyWorktree = $0 { return true }
                return false
            }) {
                throw WorktreeError.dirtyWorktree(worktreePath)
            }
            throw WorktreeError.unsafeWorktree(report)
        }

        let canonicalRepo = report.canonicalRepoRoot ?? (TrustedBinaryLocator.canonicalPath(repoRoot) ?? repoRoot)
        let targetPath = report.canonicalWorktreePath ?? worktreePath

        switch kind {
        case .clove:
            guard let clovePath else {
                throw WorktreeError.commandFailed("clove executable not found in trusted locations.")
            }
            let args = cloveRemoveArgs(repoRoot: canonicalRepo, worktreePath: targetPath,
                                       approveCloveSteps: approveCloveSteps, force: force, keepForks: keepForks)
            let out = await runner(clovePath, args, nil, nil, nil, removeOrGitTimeout)
            if out.status != 0 {
                let detail = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
                if isForkedCloneError(out) {
                    throw WorktreeError.forkedClone(detail.isEmpty ? "Clove clone has dependent forks; retry with --keep-forks." : detail)
                }
                let msg = out.timedOut ? "`clove rm` timed out after \(Int(removeOrGitTimeout))s."
                    : (detail.isEmpty ? "`clove rm` failed (exit \(out.status))." : detail)
                throw WorktreeError.commandFailed(msg)
            }
        case .git:
            guard let gitPath else {
                throw WorktreeError.commandFailed("git executable not found in trusted locations.")
            }
            let args = gitRemoveArgs(repoRoot: canonicalRepo, worktreePath: targetPath, force: force)
            let out = await runner(gitPath, args, nil, nil, nil, removeOrGitTimeout)
            if out.status != 0 {
                let detail = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
                let msg = out.timedOut ? "`git worktree remove` timed out after \(Int(removeOrGitTimeout))s."
                    : (detail.isEmpty ? "`git worktree remove` failed (exit \(out.status))." : detail)
                throw WorktreeError.commandFailed(msg)
            }
        case .none:
            break
        }
    }

    // MARK: - Discovery & Manual Sweep

    /// Measures disk usage of `path` off MainActor via `du -sk` (bounded 3 s timeout).
    static func measureDiskBytes(
        at path: String,
        duPath: String? = TrustedBinaryLocator.locateDu(),
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async -> UInt64? {
        guard let duPath else { return nil }
        let out = await runner(duPath, ["-sk", path], nil, nil, nil, diskUsageTimeout)
        guard out.status == 0, !out.timedOut else { return nil }
        return parseDuKilobytes(out.stdout)
    }

    /// Upper bound on concurrent worktree evaluations during preview discovery.
    static let maxDiscoveryConcurrency = 4

    /// Discovers BOTH git worktrees (`git worktree list --porcelain`) AND Clove APFS clones (`clove -C <repo> ls --json`
    /// plus `<repo>.clove/` filesystem scan), tags Clawban-tracked vs untracked trees, resolves PRs from `knownPRs` or
    /// on-demand via `gh`, evaluates all 7 safety rules, and measures disk usage off MainActor.
    static func discoverCandidates(
        repoRoot: String,
        trackedPaths: Set<String>,
        cardTitleByPath: [String: String] = [:],
        knownPRs: [PRDetails] = [],
        clovePath: String? = TrustedBinaryLocator.locateClove(),
        gitPath: String? = TrustedBinaryLocator.locateGit(),
        lsofPath: String? = TrustedBinaryLocator.locateLsof(),
        ghPath: String? = TrustedBinaryLocator.locateGH(),
        diskSizeProvider: (@Sendable (String) async -> UInt64?)? = nil,
        runner: @escaping ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async -> [WorktreeCandidate] {
        guard let canonicalRepo = TrustedBinaryLocator.canonicalPath(repoRoot) else { return [] }
        let repoComponents = pathComponents(canonicalRepo)

        // Canonicalize tracked paths and card titles for reliable matching across symlinks (/var -> /private/var).
        var canonicalTracked = Set<String>()
        var canonicalCardTitles: [String: String] = [:]
        for p in trackedPaths {
            let expanded = (p as NSString).expandingTildeInPath
            let canon = TrustedBinaryLocator.canonicalPath(expanded) ?? expanded
            canonicalTracked.insert(canon)
        }
        for (p, title) in cardTitleByPath {
            let expanded = (p as NSString).expandingTildeInPath
            let canon = TrustedBinaryLocator.canonicalPath(expanded) ?? expanded
            canonicalCardTitles[canon] = title
        }

        // Single snapshots for preview scan (revalidated fresh right before any deletion in `sweep`).
        let gitWorktreesResult = await listGitWorktrees(canonicalRepoRoot: canonicalRepo, gitPath: gitPath, runner: runner)
        let occupantsResult = await liveProcessOccupants(lsofPath: lsofPath, runner: runner)

        struct RawDiscovered: Sendable {
            var path: String
            var canonicalPath: String
            var branch: String?
            var kind: WorktreeKind
        }

        var byCanonical: [String: RawDiscovered] = [:]
        let cloveRoot = URL(fileURLWithPath: canonicalRepo)
            .deletingLastPathComponent()
            .appendingPathComponent("\(URL(fileURLWithPath: canonicalRepo).lastPathComponent).clove", isDirectory: true)
            .path
        let canonicalCloveRoot = TrustedBinaryLocator.canonicalPath(cloveRoot) ?? cloveRoot
        let cloveRootComponents = pathComponents(canonicalCloveRoot)

        // 1. Git worktrees via `git worktree list --porcelain`
        if case .success(let entries) = gitWorktreesResult {
            for entry in entries {
                guard let canon = entry.canonicalPath ?? TrustedBinaryLocator.canonicalPath(entry.path) else { continue }
                let comps = pathComponents(canon)
                guard comps != repoComponents else { continue }
                let isClove = isStrictDescendant(path: comps, of: cloveRootComponents)
                byCanonical[canon] = RawDiscovered(
                    path: entry.path,
                    canonicalPath: canon,
                    branch: entry.branch,
                    kind: isClove ? .clove : .git
                )
            }
        }

        // 2. Clove APFS clones via `clove -C <repo> ls --json`
        if let clovePath {
            let cloveOut = await runner(clovePath, ["-C", canonicalRepo, "ls", "--json"], nil, nil, nil, dirtyCheckTimeout)
            if cloveOut.status == 0 && !cloveOut.timedOut {
                for clone in parseCloveListJSON(Data(cloveOut.stdout.utf8)) {
                    guard let canon = TrustedBinaryLocator.canonicalPath(clone.path) else { continue }
                    let comps = pathComponents(canon)
                    guard comps != repoComponents else { continue }
                    if var existing = byCanonical[canon] {
                        existing.kind = .clove
                        if existing.branch == nil { existing.branch = clone.branch }
                        byCanonical[canon] = existing
                    } else {
                        byCanonical[canon] = RawDiscovered(
                            path: clone.path,
                            canonicalPath: canon,
                            branch: clone.branch,
                            kind: .clove
                        )
                    }
                }
            }
        }

        // 3. Filesystem fallback scan of `<repo>.clove/` for APFS clones containing `.git`
        if FileManager.default.fileExists(atPath: canonicalCloveRoot),
           let children = try? FileManager.default.contentsOfDirectory(atPath: canonicalCloveRoot) {
            for name in children where !name.hasPrefix(".") {
                let candidatePath = (canonicalCloveRoot as NSString).appendingPathComponent(name)
                let gitMarker = (candidatePath as NSString).appendingPathComponent(".git")
                guard FileManager.default.fileExists(atPath: gitMarker),
                      let canon = TrustedBinaryLocator.canonicalPath(candidatePath) else { continue }
                let comps = pathComponents(canon)
                guard comps != repoComponents else { continue }
                if byCanonical[canon] == nil {
                    byCanonical[canon] = RawDiscovered(
                        path: candidatePath,
                        canonicalPath: canon,
                        branch: nil,
                        kind: .clove
                    )
                }
            }
        }

        // 4. Include any Clawban-tracked worktree paths on disk inside this repo's allowed roots that weren't listed yet
        for trackedCanon in canonicalTracked where byCanonical[trackedCanon] == nil {
            guard FileManager.default.fileExists(atPath: trackedCanon),
                  isInsideAllowedWorktreeRoot(canonicalWorktreePath: trackedCanon, canonicalRepoRoot: canonicalRepo) else {
                continue
            }
            let isClove = isStrictDescendant(path: pathComponents(trackedCanon), of: cloveRootComponents)
            byCanonical[trackedCanon] = RawDiscovered(
                path: trackedCanon,
                canonicalPath: trackedCanon,
                branch: nil,
                kind: isClove ? .clove : .git
            )
        }

        // Evaluate 7-rule safety + disk usage concurrently with a bounded task group.
        let items = byCanonical.values.sorted { $0.canonicalPath < $1.canonicalPath }
        let maxConcurrency = max(1, Self.maxDiscoveryConcurrency)
        let trackedSet = canonicalTracked
        let cardTitleMap = canonicalCardTitles
        var candidates: [WorktreeCandidate] = []
        candidates.reserveCapacity(items.count)

        await withTaskGroup(of: WorktreeCandidate.self) { group in
            var nextIndex = 0

            func enqueueNext() {
                guard nextIndex < items.count else { return }
                let item = items[nextIndex]
                nextIndex += 1
                group.addTask {
                    let report = await evaluateSafety(
                        repoRoot: canonicalRepo,
                        worktreePath: item.canonicalPath,
                        policy: .strict,
                        branchHint: item.branch,
                        knownPRs: knownPRs,
                        prefetchedGitWorktrees: gitWorktreesResult,
                        prefetchedOccupants: occupantsResult,
                        gitPath: gitPath,
                        lsofPath: lsofPath,
                        ghPath: ghPath,
                        runner: runner
                    )
                    let bytes: UInt64?
                    if let diskSizeProvider {
                        bytes = await diskSizeProvider(item.canonicalPath)
                    } else {
                        bytes = await measureDiskBytes(at: item.canonicalPath, runner: runner)
                    }
                    let tracked = trackedSet.contains(item.canonicalPath)
                    return WorktreeCandidate(
                        path: item.path,
                        canonicalPath: item.canonicalPath,
                        branch: report.branch ?? item.branch,
                        kind: item.kind,
                        isTrackedByClawban: tracked,
                        cardTitle: cardTitleMap[item.canonicalPath],
                        diskBytes: bytes,
                        safety: report
                    )
                }
            }

            let initialCount = min(maxConcurrency, items.count)
            for _ in 0..<initialCount {
                enqueueNext()
            }

            while let candidate = await group.next() {
                candidates.append(candidate)
                enqueueNext()
            }
        }

        candidates.sort { a, b in
            if a.isDefaultSelected != b.isDefaultSelected { return a.isDefaultSelected }
            if a.isRemovable != b.isRemovable { return a.isRemovable }
            if a.isTrackedByClawban != b.isTrackedByClawban { return a.isTrackedByClawban }
            let aLabel = a.branch ?? URL(fileURLWithPath: a.canonicalPath).lastPathComponent
            let bLabel = b.branch ?? URL(fileURLWithPath: b.canonicalPath).lastPathComponent
            let cmp = aLabel.localizedCaseInsensitiveCompare(bLabel)
            if cmp != .orderedSame { return cmp == .orderedAscending }
            return a.canonicalPath < b.canonicalPath
        }
        return candidates
    }

    /// Manually sweeps the user-selected worktrees, re-evaluating all 7 safety rules fresh immediately before each deletion
    /// so any change after preview (new dirty file, live terminal cwd, lock, new commit) blocks deletion safely.
    static func sweep(
        repoRoot: String,
        candidates: [WorktreeCandidate],
        selectedCanonicalPaths: Set<String>,
        approveCloveSteps: Bool = false,
        knownPRs: [PRDetails] = [],
        clovePath: String? = TrustedBinaryLocator.locateClove(),
        gitPath: String? = TrustedBinaryLocator.locateGit(),
        lsofPath: String? = TrustedBinaryLocator.locateLsof(),
        ghPath: String? = TrustedBinaryLocator.locateGH(),
        runner: ProcessRunner.Handler = { exe, args, cwd, env, stdin, timeout in
            await ProcessRunner.run(exe, arguments: args, cwd: cwd, environment: env, stdinData: stdin, timeout: timeout)
        }
    ) async -> SweepResult {
        guard let canonicalRepo = TrustedBinaryLocator.canonicalPath(repoRoot) else {
            return SweepResult(failed: [SweepIssue(path: repoRoot, branch: nil, reason: "Repository path is not valid.")])
        }
        let targets = candidates.filter { selectedCanonicalPaths.contains($0.canonicalPath) }
        guard !targets.isEmpty else { return SweepResult() }

        var result = SweepResult()
        for candidate in targets {
            // Re-run all 7 checks fresh immediately before deleting each worktree (never trusting preview state).
            let freshReport = await evaluateSafety(
                repoRoot: canonicalRepo,
                worktreePath: candidate.canonicalPath,
                policy: .strict,
                branchHint: candidate.branch,
                knownPRs: knownPRs,
                prefetchedGitWorktrees: nil,
                prefetchedOccupants: nil,
                gitPath: gitPath,
                lsofPath: lsofPath,
                ghPath: ghPath,
                runner: runner
            )
            guard freshReport.isSafe else {
                result.skipped.append(SweepIssue(
                    path: candidate.canonicalPath,
                    branch: freshReport.branch ?? candidate.branch,
                    reason: freshReport.primaryReason ?? "Failed safety revalidation"
                ))
                continue
            }
            do {
                try await remove(
                    repoRoot: canonicalRepo,
                    worktreePath: candidate.canonicalPath,
                    kind: candidate.kind,
                    approveCloveSteps: approveCloveSteps,
                    force: false,
                    keepForks: false,
                    policy: .strict,
                    branchHint: freshReport.branch ?? candidate.branch,
                    knownPRs: knownPRs,
                    precomputedReport: freshReport,
                    clovePath: clovePath,
                    gitPath: gitPath,
                    lsofPath: lsofPath,
                    ghPath: ghPath,
                    runner: runner
                )
                result.removedPaths.append(candidate.canonicalPath)
                result.reclaimedBytes += candidate.diskBytes ?? 0
            } catch {
                result.failed.append(SweepIssue(
                    path: candidate.canonicalPath,
                    branch: freshReport.branch ?? candidate.branch,
                    reason: error.localizedDescription
                ))
            }
        }
        return result
    }
}
