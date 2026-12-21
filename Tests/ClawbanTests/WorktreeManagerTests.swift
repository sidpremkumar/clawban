import Foundation
import XCTest
@testable import Clawban

/// Verifies `TP-7` and S9 7-rule SafeWorktreeGuard:
/// unified ref validator, `-C <repo>` / `--no-setup` / `--no-teardown` / `--` args, branch-collision suffix,
/// forked-clone handling, all 7 safety rules, Clove APFS + git discovery, non-recursive `lsof -F pcn -d cwd`
/// with Finder exclusion & canonical path-component matching, `force` respecting root/lock/occupancy/root-confinement,
/// Rex pane-close-before-remove ordering, all 3 launch rollback paths, closed-unmerged refusal (`closedNotMerged`),
/// tracked-only default selection (Tanner A4), and revalidation before sweep deletion.
final class WorktreeManagerTests: XCTestCase {
    private var tempDir: URL!

    override func setUp() {
        super.setUp()
        tempDir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-wt-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: tempDir)
        super.tearDown()
    }

    // MARK: - Helpers

    private func makeRepoAndWorktree(
        repoName: String = "repo",
        containerSuffix: String = ".clove",
        worktreeName: String = "feat-1"
    ) throws -> (repo: URL, worktree: URL) {
        let repo = tempDir.appendingPathComponent(repoName, isDirectory: true)
        let wt: URL
        if containerSuffix == ".claude/worktrees" {
            wt = repo.appendingPathComponent(".claude/worktrees/\(worktreeName)", isDirectory: true)
        } else {
            wt = tempDir.appendingPathComponent("\(repoName)\(containerSuffix)/\(worktreeName)", isDirectory: true)
        }
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: wt, withIntermediateDirectories: true)
        return (repo, wt)
    }

    private func cleanMockRunner(
        repoPath: String,
        worktreePath: String,
        branch: String = "feat/test",
        headSHA: String = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        porcelainOutput: String? = nil,
        lsofOutput: String = "p100\ncFinder\nfcwd\nn/\n",
        statusOutput: String = "",
        revListUpstreamCount: String? = "0",
        revListRemotesCount: String = "0",
        ghPRListJSON: String? = nil,
        cloveListJSON: String? = nil,
        onCommand: (@Sendable (String, [String]) -> Void)? = nil
    ) -> ProcessRunner.Handler {
        let defaultPorcelain = """
        worktree \(repoPath)
        HEAD 1111111111111111111111111111111111111111
        branch refs/heads/main

        """
        return { exe, args, _, _, _, _ in
            onCommand?(exe, args)
            if exe.hasSuffix("lsof") {
                return ProcessOutput(status: 0, stdout: lsofOutput, stderr: "")
            }
            if exe.hasSuffix("gh") {
                if let ghPRListJSON {
                    return ProcessOutput(status: 0, stdout: ghPRListJSON, stderr: "")
                }
                return ProcessOutput(status: 0, stdout: "[]", stderr: "")
            }
            if exe.hasSuffix("clove") {
                if args.contains("ls") {
                    return ProcessOutput(status: 0, stdout: cloveListJSON ?? "[]", stderr: "")
                }
                return ProcessOutput(status: 0, stdout: "{}", stderr: "")
            }
            if exe.hasSuffix("git") {
                if args.contains("worktree") && args.contains("list") {
                    return ProcessOutput(status: 0, stdout: porcelainOutput ?? defaultPorcelain, stderr: "")
                }
                if args.contains("status") {
                    return ProcessOutput(status: 0, stdout: statusOutput, stderr: "")
                }
                if args.contains("rev-parse") && args.contains("HEAD") {
                    return ProcessOutput(status: 0, stdout: headSHA + "\n", stderr: "")
                }
                if args.contains("symbolic-ref") {
                    return ProcessOutput(status: 0, stdout: branch + "\n", stderr: "")
                }
                if args.contains("rev-list") && args.contains("@{u}..HEAD") {
                    if let c = revListUpstreamCount {
                        return ProcessOutput(status: 0, stdout: c + "\n", stderr: "")
                    }
                    return ProcessOutput(status: 128, stdout: "", stderr: "fatal: no upstream configured")
                }
                if args.contains("rev-list") && args.contains("--remotes") {
                    return ProcessOutput(status: 0, stdout: revListRemotesCount + "\n", stderr: "")
                }
                return ProcessOutput(status: 0, stdout: "", stderr: "")
            }
            return ProcessOutput(status: 0, stdout: "", stderr: "")
        }
    }

    // MARK: - Existing Core Tests (Preserved & Updated for Canonical Paths)

    func testUnifiedRefValidatorRejectsUnsafeRefs() {
        XCTAssertTrue(WorktreeManager.isValidRef("main"))
        XCTAssertTrue(WorktreeManager.isValidRef("clawban/eng-412-fix-timeout"))
        XCTAssertTrue(WorktreeManager.isValidRef("feat/rex_runtime.v1"))

        XCTAssertFalse(WorktreeManager.isValidRef(""))
        XCTAssertFalse(WorktreeManager.isValidRef("-flag"))
        XCTAssertFalse(WorktreeManager.isValidRef("--exec=evil"))
        XCTAssertFalse(WorktreeManager.isValidRef("a..b"))
        XCTAssertFalse(WorktreeManager.isValidRef("feat/@{1}"))
        XCTAssertFalse(WorktreeManager.isValidRef("feat//bar"))
        XCTAssertFalse(WorktreeManager.isValidRef("feat/foo.lock"))
        XCTAssertFalse(WorktreeManager.isValidRef("feat/.hidden"))
        XCTAssertFalse(WorktreeManager.isValidRef("feat/trailing/"))
        XCTAssertFalse(WorktreeManager.isValidRef("feat/trailing."))
        XCTAssertFalse(WorktreeManager.isValidRef("bad space"))
        XCTAssertFalse(WorktreeManager.isValidRef("main\n"), "Trailing newline must be rejected")
        XCTAssertFalse(WorktreeManager.isValidRef(String(repeating: "a", count: 121)))
    }

    func testCloveCreateArgsBranchCollisionRetryAndForkRefusal() async throws {
        final class CallLog: @unchecked Sendable {
            private let lock = NSLock()
            private var _calls: [[String]] = []
            func append(_ args: [String]) { lock.withLock { _calls.append(args) } }
            var calls: [[String]] { lock.withLock { _calls } }
        }
        let log = CallLog()
        let (repo, cloveWT) = try makeRepoAndWorktree(repoName: "myrepo", containerSuffix: ".clove", worktreeName: "task-1-ab12")

        let created = try await WorktreeManager.create(
            repoRoot: repo.path,
            branch: "clawban/task-1",
            baseBranch: "main",
            useClove: true,
            approveCloveSteps: false,
            cloveInitialized: true,
            clovePath: "/opt/homebrew/bin/clove",
            gitPath: "/usr/bin/git",
            suffixGenerator: { "ab12" },
            runner: { _, args, _, _, _, _ in
                log.append(args)
                if log.calls.count == 1 {
                    return ProcessOutput(status: 1, stdout: "", stderr: "error: branch 'clawban/task-1' already exists")
                }
                return ProcessOutput(status: 0, stdout: #"{"path":"\#(cloveWT.path)"}"#, stderr: "")
            }
        )

        XCTAssertEqual(created.kind, .clove)
        XCTAssertEqual(created.branch, "clawban/task-1-ab12")
        XCTAssertEqual(created.path, cloveWT.path)
        XCTAssertEqual(log.calls.count, 2)
        XCTAssertTrue(log.calls[0].contains("-C"))
        XCTAssertTrue(log.calls[0].contains("--no-setup"))
        XCTAssertTrue(log.calls[1].contains("clawban/task-1-ab12"))

        // Remove with all local safety rules passing -> Clove reports forked clone -> WorktreeError.forkedClone
        let removeLog = CallLog()
        let baseRunner = cleanMockRunner(repoPath: repo.path, worktreePath: cloveWT.path)
        do {
            try await WorktreeManager.remove(
                repoRoot: repo.path,
                worktreePath: cloveWT.path,
                kind: .clove,
                approveCloveSteps: false,
                force: false,
                keepForks: false,
                policy: .localOnly,
                clovePath: "/opt/homebrew/bin/clove",
                gitPath: "/usr/bin/git",
                lsofPath: "/usr/sbin/lsof",
                runner: { exe, args, cwd, env, stdin, timeout in
                    removeLog.append(args)
                    if exe.hasSuffix("clove") {
                        return ProcessOutput(status: 1, stdout: "", stderr: "Clone has dependent forks; pass --keep-forks")
                    }
                    return await baseRunner(exe, args, cwd, env, stdin, timeout)
                }
            )
            XCTFail("Expected forkedClone error")
        } catch let err as WorktreeManager.WorktreeError {
            if case .forkedClone = err {} else { XCTFail("Expected forkedClone, got \(err)") }
        }
        let cloveRmArgs = try XCTUnwrap(removeLog.calls.last)
        XCTAssertTrue(cloveRmArgs.contains("--no-teardown"))
        XCTAssertTrue(cloveRmArgs.contains("--"))
    }

    func testRealGitWorktreeCreateDirtyRefusalAndForceRemove() async throws {
        let repo = tempDir.appendingPathComponent("real-repo", isDirectory: true)
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)

        func git(_ args: [String]) async {
            let out = await ProcessRunner.run("/usr/bin/git", arguments: ["-C", repo.path] + args, timeout: 10)
            XCTAssertEqual(out.status, 0, "git \(args) failed: \(out.stderr)")
        }
        await git(["init", "-b", "main", "-q"])
        await git(["config", "user.email", "test@example.com"])
        await git(["config", "user.name", "Test"])
        try "hello\n".write(to: repo.appendingPathComponent("README.md"), atomically: true, encoding: .utf8)
        await git(["add", "README.md"])
        await git(["commit", "-m", "init", "-q"])

        let created = try await WorktreeManager.create(
            repoRoot: repo.path,
            branch: "clawban/wt-test",
            baseBranch: "main",
            useClove: false,
            gitPath: "/usr/bin/git"
        )
        XCTAssertEqual(created.kind, .git)
        XCTAssertTrue(FileManager.default.fileExists(atPath: created.path))

        // Dirty the worktree -> non-forced remove must refuse.
        try "dirty\n".write(to: URL(fileURLWithPath: created.path).appendingPathComponent("dirty.txt"),
                           atomically: true, encoding: .utf8)
        do {
            try await WorktreeManager.remove(repoRoot: repo.path, worktreePath: created.path, kind: .git,
                                             force: false, gitPath: "/usr/bin/git")
            XCTFail("Dirty worktree must be refused when force == false")
        } catch let err as WorktreeManager.WorktreeError {
            if case .dirtyWorktree = err {} else { XCTFail("Expected dirtyWorktree, got \(err)") }
        }

        // Forced remove succeeds (hard rules: not main root, not locked, not occupied, inside .worktrees).
        try await WorktreeManager.remove(repoRoot: repo.path, worktreePath: created.path, kind: .git,
                                         force: true, gitPath: "/usr/bin/git")
        XCTAssertFalse(FileManager.default.fileExists(atPath: created.path))
    }

    func testProcessRunnerSIGTERMToSIGKILLTimeout() async {
        let start = Date()
        let out = await ProcessRunner.run("/bin/sh",
                                          arguments: ["-c", "trap '' TERM; sleep 10"],
                                          timeout: 0.2,
                                          killGrace: 0.2)
        let elapsed = Date().timeIntervalSince(start)
        XCTAssertTrue(out.timedOut)
        XCTAssertEqual(out.status, -1)
        XCTAssertLessThan(elapsed, 2.0, "SIGKILL timeout must not hang waiting on orphaned child pipes")
    }

    // MARK: - Rule 1: Merged PR + HEAD SHA + Closed-Unmerged + Ambiguous/Missing Fail-Safe

    func testRule1MergedPRVerifiedHeadPassesAndSatisfiesRule3ForSquashMerge() async throws {
        let (repo, wt) = try makeRepoAndWorktree()
        let sha = "abcdef1234567890abcdef1234567890abcdef12"
        // File modified BEFORE merge
        let readme = wt.appendingPathComponent("README.md")
        try "hello".write(to: readme, atomically: true, encoding: .utf8)
        let mergedAt = Date().addingTimeInterval(60)

        let pr = PRDetails(
            url: "https://github.com/o/r/pull/42",
            number: 42,
            title: "Ship S9",
            state: "merged",
            isDraft: false,
            review: .approved,
            checks: .passing,
            headRefName: "feat/test",
            headSHA: sha,
            mergedAt: mergedAt
        )

        // Even with remote branch deleted (no upstream, rev-list --not --remotes = 3),
        // Rule 1 verifying HEAD == mergedHeadSHA satisfies Rule 3 for squash merges!
        let report = await SafeWorktreeGuard.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            knownPRs: [pr],
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(
                repoPath: repo.path,
                worktreePath: wt.path,
                branch: "feat/test",
                headSHA: sha,
                revListUpstreamCount: nil,
                revListRemotesCount: "3"
            )
        )
        XCTAssertTrue(report.isSafe, "Expected safe report, got violations: \(report.violations)")
        XCTAssertEqual(report.pr?.state, "MERGED")
    }

    func testRule1RefusesClosedUnmergedAsClosedNotMerged() async throws {
        let (repo, wt) = try makeRepoAndWorktree()
        let sha = "abcdef1234567890abcdef1234567890abcdef12"
        let ghJSON = #"[{"state":"CLOSED","headRefOid":"\#(sha)","mergedAt":null,"url":"https://github.com/o/r/pull/77"}]"#

        let report = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(
                repoPath: repo.path,
                worktreePath: wt.path,
                branch: "feat/closed",
                headSHA: sha,
                ghPRListJSON: ghJSON
            )
        )
        XCTAssertFalse(report.isSafe)
        XCTAssertTrue(report.violations.contains(.closedNotMerged(url: "https://github.com/o/r/pull/77")),
                      "Closed-unmerged PR must fail Rule 1 as closedNotMerged, got: \(report.violations)")
    }

    func testRule1RejectsHeadSHAMismatchAmbiguousPRAndMissingPR() async throws {
        let (repo, wt) = try makeRepoAndWorktree()
        let mergedISO = "2026-12-20T18:00:00Z"

        // 1. HEAD mismatch (new commit added after PR merged)
        let mismatchJSON = #"[{"state":"MERGED","headRefOid":"1111111111111111111111111111111111111111","mergedAt":"\#(mergedISO)","url":"https://github.com/o/r/pull/10"}]"#
        let mismatchReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(
                repoPath: repo.path,
                worktreePath: wt.path,
                headSHA: "2222222222222222222222222222222222222222",
                ghPRListJSON: mismatchJSON
            )
        )
        XCTAssertTrue(mismatchReport.violations.contains(.headSHAMismatch(
            worktreeHEAD: "2222222222222222222222222222222222222222",
            mergedHeadSHA: "1111111111111111111111111111111111111111"
        )))

        // 2. Ambiguous multiple PR matches
        let ambiguousJSON = """
        [
          {"state":"CLOSED","headRefOid":"1111111111111111111111111111111111111111","mergedAt":null,"url":"https://github.com/o/r/pull/10"},
          {"state":"MERGED","headRefOid":"2222222222222222222222222222222222222222","mergedAt":"\(mergedISO)","url":"https://github.com/o/r/pull/11"}
        ]
        """
        let ambiguousReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(repoPath: repo.path, worktreePath: wt.path, branch: "feat/dup", ghPRListJSON: ambiguousJSON)
        )
        XCTAssertTrue(ambiguousReport.violations.contains(.ambiguousPRMatch(count: 2, branch: "feat/dup")))

        // 3. Missing PR (empty array)
        let missingReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(repoPath: repo.path, worktreePath: wt.path, branch: "feat/no-pr", ghPRListJSON: "[]")
        )
        XCTAssertTrue(missingReport.violations.contains(.noMatchingPR(branch: "feat/no-pr")))

        // 4. Malformed gh JSON fails closed
        let malformedReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(repoPath: repo.path, worktreePath: wt.path, ghPRListJSON: "{not-json")
        )
        XCTAssertTrue(malformedReport.violations.contains { if case .prLookupFailed = $0 { return true }; return false })
    }

    // MARK: - Rules 2 & 3: Dirty Tree & Unpushed Commits

    func testRule2DirtyAndRule3UnpushedCommits() async throws {
        let (repo, wt) = try makeRepoAndWorktree()
        final class ArgBox: @unchecked Sendable {
            private let lock = NSLock()
            private var _seenUntrackedAll = false
            func mark() { lock.withLock { _seenUntrackedAll = true } }
            var seen: Bool { lock.withLock { _seenUntrackedAll } }
        }
        let box = ArgBox()

        let report = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .localOnly,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            runner: cleanMockRunner(
                repoPath: repo.path,
                worktreePath: wt.path,
                statusOutput: " M Sources/A.swift\n?? nested/new.txt\n",
                revListUpstreamCount: "2",
                onCommand: { exe, args in
                    if exe.hasSuffix("git") && args.contains("--untracked-files=all") {
                        box.mark()
                    }
                }
            )
        )
        XCTAssertTrue(box.seen, "Rule 2 must pass --untracked-files=all")
        XCTAssertTrue(report.violations.contains(.dirtyWorktree(changeCount: 2)))
        XCTAssertTrue(report.violations.contains(.unpushedCommits(count: 2)))
    }

    // MARK: - Rule 4: Non-Recursive lsof -F pcn -d cwd, Finder Exclusion & Canonical Path Components

    func testRule4NonRecursiveLsofIgnoresFinderRejectsOccupantAndAvoidsPrefixTrap() async throws {
        let (repo, wt) = try makeRepoAndWorktree(repoName: "app", containerSuffix: ".clove", worktreeName: "wt")
        let sibling = tempDir.appendingPathComponent("app.clove/wt-other", isDirectory: true)
        let nested = wt.appendingPathComponent("Sources/Sub", isDirectory: true)
        try FileManager.default.createDirectory(at: sibling, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: nested, withIntermediateDirectories: true)

        final class LsofArgsBox: @unchecked Sendable {
            private let lock = NSLock()
            private var _args: [String] = []
            func set(_ a: [String]) { lock.withLock { _args = a } }
            var args: [String] { lock.withLock { _args } }
        }
        let argsBox = LsofArgsBox()

        // 1. Finder inside wt AND zsh inside sibling `wt-other` (prefix trap!) -> MUST PASS!
        let lsofSafe = """
        p101
        cFinder
        fcwd
        n\(wt.path)
        p202
        czsh
        fcwd
        n\(sibling.path)
        """
        let safeReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .localOnly,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            runner: cleanMockRunner(
                repoPath: repo.path,
                worktreePath: wt.path,
                lsofOutput: lsofSafe,
                onCommand: { exe, args in
                    if exe.hasSuffix("lsof") { argsBox.set(args) }
                }
            )
        )
        XCTAssertEqual(argsBox.args, ["-F", "pcn", "-d", "cwd"], "Must use fast non-recursive lsof -F pcn -d cwd (never +D)")
        XCTAssertFalse(argsBox.args.contains("+D"))
        XCTAssertTrue(safeReport.isSafe, "Finder inside wt and zsh in sibling wt-other must NOT block: \(safeReport.violations)")

        // 2. Non-Finder process nested inside wt -> MUST FAIL Rule 4!
        let lsofOccupied = """
        p303
        czsh
        fcwd
        n\(nested.path)
        """
        let occupiedReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .localOnly,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            runner: cleanMockRunner(repoPath: repo.path, worktreePath: wt.path, lsofOutput: lsofOccupied)
        )
        XCTAssertFalse(occupiedReport.isSafe)
        XCTAssertTrue(occupiedReport.violations.contains {
            if case .occupiedByProcess(let p) = $0 { return p.pid == 303 && p.command == "zsh" }
            return false
        })

        // 3. lsof timeout fails safe as occupied
        let base = cleanMockRunner(repoPath: repo.path, worktreePath: wt.path)
        let timedOutReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .localOnly,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            runner: { exe, args, cwd, env, stdin, timeout in
                if exe.hasSuffix("lsof") {
                    return ProcessOutput(status: -1, stdout: "", stderr: "", timedOut: true)
                }
                return await base(exe, args, cwd, env, stdin, timeout)
            }
        )
        XCTAssertTrue(timedOutReport.violations.contains { if case .occupantCheckFailed = $0 { return true }; return false })
    }

    // MARK: - Rules 5 & 6 + Force Never Bypasses Hard Protections

    func testForceNeverBypassesMainRootLockedOccupiedOrOutsideAllowedRoot() async throws {
        let (repo, wt) = try makeRepoAndWorktree(repoName: "proj", containerSuffix: ".worktrees", worktreeName: "wt-a")
        let outsideDir = tempDir.appendingPathComponent("t3-worktrees/wt-ext", isDirectory: true)
        try FileManager.default.createDirectory(at: outsideDir, withIntermediateDirectories: true)

        let canonicalRepo = try XCTUnwrap(TrustedBinaryLocator.canonicalPath(repo.path))
        let canonicalWT = try XCTUnwrap(TrustedBinaryLocator.canonicalPath(wt.path))

        // 1. Main repository root refused even with force: true
        do {
            try await WorktreeManager.remove(
                repoRoot: repo.path,
                worktreePath: repo.path,
                kind: .git,
                force: true,
                policy: .localOnly,
                gitPath: "/usr/bin/git",
                lsofPath: "/usr/sbin/lsof",
                runner: cleanMockRunner(repoPath: repo.path, worktreePath: repo.path)
            )
            XCTFail("force == true must NEVER remove main repo root")
        } catch let err as WorktreeManager.WorktreeError {
            guard case .unsafeWorktree(let report) = err else { return XCTFail("Wrong error: \(err)") }
            XCTAssertTrue(report.violations.contains(.isMainRepoRoot))
        }

        // 2. Locked git worktree refused even with force: true
        let lockedPorcelain = """
        worktree \(canonicalRepo)
        HEAD 1111111111111111111111111111111111111111
        branch refs/heads/main

        worktree \(canonicalWT)
        HEAD 2222222222222222222222222222222222222222
        branch refs/heads/feat/locked
        locked keeping for release
        """
        do {
            try await WorktreeManager.remove(
                repoRoot: repo.path,
                worktreePath: wt.path,
                kind: .git,
                force: true,
                policy: .localOnly,
                gitPath: "/usr/bin/git",
                lsofPath: "/usr/sbin/lsof",
                runner: cleanMockRunner(repoPath: repo.path, worktreePath: wt.path, porcelainOutput: lockedPorcelain)
            )
            XCTFail("force == true must NEVER remove locked worktree")
        } catch let err as WorktreeManager.WorktreeError {
            guard case .unsafeWorktree(let report) = err else { return XCTFail("Wrong error: \(err)") }
            XCTAssertTrue(report.violations.contains(.worktreeLocked(reason: "keeping for release")))
        }

        // 3. Live process occupant refused even with force: true
        do {
            try await WorktreeManager.remove(
                repoRoot: repo.path,
                worktreePath: wt.path,
                kind: .git,
                force: true,
                policy: .localOnly,
                gitPath: "/usr/bin/git",
                lsofPath: "/usr/sbin/lsof",
                runner: cleanMockRunner(
                    repoPath: repo.path,
                    worktreePath: wt.path,
                    lsofOutput: "p777\ncclaude\nfcwd\nn\(wt.path)\n"
                )
            )
            XCTFail("force == true must NEVER remove occupied worktree")
        } catch let err as WorktreeManager.WorktreeError {
            guard case .unsafeWorktree(let report) = err else { return XCTFail("Wrong error: \(err)") }
            XCTAssertTrue(report.violations.contains { if case .occupiedByProcess = $0 { return true }; return false })
        }

        // 4. Outside allowed root refused even with force: true (including symlink escape)
        let escapeLink = tempDir.appendingPathComponent("proj.clove/escape")
        try FileManager.default.createDirectory(at: escapeLink.deletingLastPathComponent(), withIntermediateDirectories: true)
        try FileManager.default.createSymbolicLink(at: escapeLink, withDestinationURL: outsideDir)
        do {
            try await WorktreeManager.remove(
                repoRoot: repo.path,
                worktreePath: escapeLink.path,
                kind: .clove,
                force: true,
                policy: .localOnly,
                clovePath: "/opt/homebrew/bin/clove",
                gitPath: "/usr/bin/git",
                lsofPath: "/usr/sbin/lsof",
                runner: cleanMockRunner(repoPath: repo.path, worktreePath: outsideDir.path)
            )
            XCTFail("Symlink escaping allowed root must be refused even with force == true")
        } catch let err as WorktreeManager.WorktreeError {
            guard case .unsafeWorktree(let report) = err else { return XCTFail("Wrong error: \(err)") }
            XCTAssertTrue(report.violations.contains { if case .outsideAllowedRoot = $0 { return true }; return false })
        }

        // 5. `.claude/worktrees/<name>` IS an allowed worktree root
        let (_, claudeWT) = try makeRepoAndWorktree(repoName: "proj", containerSuffix: ".claude/worktrees", worktreeName: "agent-1")
        let claudeReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: claudeWT.path,
            policy: .localOnly,
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            runner: cleanMockRunner(repoPath: repo.path, worktreePath: claudeWT.path)
        )
        XCTAssertTrue(claudeReport.isSafe, "Expected .claude/worktrees/ to be allowed: \(claudeReport.violations)")
    }

    // MARK: - Rule 7: Top-2-Level File Modification After Merge (Ignoring .DS_Store)

    func testRule7PostMergeFileEditBlocksWhileDSStoreIsIgnored() async throws {
        let (repo, wt) = try makeRepoAndWorktree()
        let sha = "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef"
        let subDir = wt.appendingPathComponent("Sources", isDirectory: true)
        try FileManager.default.createDirectory(at: subDir, withIntermediateDirectories: true)

        let past = Date().addingTimeInterval(-600)
        let mergedAt = Date().addingTimeInterval(-300)
        let afterMerge = Date().addingTimeInterval(-30)

        // Write normal file BEFORE merge and .DS_Store AFTER merge -> MUST PASS!
        let oldFile = subDir.appendingPathComponent("Model.swift")
        try "struct A {}".write(to: oldFile, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.modificationDate: past], ofItemAtPath: oldFile.path)

        let dsStore = wt.appendingPathComponent(".DS_Store")
        try Data([0, 1, 2]).write(to: dsStore)
        try FileManager.default.setAttributes([.modificationDate: afterMerge], ofItemAtPath: dsStore.path)

        let pr = PRDetails(
            url: "https://github.com/o/r/pull/55",
            number: 55,
            title: "Merged",
            state: "merged",
            isDraft: false,
            review: .approved,
            checks: .passing,
            headRefName: "feat/r7",
            headSHA: sha,
            mergedAt: mergedAt
        )

        let passReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            knownPRs: [pr],
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(repoPath: repo.path, worktreePath: wt.path, branch: "feat/r7", headSHA: sha)
        )
        XCTAssertTrue(passReport.isSafe, ".DS_Store edited after merge must be ignored: \(passReport.violations)")

        // Now touch a level-2 file AFTER merge -> MUST FAIL Rule 7!
        try FileManager.default.setAttributes([.modificationDate: afterMerge], ofItemAtPath: oldFile.path)
        let failReport = await WorktreeManager.evaluateSafety(
            repoRoot: repo.path,
            worktreePath: wt.path,
            policy: .strict,
            knownPRs: [pr],
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: cleanMockRunner(repoPath: repo.path, worktreePath: wt.path, branch: "feat/r7", headSHA: sha)
        )
        XCTAssertFalse(failReport.isSafe)
        XCTAssertTrue(failReport.violations.contains {
            if case .modifiedAfterMerge(let file, _, _) = $0 { return file == "Sources/Model.swift" }
            return false
        })
    }

    // MARK: - Discovery (Clove + Git), Tracked-Only Default Selection (A4), and Revalidation Before Sweep

    func testDiscoverCandidatesCombinesCloveAndGitPreselectsTrackedMergedOnlyAndRevalidatesBeforeSweep() async throws {
        let repo = tempDir.appendingPathComponent("alpha", isDirectory: true)
        let trackedMergedClove = tempDir.appendingPathComponent("alpha.clove/feat-merged", isDirectory: true)
        let untrackedMergedClove = tempDir.appendingPathComponent("alpha.clove/t3-untracked", isDirectory: true)
        let trackedClosedGit = tempDir.appendingPathComponent("alpha.worktrees/feat-closed", isDirectory: true)
        let trackedDirtyGit = tempDir.appendingPathComponent("alpha.worktrees/feat-dirty", isDirectory: true)
        for dir in [repo, trackedMergedClove, untrackedMergedClove, trackedClosedGit, trackedDirtyGit] {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        }
        // Mark Clove fallback dir with `.git` so filesystem fallback also discovers it cleanly.
        try "gitdir: .".write(to: untrackedMergedClove.appendingPathComponent(".git"), atomically: true, encoding: .utf8)

        let cRepo = try XCTUnwrap(TrustedBinaryLocator.canonicalPath(repo.path))
        let cTrackedMerged = try XCTUnwrap(TrustedBinaryLocator.canonicalPath(trackedMergedClove.path))
        let cUntrackedMerged = try XCTUnwrap(TrustedBinaryLocator.canonicalPath(untrackedMergedClove.path))
        let cTrackedClosed = try XCTUnwrap(TrustedBinaryLocator.canonicalPath(trackedClosedGit.path))
        let cTrackedDirty = try XCTUnwrap(TrustedBinaryLocator.canonicalPath(trackedDirtyGit.path))

        let sha1 = "1111111111111111111111111111111111111111"
        let sha2 = "2222222222222222222222222222222222222222"
        let sha3 = "3333333333333333333333333333333333333333"
        let sha4 = "4444444444444444444444444444444444444444"
        let mergedAt = Date().addingTimeInterval(60)

        let porcelain = """
        worktree \(cRepo)
        HEAD 0000000000000000000000000000000000000000
        branch refs/heads/main

        worktree \(cTrackedClosed)
        HEAD \(sha3)
        branch refs/heads/feat/closed

        worktree \(cTrackedDirty)
        HEAD \(sha4)
        branch refs/heads/feat/dirty
        """
        let cloveJSON = #"[{"path":"\#(trackedMergedClove.path)","branch":"feat/merged"}]"#

        let knownPRs: [PRDetails] = [
            PRDetails(url: "https://github.com/o/r/pull/1", number: 1, title: "Merged", state: "merged",
                      isDraft: false, review: .approved, checks: .passing, headRefName: "feat/merged",
                      headSHA: sha1, mergedAt: mergedAt),
            PRDetails(url: "https://github.com/o/r/pull/2", number: 2, title: "Untracked", state: "merged",
                      isDraft: false, review: .approved, checks: .passing, headRefName: "t3/untracked",
                      headSHA: sha2, mergedAt: mergedAt),
            PRDetails(url: "https://github.com/o/r/pull/3", number: 3, title: "Closed", state: "closed",
                      isDraft: false, review: .none, checks: .none, headRefName: "feat/closed",
                      headSHA: sha3, mergedAt: nil),
            PRDetails(url: "https://github.com/o/r/pull/4", number: 4, title: "Dirty", state: "merged",
                      isDraft: false, review: .approved, checks: .passing, headRefName: "feat/dirty",
                      headSHA: sha4, mergedAt: mergedAt),
        ]

        final class SweepState: @unchecked Sendable {
            private let lock = NSLock()
            private var _makeTrackedMergedOccupied = false
            private var _removedArgs: [[String]] = []
            func setOccupied(_ v: Bool) { lock.withLock { _makeTrackedMergedOccupied = v } }
            var isOccupied: Bool { lock.withLock { _makeTrackedMergedOccupied } }
            func recordRemove(_ args: [String]) { lock.withLock { _removedArgs.append(args) } }
            var removedArgs: [[String]] { lock.withLock { _removedArgs } }
        }
        let state = SweepState()

        let runner: ProcessRunner.Handler = { exe, args, _, _, _, _ in
            if exe.hasSuffix("lsof") {
                if state.isOccupied {
                    return ProcessOutput(status: 0, stdout: "p999\nczsh\nfcwd\nn\(cTrackedMerged)\n", stderr: "")
                }
                return ProcessOutput(status: 0, stdout: "p10\ncFinder\nfcwd\nn\(cTrackedMerged)\n", stderr: "")
            }
            if exe.hasSuffix("clove") {
                if args.contains("ls") {
                    return ProcessOutput(status: 0, stdout: cloveJSON, stderr: "")
                }
                if args.contains("rm") {
                    state.recordRemove(args)
                    return ProcessOutput(status: 0, stdout: "{}", stderr: "")
                }
                return ProcessOutput(status: 0, stdout: "{}", stderr: "")
            }
            if exe.hasSuffix("git") {
                if args.contains("worktree") && args.contains("list") {
                    return ProcessOutput(status: 0, stdout: porcelain, stderr: "")
                }
                let wtArg = args.count > 1 ? args[1] : ""
                if args.contains("status") {
                    return ProcessOutput(status: 0, stdout: wtArg == cTrackedDirty ? " M file.swift\n" : "", stderr: "")
                }
                if args.contains("rev-parse") && args.contains("HEAD") {
                    switch wtArg {
                    case cTrackedMerged: return ProcessOutput(status: 0, stdout: sha1 + "\n", stderr: "")
                    case cUntrackedMerged: return ProcessOutput(status: 0, stdout: sha2 + "\n", stderr: "")
                    case cTrackedClosed: return ProcessOutput(status: 0, stdout: sha3 + "\n", stderr: "")
                    case cTrackedDirty: return ProcessOutput(status: 0, stdout: sha4 + "\n", stderr: "")
                    default: return ProcessOutput(status: 1, stdout: "", stderr: "")
                    }
                }
                if args.contains("symbolic-ref") {
                    switch wtArg {
                    case cTrackedMerged: return ProcessOutput(status: 0, stdout: "feat/merged\n", stderr: "")
                    case cUntrackedMerged: return ProcessOutput(status: 0, stdout: "t3/untracked\n", stderr: "")
                    case cTrackedClosed: return ProcessOutput(status: 0, stdout: "feat/closed\n", stderr: "")
                    case cTrackedDirty: return ProcessOutput(status: 0, stdout: "feat/dirty\n", stderr: "")
                    default: return ProcessOutput(status: 1, stdout: "", stderr: "")
                    }
                }
                if args.contains("rev-list") {
                    return ProcessOutput(status: 0, stdout: "0\n", stderr: "")
                }
            }
            return ProcessOutput(status: 0, stdout: "", stderr: "")
        }

        let candidates = await WorktreeManager.discoverCandidates(
            repoRoot: repo.path,
            trackedPaths: [trackedMergedClove.path, trackedClosedGit.path, trackedDirtyGit.path],
            knownPRs: knownPRs,
            clovePath: "/opt/homebrew/bin/clove",
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            diskSizeProvider: { _ in 42_000_000 },
            runner: runner
        )

        XCTAssertEqual(candidates.count, 4, "Must discover both Clove APFS clones (ls + fallback) and git worktrees")
        let byPath = Dictionary(uniqueKeysWithValues: candidates.map { ($0.canonicalPath, $0) })

        XCTAssertEqual(byPath[cTrackedMerged]?.kind, .clove)
        XCTAssertEqual(byPath[cTrackedMerged]?.isTrackedByClawban, true)
        XCTAssertEqual(byPath[cTrackedMerged]?.isDefaultSelected, true)

        // Untracked clean Clove clone is discovered & removable, but NOT default-selected (Tanner A4).
        XCTAssertEqual(byPath[cUntrackedMerged]?.kind, .clove)
        XCTAssertEqual(byPath[cUntrackedMerged]?.isTrackedByClawban, false)
        XCTAssertEqual(byPath[cUntrackedMerged]?.isRemovable, true)
        XCTAssertEqual(byPath[cUntrackedMerged]?.isDefaultSelected, false)
        XCTAssertFalse(WorktreeSweepLogic.canSelect(try XCTUnwrap(byPath[cUntrackedMerged]), allowUntracked: false))

        // Closed-unmerged tracked git worktree is NOT removable and NOT selected.
        XCTAssertEqual(byPath[cTrackedClosed]?.kind, .git)
        XCTAssertEqual(byPath[cTrackedClosed]?.isRemovable, false)
        XCTAssertEqual(byPath[cTrackedClosed]?.isDefaultSelected, false)
        XCTAssertTrue(byPath[cTrackedClosed]?.safety.violations.contains(.closedNotMerged(url: "https://github.com/o/r/pull/3")) == true)

        // Dirty tracked git worktree is NOT removable and NOT selected.
        XCTAssertEqual(byPath[cTrackedDirty]?.isRemovable, false)

        // Default selection contains ONLY the tracked merged clean worktree!
        let defaultSelection = WorktreeSweepLogic.defaultSelection(for: candidates)
        XCTAssertEqual(defaultSelection, [cTrackedMerged])

        // Revalidation before deletion: occupy trackedMerged AFTER preview -> sweep MUST skip it and not call clove rm!
        state.setOccupied(true)
        let skippedResult = await WorktreeManager.sweep(
            repoRoot: repo.path,
            candidates: candidates,
            selectedCanonicalPaths: defaultSelection,
            knownPRs: knownPRs,
            clovePath: "/opt/homebrew/bin/clove",
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: runner
        )
        XCTAssertTrue(skippedResult.removedPaths.isEmpty)
        XCTAssertEqual(skippedResult.skipped.count, 1)
        XCTAssertTrue(skippedResult.skipped[0].reason.contains("zsh"))
        XCTAssertTrue(state.removedArgs.isEmpty)

        // Once unoccupied, sweep removes ONLY the selected clean worktree!
        state.setOccupied(false)
        let okResult = await WorktreeManager.sweep(
            repoRoot: repo.path,
            candidates: candidates,
            selectedCanonicalPaths: defaultSelection,
            knownPRs: knownPRs,
            clovePath: "/opt/homebrew/bin/clove",
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            runner: runner
        )
        XCTAssertEqual(okResult.removedPaths, [cTrackedMerged])
        XCTAssertEqual(okResult.reclaimedBytes, 42_000_000)
        XCTAssertEqual(state.removedArgs.count, 1)
    }

    // MARK: - Rex Settlement Ordering (Preflight -> Close Pane -> Confirm Exit -> Revalidate -> Remove)

    func testRexSettlementClosesPaneConfirmsExitAndRevalidatesBeforeRemoving() async throws {
        let (repo, cloveWT) = try makeRepoAndWorktree(repoName: "rex-repo", containerSuffix: ".clove", worktreeName: "task-ord")
        let initOut = await ProcessRunner.run("/usr/bin/git", arguments: ["init", "-q", repo.path])
        XCTAssertEqual(initOut.status, 0)

        final class TraceBox: @unchecked Sendable {
            private let lock = NSLock()
            private var _events: [String] = []
            private var _closeCount = 0
            private var _inspectAfterClose = 0
            private var _evalCount = 0
            private var _keepUnrelatedOccupant = false

            func record(_ e: String) { lock.withLock { _events.append(e) } }
            var events: [String] { lock.withLock { _events } }
            func markClosed() { lock.withLock { _closeCount += 1; _events.append("closeBlock") } }
            func nextInspectHasBlock() -> Bool {
                lock.withLock {
                    guard _closeCount > 0 else { return true }
                    _inspectAfterClose += 1
                    // Block exits on the 2nd inspect poll after close.
                    let stillOpen = _inspectAfterClose < 2
                    _events.append(stillOpen ? "inspect:stillOpen" : "inspect:exited")
                    return stillOpen
                }
            }
            func nextEvalNumber() -> Int {
                lock.withLock {
                    _evalCount += 1
                    return _evalCount
                }
            }
            func setUnrelatedOccupant(_ v: Bool) { lock.withLock { _keepUnrelatedOccupant = v } }
            var keepUnrelatedOccupant: Bool { lock.withLock { _keepUnrelatedOccupant } }
        }

        let sid = "session:01a2726e-b61e-7e66-9b31-597c4e9d9d77"
        let wid = "window:01a2726e-b62f-72e9-a4b5-76d02c01e3ab"
        let bid = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42"
        let agentID = "cb_0123456789abcdef0123456789abcdef"

        // Case 1: Preflight sees only target pane occupying -> closes pane -> confirms exit -> post-close revalidation passes -> removes!
        let trace = TraceBox()
        let rexClient = RexClient(
            runner: { _, args, _, _, _, _ in
                if args.contains("close") {
                    trace.markClosed()
                    return ProcessOutput(status: 0, stdout: "{}", stderr: "")
                }
                if args.contains("inspect") {
                    if trace.nextInspectHasBlock() {
                        return ProcessOutput(status: 0, stdout: #"{"session_id":"\#(sid)","label":"s","windows":[{"window_id":"\#(wid)","label":"w","blocks":[{"block_id":"\#(bid)"}]}]}"#, stderr: "")
                    }
                    return ProcessOutput(status: 0, stdout: #"{"session_id":"\#(sid)","label":"s","windows":[]}"#, stderr: "")
                }
                return ProcessOutput(status: 0, stdout: "{}", stderr: "")
            },
            rexBinaryResolver: { "/usr/local/bin/rex" }
        )

        let runtime = RexRuntime(
            rexClient: rexClient,
            tokenStore: ScopedTokenStore(directory: tempDir.appendingPathComponent("tok-ord")),
            auditLog: RexAuditLog(logURL: tempDir.appendingPathComponent("audit-ord.jsonl")),
            promptsDirectory: tempDir.appendingPathComponent("prompts-ord"),
            safeWorktreeRemover: { _, _, _, _, _, policy, _ in
                trace.record("remove:requireMergedPR=\(policy.requireMergedPR)")
            },
            worktreeSafetyEvaluator: { repoRoot, wtPath, policy, _, _ in
                let n = trace.nextEvalNumber()
                if n == 1 {
                    trace.record("preflight:requireMergedPR=\(policy.requireMergedPR)")
                    // Target Rex pane is still open during preflight -> occupiedByProcess only.
                    return WorktreeManager.SafetyReport(
                        repoRoot: repoRoot, worktreePath: wtPath,
                        canonicalRepoRoot: repoRoot, canonicalWorktreePath: wtPath,
                        policy: policy,
                        violations: [.occupiedByProcess(WorktreeManager.OccupantProcess(pid: 555, command: "claude", cwd: wtPath))]
                    )
                }
                trace.record("postCloseRevalidate:requireMergedPR=\(policy.requireMergedPR)")
                return WorktreeManager.SafetyReport(
                    repoRoot: repoRoot, worktreePath: wtPath,
                    canonicalRepoRoot: repoRoot, canonicalWorktreePath: wtPath,
                    policy: policy,
                    violations: trace.keepUnrelatedOccupant
                        ? [.occupiedByProcess(WorktreeManager.OccupantProcess(pid: 888, command: "zsh", cwd: wtPath))]
                        : []
                )
            },
            paneExitPollAttempts: 5,
            paneExitPollDelay: .milliseconds(1)
        )

        let agent = CardAgent(
            threadID: "rex:\(bid)",
            status: .completed,
            branch: "feat/abandoned",
            worktreePath: cloveWT.path,
            runtime: .rex,
            rex: RexAgentRef(agentID: agentID, sessionID: sid, windowID: wid, blockID: bid,
                             cli: .claude, worktreeKind: .clove, paneCount: 1)
        )

        // Explicit user settle & remove passes requireMergedPR: false
        try await runtime.settle(agent: agent, settled: true, removeWorktree: true, keepForks: false, policy: .localOnly)
        XCTAssertEqual(trace.events, [
            "preflight:requireMergedPR=false",
            "closeBlock",
            "inspect:stillOpen",
            "inspect:exited",
            "postCloseRevalidate:requireMergedPR=false",
            "remove:requireMergedPR=false",
        ])

        // Case 2: Unrelated process still occupying worktree AFTER target pane closes -> MUST refuse removal!
        let trace2 = TraceBox()
        trace2.setUnrelatedOccupant(true)
        let rexClient2 = RexClient(
            runner: { _, args, _, _, _, _ in
                if args.contains("close") {
                    trace2.markClosed()
                    return ProcessOutput(status: 0, stdout: "{}", stderr: "")
                }
                if args.contains("inspect") {
                    if trace2.nextInspectHasBlock() {
                        return ProcessOutput(status: 0, stdout: #"{"session_id":"\#(sid)","label":"s","windows":[{"window_id":"\#(wid)","label":"w","blocks":[{"block_id":"\#(bid)"}]}]}"#, stderr: "")
                    }
                    return ProcessOutput(status: 0, stdout: #"{"session_id":"\#(sid)","label":"s","windows":[]}"#, stderr: "")
                }
                return ProcessOutput(status: 0, stdout: "{}", stderr: "")
            },
            rexBinaryResolver: { "/usr/local/bin/rex" }
        )
        let runtime2 = RexRuntime(
            rexClient: rexClient2,
            tokenStore: ScopedTokenStore(directory: tempDir.appendingPathComponent("tok-ord2")),
            auditLog: RexAuditLog(logURL: tempDir.appendingPathComponent("audit-ord2.jsonl")),
            promptsDirectory: tempDir.appendingPathComponent("prompts-ord2"),
            safeWorktreeRemover: { _, _, _, _, _, _, _ in
                trace2.record("remove")
            },
            worktreeSafetyEvaluator: { repoRoot, wtPath, policy, _, _ in
                let n = trace2.nextEvalNumber()
                trace2.record(n == 1 ? "preflight" : "postCloseRevalidate")
                return WorktreeManager.SafetyReport(
                    repoRoot: repoRoot, worktreePath: wtPath,
                    canonicalRepoRoot: repoRoot, canonicalWorktreePath: wtPath,
                    policy: policy,
                    violations: [.occupiedByProcess(WorktreeManager.OccupantProcess(pid: 888, command: "zsh", cwd: wtPath))]
                )
            },
            paneExitPollAttempts: 5,
            paneExitPollDelay: .milliseconds(1)
        )
        do {
            try await runtime2.settle(agent: agent, settled: true, removeWorktree: true, keepForks: false, policy: .localOnly)
            XCTFail("Expected post-close occupancy refusal for unrelated process")
        } catch let err as WorktreeManager.WorktreeError {
            guard case .unsafeWorktree(let report) = err else { return XCTFail("Wrong error: \(err)") }
            XCTAssertTrue(report.violations.contains { if case .occupiedByProcess(let p) = $0 { return p.pid == 888 }; return false })
        }
        XCTAssertFalse(trace2.events.contains("remove"), "Worktree must NEVER be removed when unrelated process holds cwd")
    }

    // MARK: - All 3 Rex Launch-Failure Rollback Paths (requireMergedPR: false)

    func testAllThreeRexLaunchRollbackPathsUseLocalOnlySafetyGuard() async throws {
        let (repo, wt) = try makeRepoAndWorktree(repoName: "rb-repo", containerSuffix: ".clove", worktreeName: "rb-wt")
        let workspace = RexWorkspaceLink(repoPath: repo.path, repoTitle: "rb-repo", baseBranch: "main", useClove: true)

        final class RollbackRecorder: @unchecked Sendable {
            private let lock = NSLock()
            private var _events: [String] = []
            func record(_ s: String) { lock.withLock { _events.append(s) } }
            var events: [String] { lock.withLock { _events } }
        }

        // Path 1: issuePendingToken throws after worktree creation (tokens directory blocked by a regular file).
        do {
            let rec = RollbackRecorder()
            let blockedTokensPath = tempDir.appendingPathComponent("not-a-dir-tokens")
            try Data("blocker".utf8).write(to: blockedTokensPath)

            let rt = RexRuntime(
                rexClient: RexClient(runner: { _, _, _, _, _, _ in ProcessOutput(status: 0, stdout: "{}", stderr: "") },
                                     rexBinaryResolver: { "/usr/local/bin/rex" }),
                tokenStore: ScopedTokenStore(directory: blockedTokensPath),
                auditLog: RexAuditLog(logURL: tempDir.appendingPathComponent("rb1.log")),
                promptsDirectory: tempDir.appendingPathComponent("rb1-prompts"),
                cliBinaryResolver: { _ in "/opt/homebrew/bin/claude" },
                worktreeCreator: { _, branch, _, _, _ in
                    WorktreeManager.CreatedWorktree(path: wt.path, branch: branch, kind: .clove)
                },
                safeWorktreeRemover: { _, path, _, _, _, policy, _ in
                    rec.record("rollback:\(path):requireMergedPR=\(policy.requireMergedPR)")
                },
                worktreeSafetyEvaluator: { repoRoot, wtPath, policy, _, _ in
                    rec.record("eval:requireMergedPR=\(policy.requireMergedPR)")
                    return WorktreeManager.SafetyReport(
                        repoRoot: repoRoot, worktreePath: wtPath,
                        canonicalRepoRoot: repoRoot, canonicalWorktreePath: wtPath,
                        policy: policy, violations: []
                    )
                },
                paneExitPollAttempts: 2,
                paneExitPollDelay: .milliseconds(1)
            )
            let req = AgentStartRequest(
                cardID: UUID(), boardID: UUID(), boardName: "B", title: "T",
                prompt: "Hello", baseBranch: "main", branch: "feat/rb1",
                useWorktree: true, rexWorkspace: workspace
            )
            do {
                _ = try await rt.start(req)
                XCTFail("Expected issuePendingToken to throw")
            } catch {}
            XCTAssertEqual(rec.events, [
                "eval:requireMergedPR=false",
                "rollback:\(wt.path):requireMergedPR=false",
            ])
        }

        // Path 2: buildLaunchCommand throws (invalid model slug) after worktree creation & token issuance.
        do {
            let rec = RollbackRecorder()
            let rt = RexRuntime(
                rexClient: RexClient(runner: { _, _, _, _, _, _ in ProcessOutput(status: 0, stdout: "{}", stderr: "") },
                                     rexBinaryResolver: { "/usr/local/bin/rex" }),
                tokenStore: ScopedTokenStore(directory: tempDir.appendingPathComponent("rb2-tokens")),
                auditLog: RexAuditLog(logURL: tempDir.appendingPathComponent("rb2.log")),
                promptsDirectory: tempDir.appendingPathComponent("rb2-prompts"),
                cliBinaryResolver: { _ in "/opt/homebrew/bin/claude" },
                worktreeCreator: { _, branch, _, _, _ in
                    WorktreeManager.CreatedWorktree(path: wt.path, branch: branch, kind: .clove)
                },
                safeWorktreeRemover: { _, path, _, _, _, policy, _ in
                    rec.record("rollback:\(path):requireMergedPR=\(policy.requireMergedPR)")
                },
                worktreeSafetyEvaluator: { repoRoot, wtPath, policy, _, _ in
                    rec.record("eval:requireMergedPR=\(policy.requireMergedPR)")
                    return WorktreeManager.SafetyReport(
                        repoRoot: repoRoot, worktreePath: wtPath,
                        canonicalRepoRoot: repoRoot, canonicalWorktreePath: wtPath,
                        policy: policy, violations: []
                    )
                },
                paneExitPollAttempts: 2,
                paneExitPollDelay: .milliseconds(1)
            )
            let req = AgentStartRequest(
                cardID: UUID(), boardID: UUID(), boardName: "B", title: "T",
                prompt: "Hello", baseBranch: "main", branch: "feat/rb2",
                useWorktree: true, rexWorkspace: workspace,
                rexModel: "--dangerously-skip-permissions"
            )
            do {
                _ = try await rt.start(req)
                XCTFail("Expected buildLaunchCommand to throw on invalid model slug")
            } catch {}
            XCTAssertEqual(rec.events, [
                "eval:requireMergedPR=false",
                "rollback:\(wt.path):requireMergedPR=false",
            ])
        }

        // Path 3: tokenStore.activateToken fails AFTER pane creation (bad blockID format returned by rex).
        // Must close the newly created pane, confirm exit, and roll back the worktree with requireMergedPR: false!
        do {
            let rec = RollbackRecorder()
            let sid = "session:01a2726e-b61e-7e66-9b31-597c4e9d9d77"
            let wid = "window:01a2726e-b62f-72e9-a4b5-76d02c01e3ab"
            let bid = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42"
            let tokensDir = tempDir.appendingPathComponent("rb3-tokens")
            let tokenStore = ScopedTokenStore(directory: tokensDir)

            let rexClient = RexClient(
                runner: { _, args, _, _, _, _ in
                    if args.contains("ls") {
                        return ProcessOutput(status: 0, stdout: #"{"sessions":[]}"#, stderr: "")
                    }
                    if args.contains("new") {
                        // Sabotage tokens registry right before activateToken runs by making registry a directory,
                        // so activateToken throws after the Rex pane is created!
                        let regURL = tokensDir.appendingPathComponent("registry.json")
                        try? FileManager.default.removeItem(at: regURL)
                        try? FileManager.default.createDirectory(at: regURL, withIntermediateDirectories: true)
                        return ProcessOutput(status: 0, stdout: #"{"session_id":"\#(sid)","window_id":"\#(wid)","block_id":"\#(bid)"}"#, stderr: "")
                    }
                    if args.contains("close") {
                        rec.record("closeBlock")
                        return ProcessOutput(status: 0, stdout: "{}", stderr: "")
                    }
                    if args.contains("inspect") {
                        rec.record("inspect:exited")
                        return ProcessOutput(status: 0, stdout: #"{"session_id":"\#(sid)","label":"s","windows":[]}"#, stderr: "")
                    }
                    return ProcessOutput(status: 0, stdout: "{}", stderr: "")
                },
                rexBinaryResolver: { "/usr/local/bin/rex" }
            )

            let rt = RexRuntime(
                rexClient: rexClient,
                tokenStore: tokenStore,
                auditLog: RexAuditLog(logURL: tempDir.appendingPathComponent("rb3.log")),
                promptsDirectory: tempDir.appendingPathComponent("rb3-prompts"),
                cliBinaryResolver: { _ in "/opt/homebrew/bin/claude" },
                worktreeCreator: { _, branch, _, _, _ in
                    WorktreeManager.CreatedWorktree(path: wt.path, branch: branch, kind: .clove)
                },
                safeWorktreeRemover: { _, path, _, _, _, policy, _ in
                    rec.record("rollback:\(path):requireMergedPR=\(policy.requireMergedPR)")
                },
                worktreeSafetyEvaluator: { repoRoot, wtPath, policy, _, _ in
                    rec.record("eval:requireMergedPR=\(policy.requireMergedPR)")
                    return WorktreeManager.SafetyReport(
                        repoRoot: repoRoot, worktreePath: wtPath,
                        canonicalRepoRoot: repoRoot, canonicalWorktreePath: wtPath,
                        policy: policy, violations: []
                    )
                },
                paneExitPollAttempts: 2,
                paneExitPollDelay: .milliseconds(1)
            )

            let req = AgentStartRequest(
                cardID: UUID(), boardID: UUID(), boardName: "B", title: "T",
                prompt: "Hello", baseBranch: "main", branch: "feat/rb3",
                useWorktree: true, rexWorkspace: workspace
            )
            do {
                _ = try await rt.start(req)
                XCTFail("Expected activateToken to throw after pane creation")
            } catch {}

            XCTAssertEqual(rec.events, [
                "closeBlock",
                "inspect:exited",
                "eval:requireMergedPR=false",
                "rollback:\(wt.path):requireMergedPR=false",
            ])
        }
    }

    func testDiscoverCandidatesEvaluatesConcurrentlyWithMaxFourConcurrencyAndDeterministicOrder() async throws {
        final class ConcurrencyTracker: @unchecked Sendable {
            private let lock = NSLock()
            private var active = 0
            private var peak = 0
            func enter() {
                lock.withLock {
                    active += 1
                    if active > peak { peak = active }
                }
            }
            func leave() {
                lock.withLock { active -= 1 }
            }
            var maxObserved: Int { lock.withLock { peak } }
        }

        let repo = tempDir.appendingPathComponent("parallel-repo", isDirectory: true)
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        let cloveRoot = tempDir.appendingPathComponent("parallel-repo.clove", isDirectory: true)
        try FileManager.default.createDirectory(at: cloveRoot, withIntermediateDirectories: true)

        // Create 10 Clove worktrees (including two with matching branch names to exercise the canonical-path tie-breaker).
        let names = (0..<10).map { String(format: "wt-%02d", $0) }
        var wtPaths: [String] = []
        var porcelainLines: [String] = [
            "worktree \(repo.path)",
            "HEAD 1111111111111111111111111111111111111111",
            "branch refs/heads/main",
            ""
        ]
        var cloveEntries: [String] = []
        for (idx, name) in names.enumerated() {
            let wt = cloveRoot.appendingPathComponent(name, isDirectory: true)
            try FileManager.default.createDirectory(at: wt, withIntermediateDirectories: true)
            try "gitdir: /tmp/fake".write(to: wt.appendingPathComponent(".git"), atomically: true, encoding: .utf8)
            wtPaths.append(wt.path)
            let branch = (idx == 3 || idx == 7) ? "feat/shared-label" : "feat/\(name)"
            cloveEntries.append(#"{"path":"\#(wt.path)","branch":"\#(branch)"}"#)
            porcelainLines += [
                "worktree \(wt.path)",
                "HEAD aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "branch refs/heads/\(branch)",
                ""
            ]
        }

        let runner = cleanMockRunner(
            repoPath: repo.path,
            worktreePath: wtPaths[0],
            porcelainOutput: porcelainLines.joined(separator: "\n"),
            cloveListJSON: "[\(cloveEntries.joined(separator: ","))]"
        )

        let tracker = ConcurrencyTracker()
        let first = await WorktreeManager.discoverCandidates(
            repoRoot: repo.path,
            trackedPaths: Set(wtPaths.prefix(4)),
            clovePath: "/opt/homebrew/bin/clove",
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            diskSizeProvider: { path in
                tracker.enter()
                defer { tracker.leave() }
                // Skew completion timing so higher-numbered items finish earlier.
                let suffix = Int(URL(fileURLWithPath: path).lastPathComponent.suffix(2)) ?? 0
                let ms = max(10, (10 - suffix) * 6)
                try? await Task.sleep(for: .milliseconds(ms))
                return UInt64((suffix + 1) * 1024)
            },
            runner: runner
        )

        // Run a second time with inverted delays so completion order reverses.
        let second = await WorktreeManager.discoverCandidates(
            repoRoot: repo.path,
            trackedPaths: Set(wtPaths.prefix(4)),
            clovePath: "/opt/homebrew/bin/clove",
            gitPath: "/usr/bin/git",
            lsofPath: "/usr/sbin/lsof",
            ghPath: "/opt/homebrew/bin/gh",
            diskSizeProvider: { path in
                let suffix = Int(URL(fileURLWithPath: path).lastPathComponent.suffix(2)) ?? 0
                let ms = max(10, (suffix + 1) * 6)
                try? await Task.sleep(for: .milliseconds(ms))
                return UInt64((suffix + 1) * 1024)
            },
            runner: runner
        )

        XCTAssertEqual(first.count, 10)
        XCTAssertGreaterThan(tracker.maxObserved, 1, "discoverCandidates should evaluate worktrees concurrently")
        XCTAssertLessThanOrEqual(
            tracker.maxObserved,
            WorktreeManager.maxDiscoveryConcurrency,
            "discoverCandidates concurrency must stay bounded at \(WorktreeManager.maxDiscoveryConcurrency)"
        )
        XCTAssertEqual(
            first.map(\.canonicalPath),
            second.map(\.canonicalPath),
            "Concurrent evaluation must preserve deterministic output ordering regardless of completion order"
        )
    }
}
