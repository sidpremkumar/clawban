import Foundation
import SQLite3
import XCTest
@testable import Clawban

@MainActor
final class ContextPressureAndRecycleTests: XCTestCase {
    private var tempDir: URL!
    private let t0 = Date(timeIntervalSince1970: 1_760_000_000)

    override func setUp() {
        super.setUp()
        tempDir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-s8-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: tempDir)
        super.tearDown()
    }

    // MARK: - Helpers

    private func makeT3DB() throws -> (path: String, db: OpaquePointer) {
        let dbPath = tempDir.appendingPathComponent("statev2-\(UUID().uuidString).sqlite").path
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(dbPath, &db), SQLITE_OK)
        let handle = try XCTUnwrap(db)
        let schema = """
            PRAGMA journal_mode=WAL;
            CREATE TABLE orchestration_v2_projection_threads (
                thread_id TEXT PRIMARY KEY,
                active_provider_thread_id TEXT,
                deleted_at TEXT,
                payload_json TEXT NOT NULL
            );
            CREATE TABLE orchestration_v2_projection_runs (
                run_id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                ordinal INTEGER NOT NULL,
                status TEXT NOT NULL,
                completed_at TEXT,
                payload_json TEXT NOT NULL
            );
            CREATE TABLE orchestration_v2_projection_turn_items (
                turn_item_id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                run_id TEXT,
                ordinal INTEGER NOT NULL,
                type TEXT NOT NULL,
                status TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );
            """
        XCTAssertEqual(sqlite3_exec(handle, schema, nil, nil, nil), SQLITE_OK)
        return (dbPath, handle)
    }

    private func execSQL(_ db: OpaquePointer, _ sql: String) {
        XCTAssertEqual(sqlite3_exec(db, sql, nil, nil, nil), SQLITE_OK)
    }

    private func makeStore() -> AppStore {
        let url = tempDir.appendingPathComponent("store-\(UUID().uuidString).json")
        return AppStore(fileURL: url)
    }

    private func validDigestMarkdown(sessionID: String) -> String {
        """
        Session: \(sessionID)

        ## Goal
        Ship compaction-aware context pressure and atomic recycle.

        ## Current state
        S7 merged; S8 implementation in progress on stacked branch.

        ## Open items
        - Finish unit tests for T3 compaction reset and Rex 20 KB gate
        - Capture Shipping Yard proof screenshot

        ## Next action
        Run xcodebuild test suite and verify ContextPressureAndRecycleTests pass.

        ## Blockers
        None currently; waiting on final test run.
        """
    }

    // MARK: - 1. T3 post-compaction reset & failed compaction ignored

    func testT3PostCompactionResetIgnoresFailedCompactions() async throws {
        let (dbPath, db) = try makeT3DB()
        defer { sqlite3_close(db) }

        execSQL(db, """
            INSERT INTO orchestration_v2_projection_threads VALUES (
                'th-compact', NULL, NULL,
                '{"modelSelection":{"instanceId":"claudeAgent","model":"claude-opus-4-6"}}'
            );
            INSERT INTO orchestration_v2_projection_runs VALUES (
                'run-1', 'th-compact', 1, 'completed', '2026-12-20T10:00:00Z', '{}'
            );
            """)

        // Pre-compaction bulk: 600 KB (~150k tokens = 75% of 200k).
        let bigText = String(repeating: "a", count: 600_000)
        // Compaction summary: 4 KB (~1k tokens).
        let summaryText = String(repeating: "s", count: 4_000)
        // Post-compaction messages: 40 KB (~10k tokens).
        let postText = String(repeating: "p", count: 40_000)

        let insertSQL = """
            INSERT INTO orchestration_v2_projection_turn_items
            (turn_item_id, thread_id, run_id, ordinal, type, status, updated_at, payload_json)
            VALUES (?, 'th-compact', 'run-1', ?, ?, ?, ?, ?)
            """
        func insertItem(id: String, ordinal: Int, type: String, status: String, updatedAt: String, payload: String) {
            var stmt: OpaquePointer?
            XCTAssertEqual(sqlite3_prepare_v2(db, insertSQL, -1, &stmt, nil), SQLITE_OK)
            defer { sqlite3_finalize(stmt) }
            let transient = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
            sqlite3_bind_text(stmt, 1, id, -1, transient)
            sqlite3_bind_int64(stmt, 2, Int64(ordinal))
            sqlite3_bind_text(stmt, 3, type, -1, transient)
            sqlite3_bind_text(stmt, 4, status, -1, transient)
            sqlite3_bind_text(stmt, 5, updatedAt, -1, transient)
            sqlite3_bind_text(stmt, 6, payload, -1, transient)
            XCTAssertEqual(sqlite3_step(stmt), SQLITE_DONE)
        }

        insertItem(id: "i1", ordinal: 1, type: "assistant_message", status: "completed",
                   updatedAt: "2026-12-20T10:01:00Z", payload: #"{"text":"\#(bigText)"}"#)
        // Succeeded compaction at ordinal 2 resets the baseline.
        insertItem(id: "i2", ordinal: 2, type: "compaction", status: "completed",
                   updatedAt: "2026-12-20T10:02:00Z", payload: #"{"summary":"\#(summaryText)"}"#)
        insertItem(id: "i3", ordinal: 3, type: "assistant_message", status: "completed",
                   updatedAt: "2026-12-20T10:03:00Z", payload: #"{"text":"\#(postText)"}"#)
        // Failed compaction at ordinal 4 MUST be ignored (must NOT reset context to 0).
        insertItem(id: "i4", ordinal: 4, type: "compaction", status: "failed",
                   updatedAt: "2026-12-20T10:04:00Z", payload: #"{"failure":{"message":"compaction timed out"}}"#)
        // Payload-marked failed compaction at ordinal 5 MUST also be ignored.
        insertItem(id: "i5", ordinal: 5, type: "compaction", status: "completed",
                   updatedAt: "2026-12-20T10:05:00Z", payload: #"{"failed":true,"error":"rate limited"}"#)

        let tracker = ContextPressureTracker()
        let rawHealth = await tracker.measureT3(threadID: "th-compact", dbPath: dbPath)
        let health = try XCTUnwrap(rawHealth)
        XCTAssertTrue(health.isApproximate)
        XCTAssertEqual(health.limitTokens, 200_000)
        // Post-compaction bytes = 4,000 + 40,000 = 44,000 -> 11,000 tokens (~5.5%, healthy).
        XCTAssertEqual(health.estimatedTokens, 11_000)
        XCTAssertEqual(health.level, .healthy)
    }

    // MARK: - 2. T3 streaming invalidation within a running turn

    func testT3InvalidatesDuringStreamingWithinSameRunOrdinal() async throws {
        let (dbPath, db) = try makeT3DB()
        defer { sqlite3_close(db) }

        execSQL(db, """
            INSERT INTO orchestration_v2_projection_threads VALUES (
                'th-stream', NULL, NULL,
                '{"modelSelection":{"instanceId":"claudeAgent","model":"claude-sonnet-4-5"}}'
            );
            INSERT INTO orchestration_v2_projection_runs VALUES (
                'run-1', 'th-stream', 1, 'running', NULL, '{}'
            );
            INSERT INTO orchestration_v2_projection_turn_items VALUES (
                'stream-item-1', 'th-stream', 'run-1', 1, 'assistant_message', 'running',
                '2026-12-20T10:10:00Z', '{"streaming":true,"text":"starting"}'
            );
            """)

        let tracker = ContextPressureTracker()
        let rawFirst = await tracker.measureT3(threadID: "th-stream", dbPath: dbPath)
        let first = try XCTUnwrap(rawFirst)
        XCTAssertEqual(first.level, .healthy)
        XCTAssertLessThan(first.percent, 5)

        // Grow payload IN PLACE on the SAME run ordinal (1) and SAME turn_item_id without changing run status!
        let grown = String(repeating: "x", count: 600_000) // ~150k tokens = 75% (elevated)
        let updateSQL = """
            UPDATE orchestration_v2_projection_turn_items
            SET payload_json = ?
            WHERE turn_item_id = 'stream-item-1'
            """
        var stmt: OpaquePointer?
        XCTAssertEqual(sqlite3_prepare_v2(db, updateSQL, -1, &stmt, nil), SQLITE_OK)
        defer { sqlite3_finalize(stmt) }
        let payload = #"{"streaming":true,"text":"\#(grown)"}"#
        sqlite3_bind_text(stmt, 1, payload, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        XCTAssertEqual(sqlite3_step(stmt), SQLITE_DONE)

        let rawSecond = await tracker.measureT3(threadID: "th-stream", dbPath: dbPath)
        let second = try XCTUnwrap(rawSecond)
        XCTAssertEqual(second.estimatedTokens, 150_000)
        XCTAssertEqual(second.level, .elevated)
        XCTAssertEqual(second.percent, 75.0, accuracy: 0.1)
    }

    // MARK: - 3. Rex 20 KB gate, turn-completion refresh, and confined FD

    func testRexClaudeJSONL20KBGateAndTurnCompletionRefresh() async throws {
        let workspaceDir = tempDir.appendingPathComponent("repo-a", isDirectory: true)
        let projectsRoot = tempDir.appendingPathComponent("claude-projects", isDirectory: true)
        try FileManager.default.createDirectory(at: workspaceDir, withIntermediateDirectories: true)
        let subdir = RexTranscriptReader.claudeProjectSubdirName(forWorkspaceRoot: workspaceDir.path)
        let projectDir = projectsRoot.appendingPathComponent(subdir, isDirectory: true)
        try FileManager.default.createDirectory(at: projectDir, withIntermediateDirectories: true)

        let transcriptURL = projectDir.appendingPathComponent("session-1.jsonl")
        func assistantLine(input: Int, cacheRead: Int, cacheCreate: Int, pad: Int = 0) -> String {
            let extra = pad > 0 ? String(repeating: "z", count: pad) : "ok"
            return #"{"type":"assistant","message":{"role":"assistant","model":"claude-opus-4-6","content":[{"type":"text","text":"\#(extra)"}],"usage":{"input_tokens":\#(input),"cache_read_input_tokens":\#(cacheRead),"cache_creation_input_tokens":\#(cacheCreate)}}}"# + "\n"
        }

        // Initial write: 10k + 130k + 8k = 148k / 200k = 74% (elevated, exact).
        try assistantLine(input: 10_000, cacheRead: 130_000, cacheCreate: 8_000)
            .write(to: transcriptURL, atomically: true, encoding: .utf8)

        let rexRef = RexAgentRef(
            agentID: "cb_10000000000000000000000000000001",
            sessionID: "session:1",
            windowID: "window:1",
            blockID: "block:1",
            cli: .claude,
            model: "claude-opus-4-6",
            worktreeKind: .none
        )
        let tracker = ContextPressureTracker()
        let baseReq = ContextPressureRequest(
            threadID: "rex:block:1",
            runtime: .rex,
            modelSlug: "claude-opus-4-6",
            provider: "claude",
            rex: rexRef,
            workspaceRoot: workspaceDir.path,
            turnCompleted: false
        )

        let rawFirst = await tracker.measureRex(
            baseReq,
            transcriptPathOverride: transcriptURL.path,
            claudeProjectsRoot: projectsRoot
        )
        let first = try XCTUnwrap(rawFirst)
        XCTAssertFalse(first.isApproximate)
        XCTAssertEqual(first.estimatedTokens, 148_000)
        XCTAssertEqual(first.level, .elevated)
        let parsesAfterFirst = await tracker.rexParseCount(for: "rex:block:1")
        XCTAssertEqual(parsesAfterFirst, 1)

        // Append < 20 KB (tiny update to 165k tokens) while turn is NOT completed -> 20 KB gate skips re-parse.
        let fh = try FileHandle(forWritingTo: transcriptURL)
        defer { try? fh.close() }
        try fh.seekToEnd()
        try fh.write(contentsOf: Data(assistantLine(input: 15_000, cacheRead: 140_000, cacheCreate: 10_000).utf8))

        let rawGated = await tracker.measureRex(
            baseReq,
            transcriptPathOverride: transcriptURL.path,
            claudeProjectsRoot: projectsRoot
        )
        let gated = try XCTUnwrap(rawGated)
        XCTAssertEqual(gated.estimatedTokens, 148_000, "Growth < 20 KB mid-turn must reuse cached measurement")
        let parsesAfterGated = await tracker.rexParseCount(for: "rex:block:1")
        XCTAssertEqual(parsesAfterGated, 1)

        // Now turn completes (still < 20 KB growth) -> MUST refresh immediately!
        var completedReq = baseReq
        completedReq.turnCompleted = true
        let rawRefreshed = await tracker.measureRex(
            completedReq,
            transcriptPathOverride: transcriptURL.path,
            claudeProjectsRoot: projectsRoot
        )
        let refreshed = try XCTUnwrap(rawRefreshed)
        XCTAssertEqual(refreshed.estimatedTokens, 165_000)
        XCTAssertEqual(refreshed.level, .high)
        XCTAssertFalse(refreshed.isApproximate)
        let parsesAfterCompletion = await tracker.rexParseCount(for: "rex:block:1")
        XCTAssertEqual(parsesAfterCompletion, 2)

        // Append >= 20 KB while turn is running -> 20 KB delta gate triggers refresh even without turn completion.
        try fh.write(contentsOf: Data(assistantLine(input: 20_000, cacheRead: 145_000, cacheCreate: 10_000, pad: 22_000).utf8))
        let rawAfterDelta = await tracker.measureRex(
            baseReq,
            transcriptPathOverride: transcriptURL.path,
            claudeProjectsRoot: projectsRoot
        )
        let afterDelta = try XCTUnwrap(rawAfterDelta)
        XCTAssertEqual(afterDelta.estimatedTokens, 175_000)
        let parsesAfterDelta = await tracker.rexParseCount(for: "rex:block:1")
        XCTAssertEqual(parsesAfterDelta, 3)

        // Cross-project escape path MUST be rejected by confined FD opener.
        let otherDir = projectsRoot.appendingPathComponent("other-project", isDirectory: true)
        try FileManager.default.createDirectory(at: otherDir, withIntermediateDirectories: true)
        let escapedURL = otherDir.appendingPathComponent("secret.jsonl")
        try assistantLine(input: 190_000, cacheRead: 0, cacheCreate: 0).write(to: escapedURL, atomically: true, encoding: .utf8)
        let escaped = await tracker.measureRex(
            ContextPressureRequest(threadID: "rex:escaped", runtime: .rex, rex: rexRef, workspaceRoot: workspaceDir.path),
            transcriptPathOverride: escapedURL.path,
            claudeProjectsRoot: projectsRoot
        )
        XCTAssertNil(escaped, "Transcript outside confined project subdir must be rejected")
    }

    func testCodexAndAgyFallbackPostResetByteEstimation() async throws {
        let lines = [
            String(repeating: "old ", count: 100_000),
            "/compact",
            String(repeating: "new ", count: 10_000), // 40,000 bytes -> ~10,000 tokens
            #"{"type":"compaction","status":"failed","error":"boom"}"#,
        ]
        let rexRef = RexAgentRef(
            agentID: "cb_20000000000000000000000000000002",
            sessionID: "session:2",
            windowID: "window:2",
            blockID: "block:2",
            cli: .codex,
            model: "gpt-5.4",
            worktreeKind: .none
        )
        let tracker = ContextPressureTracker()
        let req = ContextPressureRequest(
            threadID: "rex:block:2",
            runtime: .rex,
            modelSlug: "gpt-5.4",
            rex: rexRef,
            workspaceRoot: tempDir.path,
            fallbackLines: lines
        )
        let rawHealth = await tracker.measureRex(req)
        let health = try XCTUnwrap(rawHealth)
        XCTAssertTrue(health.isApproximate)
        XCTAssertEqual(health.limitTokens, 200_000)
        XCTAssertGreaterThan(health.estimatedTokens, 9_500)
        XCTAssertLessThan(health.estimatedTokens, 11_000)
    }

    // MARK: - 4. Session-bound digest freshness (never Mission.updatedAt!)

    func testSessionBoundDigestProvenanceIgnoresMissionUpdatedAtAndEnforcesFreshness() async throws {
        let store = makeStore()
        let agents = AgentMonitor(store: store)
        agents.now = { self.t0 }

        var board = Board(name: "Core", columns: Board.projectColumns())
        board.t3 = T3Link(projectID: "proj-1", projectTitle: "core", workspaceRoot: tempDir.path)
        board.mate = MateLink(threadID: "live-mate-2", startedAt: t0.addingTimeInterval(-3600),
                              instructionsVersion: MateUpdates.currentVersion)
        var mission = Mission(title: "Track 3", goal: "Ship S8")
        mission.phase = .build
        mission.updatedAt = t0 // Proof arrival bumps Mission.updatedAt right now!
        board.missions = [mission]
        store.syncMutate { $0.boards = [board] }

        let digestsDir = tempDir.appendingPathComponent("digests", isDirectory: true)
        try FileManager.default.createDirectory(at: digestsDir, withIntermediateDirectories: true)

        // 1. Fresh Mission.updatedAt alone MUST NOT satisfy digest check.
        let statusMissing = SessionRecycler.checkDigest(
            board: store.board(board.id)!,
            role: .mate,
            liveLink: board.mate!,
            store: store,
            now: t0,
            digestsDirectory: digestsDir
        )
        XCTAssertEqual(statusMissing, .missing)

        // 2. Digest written by an OLD session (within 2h) MUST fail with .wrongSession and trigger prompt.
        let fileURL = SessionRecycler.digestFileURL(for: board.id, directory: digestsDir)
        try validDigestMarkdown(sessionID: "old-mate-1").write(to: fileURL, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.modificationDate: t0.addingTimeInterval(-300)], ofItemAtPath: fileURL.path)

        var promptsSent: [(String, String)] = []
        var launchedCount = 0
        let deps = SessionRecycler.Dependencies(
            digestsDirectory: digestsDir,
            now: { self.t0 },
            sendPrompt: { link, msg in promptsSent.append((link.threadID, msg)) },
            launchT3: { _, _, _, _ in launchedCount += 1; return ("unexpected", nil) },
            launchRex: { _, _, _, _ in launchedCount += 1; return MateLink(threadID: "unexpected") },
            settleT3: { _ in },
            revokeRex: { _ in },
            beforeSettleVerify: nil
        )

        let wrongSessionOutcome = try await SessionRecycler.recycle(
            boardID: board.id, role: .mate, store: store, agents: agents, dependencies: deps
        )
        if case .waitingForFreshDigest(let reason, _) = wrongSessionOutcome {
            if case .wrongSession(let expected, let found, _) = reason {
                XCTAssertEqual(expected, "live-mate-2")
                XCTAssertEqual(found, "old-mate-1")
            } else {
                XCTFail("Expected .wrongSession, got \(reason)")
            }
        } else {
            XCTFail("Expected .waitingForFreshDigest, got \(wrongSessionOutcome)")
        }
        XCTAssertEqual(promptsSent.count, 1)
        XCTAssertEqual(promptsSent[0].0, "live-mate-2")
        XCTAssertEqual(launchedCount, 0, "Must never launch replacement when digest is from wrong session")

        // 3. Digest from live session older than 2h MUST fail with .stale.
        try validDigestMarkdown(sessionID: "live-mate-2").write(to: fileURL, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.modificationDate: t0.addingTimeInterval(-(2 * 3600 + 60))], ofItemAtPath: fileURL.path)
        let staleStatus = SessionRecycler.checkDigest(
            board: store.board(board.id)!, role: .mate, liveLink: board.mate!, store: store, now: t0, digestsDirectory: digestsDir
        )
        if case .stale = staleStatus {} else { XCTFail("Expected .stale, got \(staleStatus)") }

        // 4. Fresh digest from live session missing Blockers MUST fail with .incomplete([.blockers]).
        let incomplete = """
            Session: live-mate-2
            ## Goal
            Ship S8
            ## Current state
            In progress
            ## Open items
            - Tests
            ## Next action
            Run suite
            """
        try incomplete.write(to: fileURL, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.modificationDate: t0.addingTimeInterval(-120)], ofItemAtPath: fileURL.path)
        let incompleteStatus = SessionRecycler.checkDigest(
            board: store.board(board.id)!, role: .mate, liveLink: board.mate!, store: store, now: t0, digestsDirectory: digestsDir
        )
        if case .incomplete(_, let missing) = incompleteStatus {
            XCTAssertEqual(missing, [.blockers])
        } else {
            XCTFail("Expected .incomplete([.blockers]), got \(incompleteStatus)")
        }

        // 5. Complete fresh digest from live session MUST pass.
        try validDigestMarkdown(sessionID: "live-mate-2").write(to: fileURL, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.modificationDate: t0.addingTimeInterval(-120)], ofItemAtPath: fileURL.path)
        let freshStatus = SessionRecycler.checkDigest(
            board: store.board(board.id)!, role: .mate, liveLink: board.mate!, store: store, now: t0, digestsDirectory: digestsDir
        )
        XCTAssertTrue(freshStatus.isFresh)
    }

    // MARK: - 5. Atomic cutover: instructionsVersion, outbox, PRWatches, awaitingReply, verified settle

    func testAtomicCutoverPreservesInstructionsVersionAndMigratesOutboxPRWatchesAndAwaitingReply() async throws {
        let store = makeStore()
        let agents = AgentMonitor(store: store)
        agents.now = { self.t0 }
        agents.canSettle = { true }

        var board = Board(name: "Trailhead", columns: Board.projectColumns())
        board.t3 = T3Link(projectID: "proj-trail", projectTitle: "trailhead", workspaceRoot: tempDir.path)
        board.mate = MateLink(
            threadID: "old-mate",
            link: "t3://thread/old-mate",
            startedAt: t0.addingTimeInterval(-7200),
            instructionsVersion: MateUpdates.currentVersion
        )
        board.minion = MateLink(threadID: "board-minion", startedAt: t0.addingTimeInterval(-7200),
                                instructionsVersion: MateUpdates.currentVersion)
        board.watchedPRs = [
            PRWatch(url: "https://github.com/acme/trailhead/pull/42", number: 42,
                    threadID: "old-mate", since: t0.addingTimeInterval(-1800), why: "tell user when green"),
            PRWatch(url: "https://github.com/acme/trailhead/pull/99", number: 99,
                    threadID: "board-minion", since: t0.addingTimeInterval(-1800), why: "minion watch"),
        ]
        var mission = Mission(title: "Offline Sync", goal: "Work offline")
        mission.phase = .build
        mission.decisions = [MissionDecision(number: 1, question: "Conflict policy?", answer: "Keep conflict copy")]
        mission.notes = "Stage 1 merged; Stage 2 running."
        board.missions = [mission]

        let colID = board.columns[0].id
        let agentCard = Card(
            boardID: board.id,
            columnID: colID,
            title: "Build tile cache",
            agent: CardAgent(threadID: "card-agent-1", status: .running)
        )
        store.syncMutate { data in
            data.boards = [board]
            data.cards = [agentCard]
        }

        // Seed outbox pending + dead-letter batches and awaitingReply on old-mate.
        agents.queueForMate("old-mate", "TRL-10: PR #42 ready")
        agents.seedDeadLetter(threadID: "old-mate", lines: ["TRL-11: agent finished"], error: "timeout", failedAt: t0.addingTimeInterval(-60))
        agents.noteAsked(cardID: agentCard.id, by: "old-mate")
        XCTAssertEqual(agents.awaitingReply["card-agent-1"]?.asker, "old-mate")

        // Seed fresh session-bound digest canvas for old-mate.
        let canvas = try store.publishCanvas(
            boardID: board.id,
            id: "handoff-c1",
            title: "Handoff",
            html: "<h3>Goal</h3><p>Ship offline</p><h3>Current state</h3><p>Stage 2</p><h3>Open items</h3><p>PR #42</p><h3>Next action</h3><p>Merge #42</p><h3>Blockers</h3><p>None</p>",
            queries: nil
        )
        store.setHandoffDigest(
            HandoffDigestProvenance(sessionID: "old-mate", writtenAt: t0.addingTimeInterval(-600), pathOrCanvasID: "canvas:\(canvas.id)"),
            for: board.id,
            role: .mate
        )

        var events: [String] = []
        var capturedPrompt = ""
        let deps = SessionRecycler.Dependencies(
            digestsDirectory: tempDir.appendingPathComponent("digests", isDirectory: true),
            now: { self.t0 },
            sendPrompt: { _, _ in XCTFail("Digest is fresh; should not send prompt") },
            launchT3: { _, _, prompt, _ in
                capturedPrompt = prompt
                events.append("launch")
                // Split launch from installation: old-mate MUST still be installed and unsettled while launching!
                XCTAssertEqual(store.board(board.id)?.mate?.threadID, "old-mate")
                return (id: "new-mate", link: "t3://thread/new-mate")
            },
            launchRex: { _, _, _, _ in fatalError("Not a Rex board") },
            settleT3: { tid in
                events.append("settle:\(tid)")
                // By the time settle runs, cutover MUST already be complete!
                XCTAssertEqual(store.board(board.id)?.mate?.threadID, "new-mate")
                XCTAssertEqual(store.board(board.id)?.mate?.instructionsVersion, MateUpdates.currentVersion)
            },
            revokeRex: { _ in },
            beforeSettleVerify: nil
        )

        let outcome = try await SessionRecycler.recycle(
            boardID: board.id, role: .mate, store: store, agents: agents, dependencies: deps
        )

        guard case .recycled(let oldID, let newID, let settled, _) = outcome else {
            return XCTFail("Expected .recycled, got \(outcome)")
        }
        XCTAssertEqual(oldID, "old-mate")
        XCTAssertEqual(newID, "new-mate")
        XCTAssertTrue(settled)
        XCTAssertEqual(events, ["launch", "settle:old-mate"])

        // Prompt includes handoff instruction + mission decisions/notes.
        XCTAssertTrue(capturedPrompt.contains("Read and continue from the handoff digest/canvas"))
        XCTAssertTrue(capturedPrompt.contains("Keep conflict copy"))
        XCTAssertTrue(capturedPrompt.contains("Stage 1 merged; Stage 2 running."))

        // instructionsVersion explicitly preserved (never dropped to nil by keepingVersion).
        let updatedBoard = try XCTUnwrap(store.board(board.id))
        XCTAssertEqual(updatedBoard.mate?.threadID, "new-mate")
        XCTAssertEqual(updatedBoard.mate?.instructionsVersion, MateUpdates.currentVersion)

        // PRWatches re-keyed to new-mate (and minion's watch untouched).
        XCTAssertEqual(updatedBoard.prWatches.first(where: { $0.number == 42 })?.threadID, "new-mate")
        XCTAssertEqual(updatedBoard.prWatches.first(where: { $0.number == 99 })?.threadID, "board-minion")

        // Outbox moved from old-mate -> new-mate (pending & deadLetters).
        let snap = agents.outboxSnapshot
        XCTAssertNil(snap.pending["old-mate"])
        XCTAssertEqual(snap.pending["new-mate"]?.lines, ["TRL-10: PR #42 ready"])
        XCTAssertEqual(snap.deadLetters.map(\.threadID), ["new-mate"])

        // awaitingReply re-keyed from old-mate -> new-mate.
        XCTAssertEqual(agents.awaitingReply["card-agent-1"]?.asker, "new-mate")
    }

    // MARK: - 6. Rex split launch & verified-current guard before revoke/settle

    func testRexSplitLaunchAndSkipSettleWhenReplacementNoLongerCurrent() async throws {
        let store = makeStore()
        let agents = AgentMonitor(store: store)
        agents.now = { self.t0 }

        let oldRex = RexAgentRef(
            agentID: "cb_aaaa0000000000000000000000000001",
            sessionID: "session:1",
            windowID: "window:1",
            blockID: "block:old",
            cli: .claude,
            model: "claude-opus-4-6",
            worktreeKind: .none
        )
        let newRex = RexAgentRef(
            agentID: "cb_bbbb0000000000000000000000000002",
            sessionID: "session:1",
            windowID: "window:2",
            blockID: "block:new",
            cli: .claude,
            model: "claude-opus-4-6",
            worktreeKind: .none
        )
        var board = Board(name: "RexBoard", columns: Board.projectColumns())
        board.rex = RexWorkspaceLink(repoPath: tempDir.path, repoTitle: "rex-repo")
        board.mate = MateLink(threadID: "rex:block:old", startedAt: t0.addingTimeInterval(-3600),
                              instructionsVersion: MateUpdates.currentVersion, runtime: .rex, rex: oldRex)
        store.syncMutate { $0.boards = [board] }

        let digestsDir = tempDir.appendingPathComponent("digests", isDirectory: true)
        try FileManager.default.createDirectory(at: digestsDir, withIntermediateDirectories: true)
        let digestURL = SessionRecycler.digestFileURL(for: board.id, directory: digestsDir)
        try validDigestMarkdown(sessionID: "rex:block:old").write(to: digestURL, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.modificationDate: t0.addingTimeInterval(-60)], ofItemAtPath: digestURL.path)

        var revokedIDs: [String] = []
        let deps = SessionRecycler.Dependencies(
            digestsDirectory: digestsDir,
            now: { self.t0 },
            sendPrompt: { _, _ in },
            launchT3: { _, _, _, _ in fatalError("Rex board") },
            launchRex: { _, _, _, _ in
                XCTAssertTrue(revokedIDs.isEmpty, "Old Rex coordinator must NOT be revoked during replacement launch")
                return MateLink(threadID: "rex:block:new", startedAt: self.t0,
                                instructionsVersion: MateUpdates.currentVersion, runtime: .rex, rex: newRex)
            },
            settleT3: { _ in },
            revokeRex: { link in revokedIDs.append(link.threadID) },
            beforeSettleVerify: {
                // Simulate concurrent user thread switch after cutover and before settle check.
                store.setMate(MateLink(threadID: "rex:block:manual", startedAt: self.t0,
                                       instructionsVersion: MateUpdates.currentVersion, runtime: .rex),
                              for: board.id)
            }
        )

        let outcome = try await SessionRecycler.recycle(
            boardID: board.id, role: .mate, store: store, agents: agents, dependencies: deps
        )
        guard case .recycled(_, let newID, let settled, _) = outcome else {
            return XCTFail("Expected .recycled, got \(outcome)")
        }
        XCTAssertEqual(newID, "rex:block:new")
        XCTAssertFalse(settled, "Must NOT revoke/settle old coordinator when replacement is no longer current")
        XCTAssertTrue(revokedIDs.isEmpty)
    }

    // MARK: - 7. MateDebug includes context health & handoff digest provenance

    func testMateDebugReportIncludesContextHealthAndDigestProvenance() {
        var board = Board(name: "DebugBoard", columns: Board.projectColumns())
        board.mate = MateLink(threadID: "mate-dbg", instructionsVersion: MateUpdates.currentVersion)
        board.handoffDigest = HandoffDigestProvenance(
            sessionID: "mate-dbg",
            writtenAt: t0.addingTimeInterval(-600),
            pathOrCanvasID: "canvas:handoff-1"
        )
        let health = ContextHealth(estimatedTokens: 172_000, limitTokens: 200_000, isApproximate: false)
        let report = MateDebug.report(
            board: board,
            chatItems: [],
            context: .init(
                now: t0,
                t3Reachable: true,
                canMessage: true,
                contextHealth: ["mate-dbg": health]
            )
        )
        XCTAssertTrue(report.contains("context health: captain 86% high (172k / 200k, exact)"))
        XCTAssertTrue(report.contains("handoff digest (captain): session mate-dbg"))
        XCTAssertTrue(report.contains("canvas:handoff-1"))
    }

    // MARK: - 8. MCP notes & canvas record provenance; stage_proof does NOT

    func testMCPNotesRecordsSessionBoundProvenanceWhileStageProofDoesNot() async throws {
        let store = makeStore()
        let agents = AgentMonitor(store: store)
        agents.now = { self.t0 }

        var board = Board(name: "MCPBoard", columns: Board.projectColumns())
        board.t3 = T3Link(projectID: "proj-mcp", projectTitle: "mcp", workspaceRoot: tempDir.path)
        board.mate = MateLink(threadID: "live-mate-mcp", startedAt: t0.addingTimeInterval(-1800),
                              instructionsVersion: MateUpdates.currentVersion)
        var mission = Mission(title: "M1", goal: "Goal 1")
        mission.phase = .build
        mission.stages = [MissionStage(title: "Stage 1", brief: "Brief 1")]
        board.missions = [mission]
        store.syncMutate { $0.boards = [board] }

        let router = ToolRouter(store: store, linear: nil, agents: agents)
        let ctx = ToolContext(t3ThreadID: "live-mate-mcp")

        // Recording stage proof bumps Mission.updatedAt but MUST NOT create handoffDigest provenance!
        let proofRes = await router.call(
            name: "clawban_stage_proof",
            arguments: ["board": board.id.uuidString, "mission": mission.id.uuidString, "stage": "S1", "proof": "Verified in running app"],
            context: ctx
        )
        XCTAssertFalse(proofRes.isError, proofRes.text)
        XCTAssertNil(store.board(board.id)?.handoffDigest, "stage_proof must NOT forge handoff digest provenance")

        // Updating mission notes from the live coordinator session records explicit session-bound provenance.
        let notesRes = await router.call(
            name: "clawban_update_mission",
            arguments: [
                "board": board.id.uuidString,
                "mission": mission.id.uuidString,
                "notes": validDigestMarkdown(sessionID: "live-mate-mcp"),
            ],
            context: ctx
        )
        XCTAssertFalse(notesRes.isError, notesRes.text)
        let prov = try XCTUnwrap(store.board(board.id)?.handoffDigest)
        XCTAssertEqual(prov.sessionID, "live-mate-mcp")
        XCTAssertEqual(prov.pathOrCanvasID, "mission-notes:\(mission.id.uuidString)")
        let status = SessionRecycler.checkDigest(
            board: store.board(board.id)!,
            role: .mate,
            liveLink: board.mate!,
            store: store,
            now: t0,
            digestsDirectory: tempDir.appendingPathComponent("empty-digests", isDirectory: true)
        )
        XCTAssertTrue(status.isFresh)
    }
}
