import AppKit
import SwiftUI

/// Staged boards for `-demo` runs: every card state the board can show.
@MainActor
enum DemoData {
    static let mateThreadID = "demo-mate"

    static func load(into store: AppStore) {
        var project = Board(name: "Trailhead", symbol: "leaf", columns: Board.projectColumns())
        project.t3 = T3Link(projectID: "demo", projectTitle: "trailhead", workspaceRoot: "~/code/trailhead", baseBranch: "main")
        let col = Dictionary(uniqueKeysWithValues: project.columns.map { ($0.role, $0.id) })

        func card(_ title: String, _ role: ColumnRole, id: Int, priority: Priority = .none, labels: [String] = [],
                  notes: String = "", due: Int? = nil, agent: CardAgent? = nil) -> Card {
            Card(boardID: project.id, columnID: col[role]!, title: title, notes: notes, priority: priority,
                 dueDate: due.map { Calendar.current.date(byAdding: .day, value: $0, to: .now)! }, labels: labels,
                 sortOrder: Double(id),
                 linear: CardLinear(issueID: "demo-\(id)", identifier: "TRL-\(id)", url: "https://linear.app/demo/issue/TRL-\(id)"),
                 agent: agent)
        }
        func agent(_ status: AgentStatus, ago: TimeInterval, pending: Int = 0, prs: [PullRequestRef] = []) -> CardAgent {
            CardAgent(threadID: UUID().uuidString, link: nil, status: status, pendingRequestCount: pending,
                      branch: "clawban/trl", pullRequests: prs, startedAt: .now.addingTimeInterval(-ago),
                      updatedAt: .now.addingTimeInterval(-ago / 3), launchedByClawban: true)
        }
        let pr = { (n: Int, s: String) in PullRequestRef(number: n, url: "https://github.com/demo/trailhead/pull/\(n)", state: s) }

        let trl15LoopInboxID = "ib-loop15"
        var trl15Agent = agent(.completed, ago: 2400, prs: [pr(36, "open"), pr(35, "open"), pr(34, "open"), pr(32, "merged")])
        trl15Agent.loopState = CardLoopState(
            kind: .ciLoop,
            bounceCount: 3,
            seenAttemptKeys: [
                "pr:https://github.com/demo/trailhead/pull/34|c01a2b3|pr #34 ci checks failing: search: filter by distance and difficulty",
                "pr:https://github.com/demo/trailhead/pull/34|d04e5f6|pr #34 ci checks failing: search: filter by distance and difficulty",
                "pr:https://github.com/demo/trailhead/pull/34|e07a8b9|pr #34 ci checks failing: search: filter by distance and difficulty",
            ],
            lastFailureSignature: "pr #34 ci checks failing: search: filter by distance and difficulty",
            pausedAt: .now.addingTimeInterval(-420),
            inboxItemID: trl15LoopInboxID,
            summary: "PR #34 failed CI checks across 3 distinct commits (ios-tests)"
        )
        let trl15Card = card("Trail search with filters and saved queries", .review, id: 15, priority: .high,
                             labels: ["feature", "large"], agent: trl15Agent)
        project.inbox = [
            InboxItem(
                id: trl15LoopInboxID,
                kind: .action,
                summary: "Loop paused: TRL-15 — Loop paused · 3x CI",
                detail: "Automated steering and nudges are paused for \(DeepLink.card(trl15Card.id).markdown) after **3** distinct failed CI attempts (`ci_loop`).\n\nLatest failure: PR #34 failed CI checks across 3 distinct commits (ios-tests)\n\nOpen the card to fix the blocker and click **Reset Loop & Resume** (or send with `reset_loop: true`).",
                cardID: trl15Card.id,
                createdAt: .now.addingTimeInterval(-420),
                reviewedAt: .now.addingTimeInterval(-420)
            )
        ]

        var chores = Board(name: "Chores", symbol: "house", columns: Board.personalColumns())
        let cc = chores.columns.map(\.id)
        chores.sortOrder = 0
        project.sortOrder = 1

        store.syncMutate { data in
            data.boards = [chores, project]
            data.cards = [
                card("Share a trip by read-only link", .backlog, id: 11, priority: .medium, labels: ["feature"]),
                card("Offline mode for saved trails", .backlog, id: 12, priority: .low, labels: ["feature", "large"]),
                card("Write the setup guide", .backlog, id: 13, labels: ["docs"]),
                card("Trip planner: dates, group and route", .todo, id: 9, priority: .high, labels: ["feature"],
                     notes: "Let people plan a trip with dates, a group and a route.", due: 3),
                card("Packing checklist per trip", .todo, id: 10, priority: .medium, labels: ["feature"]),
                card("Weather forecast for the trip dates", .inProgress, id: 7, priority: .medium, labels: ["feature"],
                     agent: agent(.running, ago: 74)),
                card("Ask before deleting a trip", .inProgress, id: 14, labels: ["feature", "small"],
                     agent: { () -> CardAgent in
                         // `DemoRequests` stages an approval, a question and a secret on it.
                         var a = agent(.waiting, ago: 300, pending: 1, prs: [pr(37, "open"), pr(38, "open")])
                         a.waitingRequest = "MAPBOX_TOKEN (read-only)"
                         a.waitingKind = .secret
                         return a
                     }()),
                card("Show trail difficulty badges", .inProgress, id: 16, labels: ["feature", "small"],
                     agent: { () -> CardAgent in
                         // Its turn ended and T3 holds it "waiting" on a PR watch: idle, nothing for the user.
                         var a = agent(.waiting, ago: 600, prs: [pr(39, "open")])
                         a.backgroundWork = "Watching PR #39"
                         a.lastMessage = "All checks passed on #39. It's waiting for review; I'm still watching the PR."
                         return a
                     }()),
                card("Trail page with an elevation chart", .review, id: 4, priority: .medium, labels: ["feature"],
                     agent: agent(.completed, ago: 900, prs: [pr(31, "open")])),
                trl15Card,
                card("Save trails to a wishlist", .review, id: 8, labels: ["feature"], due: -1,
                     agent: agent(.failed, ago: 1200)),
                card("Fix map tiles flickering on zoom", .done, id: 6, priority: .urgent, labels: ["bug"],
                     agent: agent(.completed, ago: 3600, prs: [pr(27, "merged")])),
                card("Sign in with email links", .done, id: 5, labels: ["feature"],
                     agent: agent(.completed, ago: 5400, prs: [pr(25, "merged")])),
                Card(boardID: chores.id, columnID: cc[0], title: "Take out recycling", sortOrder: 0),
                Card(boardID: chores.id, columnID: cc[0], title: "Renew car registration", priority: .high,
                     dueDate: Calendar.current.date(byAdding: .day, value: 2, to: .now), sortOrder: 1),
                Card(boardID: chores.id, columnID: cc[1], title: "Fix the leaky kitchen tap", notes: "Washer size?", sortOrder: 0),
                Card(boardID: chores.id, columnID: cc[2], title: "Book dentist", sortOrder: 0),
            ]
        }
        let args = ProcessInfo.processInfo.arguments
        if args.contains("-demo-missions-linear") {
            // A Linear board with a project, so the mission header shows Sync to Linear. Demo runs never reach Linear.
            store.syncMutate { data in
                guard let i = data.boards.firstIndex(where: { $0.id == project.id }) else { return }
                data.boards[i].linear = LinearLink(teamID: "demo-team", teamKey: "TRL", teamName: "Trailhead",
                                                   projectID: "demo-project", projectName: "Trailhead v2")
            }
        }
        if args.contains("-demo-missions") || args.contains("-demo-missions-linear") {
            addMissions(to: store, boardID: project.id)
        }
        if args.contains("-demo-chat") {
            // The captain panel on a staged board chat, without missions. Add `-demo-full` for the Shipping Yard.
            store.setMate(MateLink(threadID: mateThreadID), for: project.id)
            store.updateMatePanel(for: project.id) {
                $0.isOpen = true
                $0.tab = args.contains("-demo-inbox") ? .inbox : .chat
                $0.fullView = args.contains("-demo-full")
            }
        }
        if args.contains("-demo-obligations") { addObligations(to: store, boardID: project.id) }
        store.selectedBoardID = project.id
        if let i = args.firstIndex(of: "-demo-chat-agent"), args.indices.contains(i + 1),
           let id = store.data.cards.first(where: { $0.linear?.identifier == args[i + 1] })?.id {
            // `-demo -demo-chat -demo-chat-agent TRL-14`: the panel on that card's agent chat.
            store.openAgentChat(cardID: id)
        }
        if ClawbanApp.isDemoBig { addBigBoards(to: store) }
    }

    static let minionThreadID = "demo-minion"

    /// `-demo -demo-chat -demo-obligations`: Trailhead gets a minion (so its inbox runs captain triage) and an inbox
    /// decision the captain got 25 minutes ago and never triaged. `seedObligations` adds the dead-lettered send. Both
    /// show in the obligations pill; neither notifies, since the captain never reviewed the item.
    static func addObligations(to store: AppStore, boardID: UUID) {
        if store.board(boardID)?.mate == nil { store.setMate(MateLink(threadID: mateThreadID), for: boardID) }
        store.syncMutate { data in
            guard let i = data.boards.firstIndex(where: { $0.id == boardID }) else { return }
            data.boards[i].minion = MateLink(threadID: minionThreadID)
            data.boards[i].inbox = (data.boards[i].inbox ?? []) + [InboxItem(
                id: "ib-stall1", kind: .decision,
                summary: "Ship offline maps behind a flag, or wait for the tile cache?",
                detail: "The tile cache lands next week. A flag ships today but doubles the QA pass.",
                options: [.init(label: "Flag it now"), .init(label: "Wait for the cache")], pick: 0,
                createdAt: .now.addingTimeInterval(-26 * 60), digestedAt: .now.addingTimeInterval(-25 * 60))]
        }
    }

    /// The other half of `-demo-obligations`: two PR events for the minion that failed every send, and sends that
    /// work from now on, so Retry outbox clears them. Demo runs never reach T3.
    @MainActor
    static func seedObligations(into agents: AgentMonitor) {
        agents.sendToThread = { _, _ in try await Task.sleep(for: .milliseconds(600)) }
        agents.outboxT3Gate = { true }
        agents.seedDeadLetter(
            threadID: minionThreadID,
            lines: ["TRL-15 \"Trail search with filters and saved queries\": PR #36 merged.",
                    "TRL-8 \"Save trails to a wishlist\": the agent failed."],
            error: "T3 isn't reachable (connection refused)", failedAt: .now.addingTimeInterval(-9 * 60))
    }

    /// Seeds elevated context pressure and session-bound handoff digest provenance on the Trailhead demo captain
    /// so `-demo -demo-chat -demo-full` showcases the amber/red context pill and **Recycle with Digest** popover.
    @MainActor
    static func seedContextPressure(into agents: AgentMonitor, store: AppStore) {
        let args = ProcessInfo.processInfo.arguments
        guard let board = store.data.boards.first(where: { $0.name == "Trailhead" }) else { return }
        let threadID = board.mate?.threadID ?? mateThreadID

        if args.contains("-demo-context-high") {
            agents.seedContextHealth(
                ContextHealth(estimatedTokens: 172_000, limitTokens: 200_000, isApproximate: false),
                for: threadID
            )
        } else {
            agents.seedContextHealth(
                ContextHealth(estimatedTokens: 148_000, limitTokens: 200_000, isApproximate: true),
                for: threadID
            )
        }

        let digestCanvasID = "demo-board-handoff"
        _ = try? store.publishCanvas(
            boardID: board.id,
            id: digestCanvasID,
            title: "Trailhead — Handoff Digest",
            html: """
                <div style="padding:18px;font-family:-apple-system,sans-serif;">
                  <h2>Trailhead Board Handoff</h2>
                  <h3>Goal</h3>
                  <p>Ship offline trail sync, trip planner, and trail search filters without regressing map rendering.</p>
                  <h3>Current state</h3>
                  <p>PR #31 (elevation chart) is in review, TRL-14 awaits a Mapbox read-only token, and TRL-15 hit a 3x CI loop on PR #34.</p>
                  <h3>Open items</h3>
                  <ul><li>Review TRL-4 elevation chart PR #31</li><li>Unblock TRL-15 ios-tests CI failure on PR #34</li><li>Finish weather forecast agent on TRL-7</li></ul>
                  <h3>Next action</h3>
                  <p>Collect the Mapbox token answer on TRL-14 and reset TRL-15 after fixing the flaky ios-tests fixture.</p>
                  <h3>Blockers</h3>
                  <p>TRL-14 waiting on user secret; TRL-15 paused by CI circuit breaker until human intervention.</p>
                </div>
                """,
            queries: nil,
            summary: "Current session handoff digest for Trailhead",
            favorite: true
        )

        let writtenAt: Date = args.contains("-demo-context-stale")
            ? .now.addingTimeInterval(-(3 * 3600 + 15 * 60))
            : .now.addingTimeInterval(-14 * 60)
        let sessionID = args.contains("-demo-context-wrong-session") ? "demo-mate-previous" : threadID
        store.setHandoffDigest(
            HandoffDigestProvenance(sessionID: sessionID, writtenAt: writtenAt, pathOrCanvasID: "canvas:\(digestCanvasID)"),
            for: board.id,
            role: .mate
        )
    }

    /// Demo-safe dependencies for **Recycle with Digest** so clicking it in `-demo` mode exercises the full
    /// digest gate and atomic cutover without touching a live T3 or Rex server.
    @MainActor
    static func demoRecycleDependencies(store: AppStore, agents: AgentMonitor) -> SessionRecycler.Dependencies {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-demo-digests", isDirectory: true)
        return SessionRecycler.Dependencies(
            digestsDirectory: dir,
            now: { agents.now() },
            sendPrompt: { _, _ in
                try? await Task.sleep(for: .milliseconds(200))
            },
            launchT3: { _, _, _, _ in
                try? await Task.sleep(for: .milliseconds(250))
                let nextID = "demo-mate-recycled-\(Int(Date.now.timeIntervalSince1970) % 1000)"
                return (id: nextID, link: nil)
            },
            launchRex: { _, _, _, _ in
                try? await Task.sleep(for: .milliseconds(250))
                let nextID = "rex:demo-recycled-\(Int(Date.now.timeIntervalSince1970) % 1000)"
                return MateLink(threadID: nextID, startedAt: .now, instructionsVersion: MateUpdates.currentVersion, runtime: .rex)
            },
            settleT3: { _ in },
            revokeRex: { _ in },
            beforeSettleVerify: nil
        )
    }

    /// Standalone `-demo-rex` fixture showcasing every Rex card state (running, waiting, multi-pane, missing,
    /// failed, PR open, PR merged), plus a Rex captain, minion, and inbox item — without touching live Rex/store.
    static func loadRex(into store: AppStore) {
        var rexBoard = Board(name: "Rex Workspace", symbol: "terminal", columns: Board.projectColumns())
        rexBoard.rex = RexWorkspaceLink(
            repoPath: "~/code/demo-rex-repo",
            repoTitle: "demo-rex-repo",
            baseBranch: "main",
            autoMoveCards: true,
            moveToReviewOnFinish: nil,
            projectFolder: nil,
            useClove: true,
            approveCloveSteps: nil,
            autoRemoveCleanWorktree: nil,
            sessionName: "clawban-rex-workspace",
            models: BoardRexModels(
                mate: RexCLIChoice(cli: .claude, model: "claude-opus-4-6"),
                minion: RexCLIChoice(cli: .codex, model: "gpt-5.4"),
                agent: RexCLIChoice(cli: .claude, model: "claude-sonnet-4-5")
            )
        )
        rexBoard.mate = MateLink(
            threadID: "rex:block:1000",
            link: nil,
            startedAt: .now.addingTimeInterval(-3600),
            runtime: .rex,
            rex: RexAgentRef(
                agentID: "cb_10000000000000000000000000000001",
                sessionID: "session:de00",
                windowID: "window:1000",
                blockID: "block:1000",
                cli: .claude,
                model: "claude-opus-4-6",
                worktreeKind: .none
            )
        )
        rexBoard.minion = MateLink(
            threadID: "rex:block:1001",
            link: nil,
            startedAt: .now.addingTimeInterval(-3500),
            runtime: .rex,
            rex: RexAgentRef(
                agentID: "cb_10000000000000000000000000000002",
                sessionID: "session:de00",
                windowID: "window:1001",
                blockID: "block:1001",
                cli: .codex,
                model: "gpt-5.4",
                worktreeKind: .none
            )
        )
        rexBoard.inbox = [
            InboxItem(
                id: "rex-demo-1",
                kind: .decision,
                summary: "Run Clove setup hooks for demo-rex-repo?",
                detail: "New Clove clones are currently running with `--no-setup`. Approve repo hooks in Board Settings if you trust `clove.toml`.",
                options: [InboxItem.Option(label: "Keep --no-setup"), InboxItem.Option(label: "Approve repo hooks")],
                pick: 0,
                digestedAt: .now.addingTimeInterval(-120),
                reviewedAt: .now.addingTimeInterval(-60)
            )
        ]

        let col = Dictionary(uniqueKeysWithValues: rexBoard.columns.map { ($0.role, $0.id) })
        func rexAgent(
            blockHex: String,
            cli: RexCLIProvider,
            model: String?,
            status: AgentStatus,
            ago: TimeInterval,
            pending: Int = 0,
            waitingRequest: String? = nil,
            failure: String? = nil,
            settled: Bool? = nil,
            paneCount: Int = 1,
            worktreeKind: WorktreeKind = .clove,
            prs: [PullRequestRef] = []
        ) -> CardAgent {
            CardAgent(
                threadID: "rex:block:\(blockHex)",
                link: nil,
                status: status,
                pendingRequestCount: pending,
                waitingRequest: waitingRequest,
                branch: "clawban/rex-\(blockHex)",
                worktreePath: "~/code/demo-rex-repo.clove/rex-\(blockHex)",
                pullRequests: prs,
                startedAt: .now.addingTimeInterval(-ago),
                updatedAt: .now.addingTimeInterval(-min(ago / 3, 45)),
                settled: settled,
                failure: failure,
                runtime: .rex,
                rex: RexAgentRef(
                    agentID: "cb_\(String(repeating: "a", count: 32 - blockHex.count))\(blockHex)",
                    sessionID: "session:de00",
                    windowID: "window:\(blockHex)",
                    blockID: "block:\(blockHex)",
                    cli: cli,
                    model: model,
                    worktreeKind: worktreeKind,
                    paneCount: paneCount
                )
            )
        }
        let pr = { (n: Int, s: String) in PullRequestRef(number: n, url: "https://github.com/demo/rex-repo/pull/\(n)", state: s) }

        func rexCard(_ title: String, _ role: ColumnRole, sort: Double, priority: Priority = .none,
                     labels: [String] = [], notes: String = "", agent: CardAgent? = nil) -> Card {
            Card(boardID: rexBoard.id, columnID: col[role]!, title: title, notes: notes,
                 priority: priority, labels: labels, sortOrder: sort, agent: agent)
        }

        var chores = Board(name: "Chores", symbol: "house", columns: Board.personalColumns())
        chores.sortOrder = 0
        rexBoard.sortOrder = 1

        store.syncMutate { data in
            data.boards = [chores, rexBoard]
            data.cards = [
                rexCard("Document Codex /hooks trust flow", .todo, sort: 1, priority: .medium, labels: ["docs"]),
                rexCard("Implement Rex OAuth token refresh", .inProgress, sort: 2, priority: .high, labels: ["rex"],
                        notes: "Keep refresh tokens in 0600 files.",
                        agent: rexAgent(blockHex: "2001", cli: .claude, model: "claude-sonnet-4-5", status: .running, ago: 180)),
                rexCard("Approve database migration script", .inProgress, sort: 3, priority: .urgent, labels: ["codex"],
                        agent: rexAgent(blockHex: "2002", cli: .codex, model: "gpt-5.4", status: .waiting, ago: 420,
                                        pending: 1, waitingRequest: "Approve SQL migration in Rex")),
                rexCard("Investigate flaky worktree benchmark (2 panes)", .inProgress, sort: 4, priority: .medium, labels: ["agy"],
                        agent: rexAgent(blockHex: "2003", cli: .agy, model: "gemini-3.1-pro", status: .running, ago: 600, paneCount: 2)),
                rexCard("Add GraphQL PR batching", .review, sort: 5, priority: .high, labels: ["feature"],
                        agent: rexAgent(blockHex: "2004", cli: .claude, model: "claude-sonnet-4-5", status: .completed, ago: 1200,
                                        prs: [pr(101, "open")])),
                rexCard("Fix stale pane recovery UI", .review, sort: 6, priority: .medium, labels: ["bug"],
                        agent: rexAgent(blockHex: "2005", cli: .codex, model: "gpt-5.4", status: .missing, ago: 1500)),
                rexCard("Lint multi-CLI hook schemas", .review, sort: 7, labels: ["ci"],
                        agent: rexAgent(blockHex: "2006", cli: .claude, model: nil, status: .failed, ago: 1800,
                                        failure: "CLI exited with status 1: hook schema validation failed")),
                rexCard("Ship Clove copy-on-write worktree manager", .done, sort: 8, priority: .high, labels: ["clove"],
                        agent: rexAgent(blockHex: "2007", cli: .claude, model: "claude-sonnet-4-5", status: .completed, ago: 5400,
                                        settled: true, prs: [pr(99, "merged")])),
            ]
        }
        store.selectedBoardID = rexBoard.id
    }

    /// `-demo-missions`: Trailhead gets a captain and three missions (one in planning with a decision waiting, one proposed,
    /// one waiting for approval). `-demo-approve` opens the panel on the one waiting for approval; `-demo-build` adds a
    /// fourth mission in Build (S1 merged with proof taken from its PR, S2 with its PR open and no proof, S3 not started) and opens on it;
    /// `-demo-checks` adds one in Checks (every stage merged, the performance sweep passed, the bug sweep failed) and opens on it.
    /// `-demo-filter` filters the board to the mission it opens on; `-demo-full` opens the Shipping Yard.
    /// `-demo-missions-linear` (implies `-demo-missions` and the Build mission) makes Trailhead a Linear board with a
    /// project and the Build mission synced to a milestone.
    static func addMissions(to store: AppStore, boardID: UUID) {
        store.setMate(MateLink(threadID: mateThreadID), for: boardID)
        var offline = Mission(title: "Offline mode", goal: "Saved trails work offline")
        offline.phase = .planning
        offline.milestone = "Offline mode"
        offline.decisions = [MissionDecision(number: 1, question: "When do edits sync?",
                                             answer: "Edits made offline sync when the device is back online.")]
        offline.agentDefaults = ["Keep up to 50 saved trails offline", "Re-download map tiles over Wi-Fi only"]
        offline.questions = [MissionQuestion(
            question: "Two devices edit the same trail: which edit wins?",
            context: "Today the last write silently overwrites. 3 of 40 test users edit saved trails on both iPhone and iPad. Keeping a conflict copy preserves both notes without building full CRDT merge logic in v1.",
            options: [
                "Ask on conflict: save both copies and prompt the user on next open (Recommended)",
                "Last write wins: newest timestamp overwrites silently with zero conflict UI",
                "Device lock: freeze edits on secondary devices while offline"
            ],
            blocks: "TRL-12"
        )]
        if let canvas = try? store.publishCanvas(
            boardID: boardID, id: "demo-offline-plan", title: "Offline mode — Plan",
            html: """
                <div style="padding:18px;font-family:-apple-system,sans-serif;">
                  <h2 style="margin:0 0 6px;font-size:18px;">Offline mode — Architecture Plan</h2>
                  <p style="margin:0 0 14px;opacity:0.72;font-size:13px;">Saved trails remain readable and editable with zero network, then reconcile cleanly on reconnect.</p>
                  <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:10px;margin-bottom:16px;">
                    <div style="padding:12px;border-radius:10px;border:1px solid rgba(255,255,255,0.12);background:rgba(255,255,255,0.03);">
                      <div style="font-size:20px;font-weight:700;">1 / 2</div>
                      <div style="font-size:11px;opacity:0.65;">Decisions locked</div>
                    </div>
                    <div style="padding:12px;border-radius:10px;border:1px solid rgba(245,158,11,0.45);background:rgba(245,158,11,0.08);">
                      <div style="font-size:20px;font-weight:700;color:#f59e0b;">D2</div>
                      <div style="font-size:11px;opacity:0.75;">Waiting on conflict rule</div>
                    </div>
                    <div style="padding:12px;border-radius:10px;border:1px solid rgba(255,255,255,0.12);background:rgba(255,255,255,0.03);">
                      <div style="font-size:20px;font-weight:700;">2</div>
                      <div style="font-size:11px;opacity:0.65;">Agent defaults</div>
                    </div>
                  </div>
                  <div style="padding:14px;border-radius:10px;border:1px solid rgba(255,255,255,0.12);background:rgba(255,255,255,0.02);">
                    <div style="font-size:10px;letter-spacing:0.06em;opacity:0.55;margin-bottom:10px;font-weight:700;">SYNC PIPELINE</div>
                    <div style="display:flex;align-items:center;gap:8px;font-size:12px;">
                      <div style="flex:1;padding:10px;border-radius:8px;border:1px solid rgba(34,197,94,0.45);background:rgba(34,197,94,0.08);">Local SQLite Cache<div style="font-size:10px;opacity:0.65;">D1: sync on reconnect</div></div>
                      <span style="opacity:0.5;">→</span>
                      <div style="flex:1;padding:10px;border-radius:8px;border:1.5px dashed rgba(245,158,11,0.8);background:rgba(245,158,11,0.10);">Conflict Resolver<div style="font-size:10px;color:#f59e0b;">Blocked on D2</div></div>
                      <span style="opacity:0.5;">→</span>
                      <div style="flex:1;padding:10px;border-radius:8px;border:1px solid rgba(34,197,94,0.45);background:rgba(34,197,94,0.08);">Trailhead API<div style="font-size:10px;opacity:0.65;">Upsert trail notes</div></div>
                    </div>
                  </div>
                </div>
                """,
            queries: nil, summary: "Offline cache, reconnect queue, and conflict resolution plan"
        ) {
            offline.canvasID = canvas.id
        }
        var search = Mission(title: "Search overhaul", goal: "Search finds trails by name, area and difficulty in under a second")
        search.autonomy = .pauseEachStage
        var sharing = Mission(title: "Trail sharing", goal: "Share a saved trail with a link anyone can open")
        sharing.phase = .approve
        sharing.decisions = [MissionDecision(number: 1, question: "Who can open a shared link?", answer: "Anyone with the link, no account."),
                             MissionDecision(number: 2, question: "Can links expire?", answer: "Yes, after 30 days, renewable.")]
        sharing.agentDefaults = ["Links are 10-character random ids"]
        sharing.plan = "Links first (W1, D1), then public page and expiry in parallel (W2, D2), then share analytics (W3). Disjoint write scopes let W2 ship concurrently in isolated worktrees."
        sharing.planRevision = 2
        let brief = { (goal: String) in
            "**Goal** \(goal)\n**Context** Mission Trail sharing, decisions D1 and D2.\n**Steps** 1. Write it. 2. Test it.\n"
                + "**Done when**\n- [ ] It works in the running app\n**Verify** Run the app and open a shared link.\n**Out of scope** Accounts.\n"
                + "**Proof** Run the app, open a shared link in a private window, and save a screenshot of the page to /tmp/proof.png."
        }
        let shareS1 = MissionStage(
            title: "Share links: create and store",
            brief: brief("Create a share link for a trail."),
            depStageIDs: [],
            writeScopes: ["Sources/Share/ShareLinkStore.swift", "new: Sources/Share/ShareLink.swift"],
            size: "S"
        )
        let shareS2 = MissionStage(
            title: "Public trail page",
            brief: brief("A page that shows a shared trail without an account."),
            depStageIDs: [shareS1.id],
            writeScopes: ["Sources/Web/PublicTrailView.swift"],
            size: "M"
        )
        let shareS3 = MissionStage(
            title: "Link expiry and renew",
            brief: brief("Links expire after 30 days and can be renewed."),
            depStageIDs: [shareS1.id],
            writeScopes: ["Sources/Share/ExpiryPolicy.swift", "Tests/ShareExpiryTests.swift"],
            size: "S"
        )
        let shareS4 = MissionStage(
            title: "Share analytics and audit log",
            brief: brief("Track open counts and link renewals."),
            depStageIDs: [shareS2.id, shareS3.id],
            writeScopes: ["Sources/Analytics/ShareMetrics.swift"],
            size: "S"
        )
        sharing.stages = [shareS1, shareS2, shareS3, shareS4]
        sharing.scoping = [
            MissionScopeCoverage(lens: .code, status: .covered,
                                 citations: ["Sources/Share/ShareLinkStore.swift", "Sources/Web/PublicTrailView.swift"]),
            MissionScopeCoverage(lens: .productSurfaces, status: .covered,
                                 citations: ["Trail detail share sheet", "Unauthenticated public trail page"]),
            MissionScopeCoverage(lens: .relatedFeatures, status: .nothingFound),
            MissionScopeCoverage(lens: .history, status: .notSearched,
                                 limitReason: "No prior share-link feature exists in git history.")
        ]
        sharing.acceptance = [
            MissionAcceptanceItem(id: "AC-1", text: "Creating a share link stores a 10-char random id with 30-day expiry",
                                  stageTag: "S1", proofSignal: "Create share link on Trail 4 and confirm id + expiry stored"),
            MissionAcceptanceItem(id: "AC-2", text: "Public link opens saved trail without sign-in",
                                  stageTag: "S2", proofSignal: "Open share URL in private window and verify trail renders"),
            MissionAcceptanceItem(id: "AC-3", text: "Expired link returns 410 and can be renewed for 30 days",
                                  stageTag: "S3", proofSignal: "Expire link in demo store, verify 410 view, click Renew"),
            MissionAcceptanceItem(id: "AC-4", text: "Open count increments on unique visits and logs renewals",
                                  stageTag: "S4", proofSignal: "Visit shared link twice and verify counter + audit row")
        ]
        let approvePending = ProcessInfo.processInfo.arguments.contains("-demo-approve-pending")
        if approvePending {
            store.setMinion(MateLink(threadID: "demo-minion"), for: boardID)
            sharing.review = nil
            sharing.reviewRequestedAt = .now.addingTimeInterval(-45)
        } else {
            sharing.review = MissionReview(
                verdict: .needsWork,
                summary: "Clean parallel Wave 2; Design and Security flag revoked-link UX and token-entropy gaps.",
                findings: [],
                by: "minion",
                lenses: [
                    MissionLensVerdict(
                        lens: .product,
                        verdict: .pass,
                        summary: "Covers public link viewing (D1) and 30-day renewable expiry (D2) with no account bloat.",
                        findings: ["S4 analytics stays tightly scoped to open counts and renewals."]
                    ),
                    MissionLensVerdict(
                        lens: .architecture,
                        verdict: .pass,
                        summary: "Clean 3-wave DAG; S2 and S3 write disjoint scopes so Wave 2 runs safely in parallel.",
                        findings: ["S1 schema cleanly isolates link storage from expiry policy in S3."]
                    ),
                    MissionLensVerdict(
                        lens: .design,
                        verdict: .needsWork,
                        summary: "Public trail page needs explicit revoked and expired link states.",
                        findings: [
                            "S2: specify the 410 expired-link screen and owner renewal prompt before building.",
                            "S2: show a clear read-only badge so viewers know sign-in is not required."
                        ]
                    ),
                    MissionLensVerdict(
                        lens: .devex,
                        verdict: .pass,
                        summary: "Every stage has a concrete proof signal and isolated test targets.",
                        findings: ["S3 expiry clock should inject Date for deterministic unit tests."]
                    ),
                    MissionLensVerdict(
                        lens: .security,
                        verdict: .needsWork,
                        summary: "10-char random IDs need CSPRNG entropy guarantees and public lookup rate limiting.",
                        findings: [
                            "S1: use 128-bit base62 tokens (22 chars) instead of 10-char IDs to prevent enumeration.",
                            "S2: add per-IP rate limiting on unauthenticated trail resolution."
                        ]
                    )
                ],
                disagreements: [
                    "Security vs Product/Design: Security asks for 22-char unguessable tokens, while Product/Design prefer shorter 10-char URLs (currently an agent default).",
                    "Security vs DevEx: Per-IP rate limiting on S2 adds shared state not currently listed in S2's write_scopes."
                ],
                planRevision: 2
            )
        }
        var missions = [offline, search, sharing]
        var open = ProcessInfo.processInfo.arguments.contains("-demo-approve") ? sharing.id : offline.id
        let linear = ProcessInfo.processInfo.arguments.contains("-demo-missions-linear")
        if ProcessInfo.processInfo.arguments.contains("-demo-build") || linear {
            var build = addBuildMission(to: store, boardID: boardID, brief: brief)
            if linear {
                // `-demo-missions-linear`: the Build mission is synced to a milestone already.
                build.syncToLinear = true
                build.linear = MissionLinear(milestoneID: "demo-milestone", projectID: "demo-project",
                                             url: "https://linear.app/demo/project/trailhead-v2", pushedName: build.title,
                                             pushedGoal: build.goal, remoteUpdatedAt: .now.addingTimeInterval(-600))
            }
            missions.append(build)
            open = build.id
        }
        if ProcessInfo.processInfo.arguments.contains("-demo-checks") {
            let checks = addChecksMission(to: store, boardID: boardID, brief: brief)
            missions.append(checks)
            open = checks.id
        }
        store.updateMissions(boardID: boardID) { $0 = missions }
        store.setLiveMission(open, boardID: boardID)
        let args = ProcessInfo.processInfo.arguments
        store.updateMatePanel(for: boardID) {
            $0.isOpen = true; $0.tab = .chat; $0.missionID = open
            // `-demo-filter`: the board shows only that mission's cards. `-demo-full`: the Shipping Yard.
            $0.filterMissionID = args.contains("-demo-filter") ? open : nil
            $0.fullView = args.contains("-demo-full")
        }
    }

    /// The captain's staged chat (`-demo-chat`, `-demo-missions`): what a real one is made of, so the transcript can be worked on without
    /// T3. Messages with ticket and PR mentions (on the board and not), Clawban's triage notes, thinking and tool calls.
    static func mateTranscript(boardID: UUID) -> [TranscriptItem] {
        var items: [TranscriptItem] = []
        func add(_ kind: TranscriptItem.Kind, _ status: TranscriptItemStatus = .completed) {
            items.append(TranscriptItem(id: "demo-\(items.count)", ordinal: items.count, status: status, streaming: false,
                                        updatedAt: "", kind: kind))
        }
        func user(_ text: String) { add(.message(isUser: true, text: text, images: [], fromAgent: false)) }
        func note(_ text: String) { add(.message(isUser: true, text: text, images: [], fromAgent: true)) }
        func mate(_ text: String) { add(.message(isUser: false, text: text, images: [], fromAgent: false)) }
        func think(_ text: String) { add(.reasoning(text: text)) }
        func tool(_ kind: TranscriptTool.Kind, _ summary: String, input: String? = nil, output: String? = nil,
                  _ status: TranscriptItemStatus = .completed) {
            add(.tool(TranscriptTool(kind: kind, summary: summary, input: input, output: output)), status)
        }
        let inbox = DeepLink.inbox(boardID).string
        let open = "[Open in Clawban](\(inbox))"

        user("What's left before we can ship trail search?")
        think("Check the board and the open PRs for the search card.")
        tool(.mcp, "Called clawban_board_status", input: "{\"board\":\"Trailhead\"}", output: "12 cards, 2 in progress")
        tool(.mcp, "Called clawban_read_agent", input: "{\"card\":\"TRL-15\"}", output: "All checks pass on #36.")
        tool(.command, "Ran `gh pr checks 34`", input: "gh pr checks 34", output: "ios-tests  fail  4m12s", .failed)
        mate("""
            Two things, both on TRL-15:

            - **PR #36** (saved queries) is green and waiting on your review.
            - demo/trailhead#34 fails `ios-tests`. The agent is on it.

            TRL-42 can wait: it only changes the empty state, and it isn't on this board yet.
            """)
        note("[Clawban] Inbox triage: 1 new item from the minion.\n- ib-66382a [Decision] TRL-42 draft fix #41: mark it ready?")
        think("The fix posts to Linear, so it's the user's call.")
        tool(.mcp, "Called clawban_inbox", input: "{\"board\":\"Trailhead\"}", output: "ib-66382a [Decision] TRL-42")
        mate("""
            I left TRL-42 open for you because it posts to Linear. It's a real bug: with the Day/Night setting on, the \
            filter (`TrailFilterShift.tsx`) still shows the old tabs. The fix is small: use `useTimeFilterSetup` the same way \
            the planner does. Answer in the [inbox](\(inbox)).

            \(open)
            """)
        note("[Clawban] Inbox triage: 1 new item from the minion.\n- ib-71b03c [Decision] TRL-4 #31: ready for review?")
        tool(.mcp, "Called clawban_inbox", input: "{\"board\":\"Trailhead\"}", output: "ib-71b03c [Decision] TRL-4")
        think("It touched AGENTS.md, which is outside the brief.")
        mate("""
            I left the TRL-4 fix (PR #31) for you: mark it ready, or keep it a draft while you review? One thing to check: the \
            agent went past the brief and added a rule to the root AGENTS.md. Details are in \
            https://linear.app/demo/issue/TRL-4/trail-page-with-an-elevation-chart and https://github.com/demo/trailhead/pull/31.

            \(open)
            """)
        return items
    }

    /// A demo card's agent chat, ending on whatever the card shows (at work, done, failed, or waiting on the user).
    static func agentTranscript(_ card: Card) -> [TranscriptItem] {
        guard let agent = card.agent, let board = Navigator.store?.board(card.boardID) else { return [] }
        var items: [TranscriptItem] = []
        func add(_ kind: TranscriptItem.Kind, _ status: TranscriptItemStatus = .completed, id: String? = nil) {
            items.append(TranscriptItem(id: id ?? "\(agent.threadID)-\(items.count)", ordinal: items.count, status: status,
                                        streaming: false, updatedAt: "", kind: kind))
        }
        func tool(_ kind: TranscriptTool.Kind, _ summary: String, _ status: TranscriptItemStatus = .completed) {
            add(.tool(TranscriptTool(kind: kind, summary: summary, input: summary, output: "ok")), status)
        }
        add(.message(isUser: true, text: AgentMonitor.prompt(for: card, board: board, extra: ""), images: [], fromAgent: true))
        add(.reasoning(text: "Find where trips are stored first."))
        tool(.search, "Searched `TripStore`")
        tool(.edit, "Edited `TripStore.swift`")
        tool(.command, "Ran `swift test`")
        add(.message(isUser: false, text: "The store side is in and its tests pass. Next is the screen.", images: [], fromAgent: false))
        if agent.needsInput {
            if let r = DemoRequests.requests(threadID: agent.threadID)?.first {
                add(.request(text: r.title, pending: r), .waiting, id: r.id)
            }
        } else if agent.status == .running {
            tool(.command, "Ran `xcodebuild -scheme Trailhead build`", .running)
        } else if agent.status == .failed {
            add(.notice(text: agent.failure ?? "The run failed.", isError: true))
        } else {
            let prs = agent.pullRequests.map { "#\($0.number)" }.joined(separator: ", ")
            add(.message(isUser: false, text: "Done. \(prs.isEmpty ? "" : "PR \(prs) is up for review.")", images: [], fromAgent: false))
        }
        return items
    }

    /// A mission in Build on Trailhead with two parallel Waves:
    /// - Wave 1: S1 merged (proof fresh, post-merge SHA), S2 PR open with commits pushed past proof SHA (amber `Proof stale`)
    /// - Wave 2 (parallel): S3 (deps: S1, S2) and S4 (deps: S1) both not started, so one Continue authorizes the entire Wave 2.
    private static func addBuildMission(to store: AppStore, boardID: UUID, brief: (String) -> String) -> Mission {
        var m = Mission(title: "Trail export", goal: "Export a saved trail as GPX, shareable from the trail page")
        m.phase = .build
        m.autonomy = .pauseEachStage
        m.decisions = [MissionDecision(number: 1, question: "Which formats?", answer: "GPX only for now.")]
        let s1 = MissionStage(
            title: "GPX writer for a trail",
            brief: brief("Write a trail as a GPX file."),
            depStageIDs: [],
            writeScopes: ["Sources/Export/GPXWriter.swift"],
            size: "S"
        )
        let s2 = MissionStage(
            title: "Export button on the trail page",
            brief: brief("Add an Export button that saves the GPX."),
            depStageIDs: [],
            writeScopes: ["Sources/Views/TrailExportButton.swift"],
            size: "S"
        )
        let s3 = MissionStage(
            title: "Share the exported file",
            brief: brief("Let the user share the exported GPX file."),
            depStageIDs: [s1.id, s2.id],
            writeScopes: ["Sources/Export/GPXShareSheet.swift"],
            size: "S"
        )
        let s4 = MissionStage(
            title: "Batch export saved trails",
            brief: brief("Export multiple saved trails into a zip archive."),
            depStageIDs: [s1.id],
            writeScopes: ["Sources/Export/BatchExporter.swift", "new: Sources/Export/ZipArchive.swift"],
            size: "M"
        )
        m.stages = [s1, s2, s3, s4]
        m.stages[0].proof = buildS1Proof
        m.stages[0].proofSource = MissionStage.fromPR
        m.stages[0].proofHeadSHA = "7a1c4e9f2b8d3a6c1e0f4b2a9d8c7e6f5a4b3c2d"
        m.stages[0].proofPRURL = "https://github.com/demo/trailhead/pull/41"
        m.stages[0].provedAt = .now.addingTimeInterval(-3000)
        m.stages[0].checkpointAt = .now.addingTimeInterval(-2900)
        m.stages[0].mergedNoteAt = .now.addingTimeInterval(-1000)
        m.stages[1].proof = buildS2Proof
        m.stages[1].proofSource = MissionStage.fromPR
        m.stages[1].proofHeadSHA = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678"
        m.stages[1].proofPRURL = "https://github.com/demo/trailhead/pull/42"
        m.stages[1].provedAt = .now.addingTimeInterval(-1200)
        m.stages[1].checkpointAt = .now.addingTimeInterval(-1100)
        m.scoping = [
            MissionScopeCoverage(lens: .code, status: .covered,
                                 citations: ["Sources/Export/GPXWriter.swift", "Sources/Views/TrailExportButton.swift"]),
            MissionScopeCoverage(lens: .productSurfaces, status: .covered,
                                 citations: ["Trail detail toolbar Export button", "macOS Save dialog & Share sheet"]),
            MissionScopeCoverage(lens: .relatedFeatures, status: .nothingFound),
            MissionScopeCoverage(lens: .history, status: .notSearched,
                                 limitReason: "First export pipeline in repo; no prior GPX commits in git log.")
        ]
        m.acceptance = [
            MissionAcceptanceItem(
                id: "AC-1",
                text: "GPX writer serializes valid GPX 1.1 waypoints and elevation for saved trails",
                stageTag: "S1",
                proofSignal: "Export Trail 4 GPX and validate XML schema + 812 track points",
                status: .passing,
                evidence: "Exported Trail 4 (812 track points) -> valid GPX 1.1 verified in GPXSee",
                proofHeadSHA: "7a1c4e9f2b8d3a6c1e0f4b2a9d8c7e6f5a4b3c2d",
                verifiedAt: .now.addingTimeInterval(-2950)
            ),
            MissionAcceptanceItem(
                id: "AC-2",
                text: "Export button on trail page saves GPX file to chosen folder",
                stageTag: "S2",
                proofSignal: "Click Export on Trail 4 and confirm .gpx file written to disk",
                status: .failing
            ),
            MissionAcceptanceItem(
                id: "AC-3",
                text: "Share sheet sends exported GPX via AirDrop and Files",
                stageTag: "S3",
                proofSignal: "Trigger Share on exported GPX and verify attachment preview",
                status: .failing
            ),
            MissionAcceptanceItem(
                id: "AC-4",
                text: "Batch export bundles selected saved trails into one zip archive",
                stageTag: "S4",
                proofSignal: "Select 3 trails -> Batch Export -> unzip and verify 3 valid .gpx files",
                status: .failing
            )
        ]
        m.originalPlanDigest = MissionPlanDigest.compute(for: m)
        m.effectivePlanDigest = MissionPlanDigest.effectiveDigest(for: m)
        m.frozenAt = .now.addingTimeInterval(-4200)
        m.amendments = [
            MissionAmendment(
                seq: 1,
                reason: "macOS NSSavePanel requires explicit com.topografix.gpx UTType and sanitized trail filename.",
                affectedStages: ["S2"],
                summary: "Supersede AC-2 with GPX UTType + sanitized filename verification",
                supersedesAC: [
                    MissionACSupersession(
                        id: "AC-2",
                        replacementID: "AC-2b",
                        replacementText: "Export button saves GPX with com.topografix.gpx UTType and sanitized trail filename",
                        stageTag: "S2",
                        proofSignal: "Click Export on Trail 4 and verify .gpx UTType + sanitized filename in Save panel"
                    )
                ],
                status: .pending,
                proposedAt: .now.addingTimeInterval(-300),
                approvedAt: nil
            )
        ]
        m.escapes = [
            MissionEscape(
                stageTag: "S2",
                kind: .scope,
                description: "Info.plist exported UTType declaration for com.topografix.gpx was missed during initial scoping.",
                recordedAt: .now.addingTimeInterval(-320)
            )
        ]
        // The mission's canvas: the plan at a glance, which the chat links to.
        if let canvas = try? store.publishCanvas(boardID: boardID, id: nil, title: "Trail export plan", html: trailExportPlan,
                                                 queries: nil, summary: "Mission plan: GPX export across 2 parallel Waves",
                                                 favorite: false) {
            m.canvasID = canvas.id
        }
        guard let board = store.board(boardID) else { return m }
        let col = Dictionary(uniqueKeysWithValues: board.columns.map { ($0.role, $0.id) })
        func agent(_ status: AgentStatus, ago: TimeInterval, pr: PullRequestRef) -> CardAgent {
            CardAgent(threadID: UUID().uuidString, link: nil, status: status, pendingRequestCount: 0, branch: "clawban/trl",
                      pullRequests: [pr], startedAt: .now.addingTimeInterval(-ago), updatedAt: .now.addingTimeInterval(-ago / 3))
        }
        func pr(_ n: Int, _ s: String) -> PullRequestRef { PullRequestRef(number: n, url: "https://github.com/demo/trailhead/pull/\(n)", state: s) }
        var cards: [Card] = []
        for (i, spec) in [(M: ColumnRole.done, A: agent(.completed, ago: 5000, pr: pr(41, "merged")) as CardAgent?),
                          (.review, agent(.completed, ago: 900, pr: pr(42, "open"))),
                          (.todo, nil),
                          (.todo, nil)].enumerated() {
            var c = Card(boardID: boardID, columnID: col[spec.M]!, title: m.stages[i].title, notes: m.stages[i].brief,
                         sortOrder: Double(100 + i), agent: spec.A)
            c.missionID = m.id
            m.stages[i].cardID = c.id
            cards.append(c)
        }
        store.syncMutate { $0.cards += cards }
        return m
    }

    private static let trailExportPlan = """
        <style>
        body{font:13.5px -apple-system,sans-serif;margin:20px;color:var(--text,#e5e7eb)}
        .waves{display:grid;grid-template-columns:1fr auto 1fr;gap:12px;align-items:center;margin:16px 0}
        .wave{border:1px solid #8884;border-radius:10px;padding:10px;background:#8881}
        .whead{font-size:10.5px;font-weight:700;letter-spacing:.05em;opacity:.7;margin-bottom:8px;text-transform:uppercase}
        .s{border:1px solid #8884;border-radius:8px;padding:8px 10px;margin-bottom:8px}
        .s:last-child{margin-bottom:0}
        .s b{display:block;font-size:11.5px;opacity:.8}.meta{font:10.5px ui-monospace,monospace;opacity:.65;margin-top:3px}
        .done{border-color:#22c55e88;background:#22c55e14}.open{border-color:#f59e0b88;background:#f59e0b14}
        .arrow{font-size:18px;opacity:.55}
        </style>
        <h2>Trail export — Stage DAG &amp; Waves</h2>
        <p>Export a saved trail as GPX, shareable from the trail page. Disjoint write scopes let each Wave run up to 2 stages in parallel.</p>
        <div class="waves">
          <div class="wave">
            <div class="whead">Wave 1 · 2 parallel</div>
            <div class="s done"><b>W1 · S1 · Merged</b>GPX writer for a trail<div class="meta">Sources/Export/GPXWriter.swift</div></div>
            <div class="s open"><b>W1 · S2 · PR open (Proof stale)</b>Export button on the trail page<div class="meta">Sources/Views/TrailExportButton.swift</div></div>
          </div>
          <div class="arrow">→</div>
          <div class="wave">
            <div class="whead">Wave 2 · 2 parallel (1 Continue)</div>
            <div class="s"><b>W2 · S3 · ← S1, S2</b>Share the exported file<div class="meta">Sources/Export/GPXShareSheet.swift</div></div>
            <div class="s"><b>W2 · S4 · ← S1</b>Batch export saved trails<div class="meta">Sources/Export/BatchExporter.swift</div></div>
          </div>
        </div>
        <h3>Decided</h3><p>D1 GPX only for now.</p>
        """

    /// A mission in Checks on Trailhead: its three cards are done with merged PRs, the performance sweep passed with two findings
    /// and the bug sweep failed with three.
    private static func addChecksMission(to store: AppStore, boardID: UUID, brief: (String) -> String) -> Mission {
        var m = Mission(title: "Elevation profile", goal: "Every trail page shows an elevation profile that loads in under a second")
        m.phase = .checks
        m.autonomy = .runToEnd
        m.decisions = [MissionDecision(number: 1, question: "Where does elevation data come from?", answer: "Compute it from the GPX points; no new service."),
                       MissionDecision(number: 2, question: "How long a trail?", answer: "Down-sample anything over 2,000 points.")]
        m.stages = [MissionStage(title: "Elevation series from GPX points", brief: brief("Compute an elevation series for a trail.")),
                    MissionStage(title: "Elevation chart on the trail page", brief: brief("Draw the series as a chart on the trail page.")),
                    MissionStage(title: "Down-sample long trails", brief: brief("Down-sample a trail over 2,000 points before drawing."))]
        let proofs = ["Opened Trail 4: the series had 812 points and the min and max matched the GPX file. Screenshot: /tmp/elev-s1.png",
                      "Opened Trail 4 and Trail 9: the chart shows the climb and the labels read in metres. Screenshot: /tmp/elev-s2.png",
                      "Opened the 5,400-point Ridge Loop: the chart drew from 1,997 points. Screenshot: /tmp/elev-s3.png"]
        for i in m.stages.indices {
            m.stages[i].proof = proofs[i]
            m.stages[i].provedAt = .now.addingTimeInterval(-9000 + Double(i) * 1500)
            m.stages[i].checkpointAt = .now.addingTimeInterval(-8800 + Double(i) * 1500)
            m.stages[i].mergedNoteAt = .now.addingTimeInterval(-8000 + Double(i) * 1500)
        }
        m.checks = [MissionCheck(kind: .performance, state: .passed,
                                 summary: "Trail page opens in 0.4 s with the chart (was 0.3 s); no redraw loops.",
                                 findings: ["S2: the chart rebuilds its path on every scroll tick; harmless at 2,000 points, but cache it.",
                                            "S3: down-sampling runs on the main thread, 18 ms for the 5,400-point trail."],
                                 by: "minion", at: .now.addingTimeInterval(-600)),
                    MissionCheck(kind: .bugs, state: .failed,
                                 summary: "Two bugs in the stages' edges; tests pass (212).",
                                 findings: ["S1: a GPX file with no elevation values yields NaN, and the chart draws nothing without saying why.",
                                            "S3: a trail of exactly 2,000 points is down-sampled to 1,999, dropping the last point.",
                                            "S2 and S3: the chart reads the full series, not the down-sampled one, when the trail is edited."],
                                 by: "minion", at: .now.addingTimeInterval(-300))]
        m.checkRequestedAt = .now.addingTimeInterval(-900)
        guard let board = store.board(boardID), let done = board.column(for: .done) else { return m }
        var cards: [Card] = []
        for i in m.stages.indices {
            let pr = PullRequestRef(number: 51 + i, url: "https://github.com/demo/trailhead/pull/\(51 + i)", state: "merged")
            let agent = CardAgent(threadID: UUID().uuidString, link: nil, status: .completed, pendingRequestCount: 0, branch: "clawban/trl",
                                  pullRequests: [pr], startedAt: .now.addingTimeInterval(-9500 + Double(i) * 1500),
                                  updatedAt: .now.addingTimeInterval(-8200 + Double(i) * 1500))
            var c = Card(boardID: boardID, columnID: done.id, title: m.stages[i].title, notes: m.stages[i].brief,
                         sortOrder: Double(200 + i), agent: agent)
            c.missionID = m.id
            m.stages[i].cardID = c.id
            cards.append(c)
        }
        store.syncMutate { $0.cards += cards }
        return m
    }

    /// `-demo-big`, a profiling aid: four project boards with ~60 cards each, in every card state, to scroll through.
    static func addBigBoards(to store: AppStore) {
        let roles: [ColumnRole] = [.backlog, .todo, .inProgress, .review, .done]
        let statuses: [AgentStatus] = [.running, .waiting, .completed, .failed]
        var boards: [Board] = []
        var cards: [Card] = []
        for b in 0..<4 {
            var board = Board(name: "Big \(b + 1)", symbol: "leaf", columns: Board.projectColumns())
            board.t3 = T3Link(projectID: "demo-big-\(b)", projectTitle: "big-\(b)", workspaceRoot: "~/code/big-\(b)", baseBranch: "main")
            board.sortOrder = Double(10 + b)
            let col = Dictionary(uniqueKeysWithValues: board.columns.map { ($0.role, $0.id) })
            for i in 0..<60 {
                let role = roles[i % roles.count]
                guard let column = col[role] else { continue }
                var agent: CardAgent?
                if i % 3 != 0 {
                    let status = statuses[i % statuses.count]
                    let pr = PullRequestRef(number: 100 + i, url: "https://github.com/demo/big/pull/\(100 + i)", state: "open")
                    agent = CardAgent(threadID: UUID().uuidString, link: nil, status: status, pendingRequestCount: status == .waiting ? 1 : 0,
                                      branch: "clawban/big", pullRequests: i % 2 == 0 ? [pr] : [], startedAt: .now.addingTimeInterval(-600),
                                      updatedAt: .now.addingTimeInterval(-200))
                }
                cards.append(Card(boardID: board.id, columnID: column, title: "Task \(b + 1)-\(i): a card with a reasonably long title to wrap",
                                  notes: i % 4 == 0 ? "Some notes" : "", priority: i % 5 == 0 ? .high : .none,
                                  labels: i % 2 == 0 ? ["feature", "small"] : [], sortOrder: Double(i), agent: agent))
            }
            boards.append(board)
        }
        store.syncMutate { data in
            data.boards += boards
            data.cards += cards
        }
        store.selectedBoardID = boards[0].id
    }

    /// The `## Proof` section of the Build mission's merged S1 PR (#41), as Clawban took it from the PR description.
    static let buildS1Proof = "1. Opened Trail 4 and pressed Export.\n2. Opened the file in a GPX viewer: the route and its 812 "
        + "points matched the trail.\n![Export result](https://github.com/demo/trailhead/assets/gpx-s1.png)"

    /// The `## Proof` section of the Build mission's open S2 PR (#42), recorded at commit `a1b2c3d` before a later push to `f9e8d7c`.
    static let buildS2Proof = "1. Opened Trail 4 and tapped Export GPX in the toolbar.\n2. Confirmed the save panel wrote "
        + "trail-4.gpx cleanly.\n![Export button](https://github.com/demo/trailhead/assets/gpx-s2.png)"

    /// What `gh pr view` would say about the demo PRs, so `-demo` shows titles, checks and reviews.
    static var pullRequestDetails: [PRDetails] {
        func d(_ n: Int, _ title: String, state: String = "open", draft: Bool = false, review: PRReview = .reviewRequired,
               checks: PRChecks = .passing, _ adds: Int, _ dels: Int) -> PRDetails {
            PRDetails(url: "https://github.com/demo/trailhead/pull/\(n)", number: n, title: title, state: state, isDraft: draft,
                      review: review, checks: checks, additions: adds, deletions: dels, headRefName: "clawban/trl-\(n)",
                      mergedAt: state == "merged" ? .now.addingTimeInterval(-3600) : nil)
        }
        return [
            d(25, "Sign in with email magic links", state: "merged", review: .approved, 412, 38),
            d(27, "Stop map tiles flickering on zoom", state: "merged", review: .approved, 57, 21),
            d(31, "Trail page: elevation chart", review: .approved, 288, 14),
            d(32, "Search: index trails by name and region", state: "merged", review: .approved, 190, 12),
            d(34, "Search: filter by distance and difficulty", checks: .failing, 342, 51),
            PRDetails(url: "https://github.com/demo/rex-repo/pull/101", number: 101, title: "Batch GraphQL PR discovery for Rex worktrees",
                      state: "open", isDraft: false, review: .approved, checks: .passing, additions: 214, deletions: 18,
                      headRefName: "clawban/rex-2004", mergedAt: nil),
            PRDetails(url: "https://github.com/demo/rex-repo/pull/99", number: 99, title: "Add direct Clove worktree manager",
                      state: "merged", isDraft: false, review: .approved, checks: .passing, additions: 380, deletions: 12,
                      headRefName: "clawban/rex-2007", mergedAt: .now.addingTimeInterval(-3600)),
            d(35, "Search: save and rename queries", 156, 9),
            d(36, "Search: empty and loading states", draft: true, review: .none, checks: .pending, 74, 3),
            d(37, "Confirm before deleting a trip", review: .changesRequested, 96, 18),
            d(38, "Undo toast after deleting a trip", draft: true, review: .none, checks: .none, 41, 2),
            {
                var x = d(41, "GPX writer for a trail", state: "merged", review: .approved, 164, 6)
                x.proofText = buildS1Proof
                // Post-squash/rebase SHA differs from S1's proofHeadSHA, verifying merged PRs never stay amber.
                x.headSHA = "9f3d2b1a8c7e6d5f4a3b2c1d0e9f8a7b6c5d4e3f"
                return x
            }(),
            {
                var x = d(42, "Export button on the trail page", 88, 12)
                x.proofText = buildS2Proof
                // Commits pushed past S2's proofHeadSHA (a1b2c3d → f9e8d7c) while open: shows amber Proof stale pill.
                x.headSHA = "f9e8d7c6b5a43210fedcba9876543210abcdef12"
                return x
            }(),
        ]
    }
}

/// `-demo -demo-autoscroll v|h|vh`, a profiling aid: scrolls the board's columns (v) and/or the board
/// itself (h) back and forth every frame, like a trackpad would, so `sample` can measure scrolling.
@MainActor
enum DemoAutoScroll {
    static func startIfRequested() {
        let args = ProcessInfo.processInfo.arguments
        guard ClawbanApp.isDemo, let i = args.firstIndex(of: "-demo-autoscroll"), i + 1 < args.count else { return }
        let mode = args[i + 1]
        var direction: [ObjectIdentifier: CGFloat] = [:]
        // `-demo-fps-log <path>`: append how many scroll steps ran each 5 s (60 per second is smooth).
        let logPath = args.firstIndex(of: "-demo-fps-log").flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
        var ticks = 0
        var windowStart = Date()
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(3))
            let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { _ in
                MainActor.assumeIsolated {
                    ticks += 1
                    if let logPath, Date().timeIntervalSince(windowStart) >= 5 {
                        let line = String(format: "%.1f\n", Double(ticks) / Date().timeIntervalSince(windowStart))
                        if let h = FileHandle(forWritingAtPath: logPath) { h.seekToEndOfFile(); h.write(Data(line.utf8)); try? h.close() }
                        else { FileManager.default.createFile(atPath: logPath, contents: Data(line.utf8)) }
                        ticks = 0; windowStart = Date()
                    }
                    guard let root = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil })?.contentView else { return }
                    for sv in scrollViews(in: root) {
                        guard let doc = sv.documentView else { continue }
                        let clip = sv.contentView
                        let vertical = doc.frame.height > clip.bounds.height + 1 && sv.frame.width < 400
                        let horizontal = doc.frame.width > clip.bounds.width + 1 && sv.frame.height > 400
                        guard (vertical && mode.contains("v")) || (horizontal && mode.contains("h")) else { continue }
                        let key = ObjectIdentifier(sv)
                        var d = direction[key] ?? 1
                        var p = clip.bounds.origin
                        if vertical {
                            let maxY = doc.frame.height - clip.bounds.height
                            if p.y + 12 * d > maxY || p.y + 12 * d < 0 { d = -d }
                            p.y = min(max(p.y + 12 * d, 0), maxY)
                        } else {
                            let maxX = doc.frame.width - clip.bounds.width
                            if p.x + 12 * d > maxX || p.x + 12 * d < 0 { d = -d }
                            p.x = min(max(p.x + 12 * d, 0), maxX)
                        }
                        direction[key] = d
                        clip.scroll(to: p)
                        sv.reflectScrolledClipView(clip)
                    }
                }
            }
            RunLoop.main.add(timer, forMode: .common)
        }
    }

    private static func scrollViews(in view: NSView) -> [NSScrollView] {
        var found: [NSScrollView] = []
        for sub in view.subviews {
            if let sv = sub as? NSScrollView { found.append(sv) }
            found += scrollViews(in: sub)
        }
        return found
    }
}

/// `-demo -demo-toggle-panel`, a profiling aid: visits every board once (so each canvas is kept alive),
/// ends on the first, then opens and closes the captain panel every 1.5s. Demo-only.
@MainActor
enum DemoPanelToggle {
    static func startIfRequested(store: AppStore) {
        guard ClawbanApp.isDemo, ProcessInfo.processInfo.arguments.contains("-demo-toggle-panel") else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(3))
            let ids = store.boards.sorted { $0.sortOrder < $1.sortOrder }.map(\.id)
            // `-demo-no-visit`: stay on the first board (only one canvas alive), for comparison.
            let visit = !ProcessInfo.processInfo.arguments.contains("-demo-no-visit")
            for id in visit ? Array(ids.dropFirst() + ids.prefix(1)) : [] {
                store.selectedBoardID = id
                try? await Task.sleep(for: .seconds(1))
            }
            // `-demo-no-toggle`: only visit the boards, to measure the idle cost of the alive canvases.
            let toggle = !ProcessInfo.processInfo.arguments.contains("-demo-no-toggle")
            while toggle, !Task.isCancelled {
                withAnimation(Theme.springy) { store.matePanelOpen.toggle() }
                try? await Task.sleep(for: .seconds(1.5))
            }
        }
    }
}

/// `-demo -demo-agent-churn <seconds>`, a profiling aid: every N seconds mutates one random agent card through the
/// normal store API (as agent polling does: last message, running/waiting status, pending requests), and every
/// third tick also applies a new T3 visit time for one thread. Demo-only.
@MainActor
enum DemoAgentChurn {
    static func startIfRequested(store: AppStore) {
        let args = ProcessInfo.processInfo.arguments
        guard ClawbanApp.isDemo, let i = args.firstIndex(of: "-demo-agent-churn"), i + 1 < args.count,
              let seconds = Double(args[i + 1]), seconds > 0 else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(3))
            var tick = 0
            while !Task.isCancelled {
                tick += 1
                let withAgent = store.cardsWithAgents
                if let card = withAgent.randomElement(), var agent = card.agent {
                    switch tick % 3 {
                    case 0:
                        agent.lastMessage = "churn \(tick): working through step \(Int.random(in: 1...99))"
                    case 1:
                        agent.status = agent.status == .running ? .waiting : .running
                    default:
                        agent.pendingRequestCount = (agent.pendingRequestCount == 0) ? 1 : 0
                    }
                    store.setAgent(agent, for: card.id)
                    if tick % 3 == 0, let threadID = withAgent.randomElement()?.agent?.threadID {
                        store.applyT3Visits([threadID: T3Visits.Visit(finishedAt: .now.addingTimeInterval(-60), visitedAt: .now)])
                    }
                }
                try? await Task.sleep(for: .seconds(seconds))
            }
        }
    }
}

/// `-demo -demo-factory <seconds>`: every N seconds moves a card of the selected board to its next column, as an
/// auto-move does, so the claw can be watched carrying it. Every third time, two cards at once. Demo-only.
@MainActor
enum DemoFactory {
    static func startIfRequested(store: AppStore) {
        let args = ProcessInfo.processInfo.arguments
        guard ClawbanApp.isDemo, let i = args.firstIndex(of: "-demo-factory"), i + 1 < args.count,
              let seconds = Double(args[i + 1]), seconds > 0 else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(3))
            var tick = 0
            while !Task.isCancelled {
                tick += 1
                if let board = store.board(store.selectedBoardID) {
                    let columns = board.visibleColumns(showDone: true).map(\.id)
                    for card in store.cards(in: board.id).shuffled().prefix(tick % 3 == 0 ? 2 : 1) {
                        guard let at = columns.firstIndex(of: card.columnID) else { continue }
                        store.moveCard(card.id, toColumn: columns[(at + 1) % columns.count], by: "demo")
                    }
                }
                try? await Task.sleep(for: .seconds(seconds))
            }
        }
    }
}

/// `-demo -demo-hang <seconds>`, a diagnostics check: 5 s after launch, blocks the main thread for that long, so the
/// hang watchdog's report (`~/Library/Logs/Clawban/hangs.log`, `log show --predicate 'subsystem == "Clawban"'`)
/// can be checked end to end. Demo-only.
@MainActor
enum DemoHang {
    static func startIfRequested() {
        let args = ProcessInfo.processInfo.arguments
        guard ClawbanApp.isDemo, let i = args.firstIndex(of: "-demo-hang"), i + 1 < args.count,
              let seconds = Double(args[i + 1]), seconds > 0 else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(5))
            HangWatchdog.mark("DemoHang (on purpose)")
            Thread.sleep(forTimeInterval: seconds)
        }
    }
}

/// `-demo -demo-landing`, a check for notification landings: after launch, posts a "your turn" notification for a
/// demo card whose agent finished (subtitle and grouping show in Notification Center), then lands on it as a click
/// would (the agent chat opens, the bar names it, the card pulses). Demo-only.
@MainActor
enum DemoLanding {
    static func startIfRequested(store: AppStore) {
        guard ClawbanApp.isDemo, ProcessInfo.processInfo.arguments.contains("-demo-landing") else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(3))
            guard let card = store.cardsWithAgents.first(where: { $0.agent?.canChat == true && !$0.pendingArchive }),
                  let board = store.board(card.boardID) else { return }
            let origin = NotificationOrigin.card(card, on: board)
            AgentMonitor.deliverNotification(title: "Agent finished, your turn", body: MateNotifications.cardLabel(card),
                                             id: "demo-landing", link: .card(card.id), urgent: false,
                                             t3Link: card.agent?.link, origin: origin)
            try? await Task.sleep(for: .seconds(2))
            Navigator.land(NotificationTap(link: .card(card.id), t3Link: card.agent?.link ?? "t3://demo",
                                           origin: origin, title: "Agent finished, your turn"))
        }
    }
}

/// `-demo -demo-handsoff <pngPath>`: selects TRL-7, toggles Hands-off ON via `AppStore.setHandsOff`, logs to
/// `moves.log`, and snapshots the live app window to `<pngPath>` so the running UI can be verified directly.
@MainActor
enum DemoHandsOffProof {
    static func startIfRequested(store: AppStore) {
        let args = ProcessInfo.processInfo.arguments
        guard ClawbanApp.isDemo, let i = args.firstIndex(of: "-demo-handsoff"), i + 1 < args.count else { return }
        let path = args[i + 1]
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.5))
            guard let card = store.data.cards.first(where: { $0.linear?.identifier == "TRL-7" })
                    ?? store.cardsWithAgents.first else { return }
            store.selectedBoardID = card.boardID
            store.selectedCardID = card.id
            store.setHandsOff(true, cardID: card.id)
            try? await Task.sleep(for: .milliseconds(800))
            guard let window = NSApp.windows.first(where: { $0.isVisible && $0.frame.width >= 600 }),
                  let contentView = window.contentView else { return }
            contentView.layoutSubtreeIfNeeded()
            let bounds = contentView.bounds
            let scale = Int(max(window.backingScaleFactor, 2))
            guard let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil,
                pixelsWide: Int(bounds.width) * scale,
                pixelsHigh: Int(bounds.height) * scale,
                bitsPerSample: 8,
                samplesPerPixel: 4,
                hasAlpha: true,
                isPlanar: false,
                colorSpaceName: .deviceRGB,
                bytesPerRow: 0,
                bitsPerPixel: 0
            ) else { return }
            rep.size = bounds.size
            contentView.cacheDisplay(in: bounds, to: rep)
            if let png = rep.representation(using: .png, properties: [:]) {
                let url = URL(fileURLWithPath: path)
                try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                try? png.write(to: url, options: .atomic)
            }
        }
    }
}

/// `-demo -demo-snapshot <pngPath>`: snapshots the live demo window to `<pngPath>` once laid out, for UI proof.
/// Add `-demo-continue-wave` to also trigger `continueMission` on the live Build mission before snapshotting.
@MainActor
enum DemoWindowSnapshot {
    static func startIfRequested(store: AppStore) {
        let args = ProcessInfo.processInfo.arguments
        guard ClawbanApp.isDemo, let i = args.firstIndex(of: "-demo-snapshot"), i + 1 < args.count else { return }
        let path = args[i + 1]
        let triggerContinue = args.contains("-demo-continue-wave")
        let triggerApproveAmendment = args.contains("-demo-approve-amendment")
        let selectCardIdentifier = args.firstIndex(of: "-demo-select-card").flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
        let triggerResetLoop = args.contains("-demo-reset-loop")
        let openContextPopover = args.contains("-demo-open-context-popover")
        let openBoardSettings = args.contains("-demo-open-board-settings")
        let triggerSweepWorktrees = args.contains("-demo-sweep-worktrees")
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.5))
            if openBoardSettings {
                NotificationCenter.default.post(name: .editBoard, object: nil)
                if triggerSweepWorktrees {
                    try? await Task.sleep(for: .milliseconds(900))
                    NotificationCenter.default.post(name: .demoSweepWorktrees, object: nil)
                }
            }
            if openContextPopover, let boardID = store.selectedBoardID {
                NotificationCenter.default.post(name: .openContextPressurePopover, object: boardID)
            }
            if triggerContinue, let boardID = store.selectedBoardID,
               let mission = store.board(boardID)?.allMissions.first(where: { $0.phase == .build }) {
                _ = store.continueMission(mission.id, boardID: boardID)
            }
            if triggerApproveAmendment, let boardID = store.selectedBoardID,
               let mission = store.board(boardID)?.allMissions.first(where: { $0.phase == .build }),
               let pendingSeq = mission.pendingAmendments.first?.seq {
                _ = store.resolveMissionAmendment(pendingSeq, approved: true, missionID: mission.id, boardID: boardID)
            }
            if let ident = selectCardIdentifier,
               let card = store.data.cards.first(where: { $0.linear?.identifier == ident }) {
                store.selectedBoardID = card.boardID
                store.selectedCardID = card.id
                if triggerResetLoop {
                    try? await Task.sleep(for: .milliseconds(600))
                    CardLoopGuard.reset(cardID: card.id, in: store, reason: "Reset from Card Detail")
                    if args.contains("-demo-inbox") {
                        store.selectedCardID = nil
                    }
                }
            }
            // `-demo-bridge`: the Bridge in place of the board.
            if args.contains("-demo-bridge") { store.showingBridge = true }
            try? await Task.sleep(for: .seconds(1.0))
            guard let window = NSApp.windows.first(where: { $0.isVisible && $0.frame.width >= 600 }),
                  let contentView = window.contentView else { return }
            contentView.layoutSubtreeIfNeeded()
            let bounds = contentView.bounds
            let scale = Int(max(window.backingScaleFactor, 2))
            guard let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil,
                pixelsWide: Int(bounds.width) * scale,
                pixelsHigh: Int(bounds.height) * scale,
                bitsPerSample: 8,
                samplesPerPixel: 4,
                hasAlpha: true,
                isPlanar: false,
                colorSpaceName: .deviceRGB,
                bytesPerRow: 0,
                bitsPerPixel: 0
            ) else { return }
            rep.size = bounds.size
            contentView.cacheDisplay(in: bounds, to: rep)
            // Composite any visible child popover (e.g. CardDetailView) onto the main window bitmap.
            func findHostingView(in root: NSView) -> NSView? {
                if NSStringFromClass(type(of: root)).contains("Hosting") { return root }
                for sub in root.subviews {
                    if let hit = findHostingView(in: sub) { return hit }
                }
                return nil
            }
            var childWindows = (window.childWindows ?? []).filter { $0.isVisible && $0.contentView != nil }
            if let sheet = window.attachedSheet, sheet.isVisible, sheet.contentView != nil,
               !childWindows.contains(where: { $0 === sheet }) {
                childWindows.append(sheet)
            }
            if !childWindows.isEmpty, let ctx = NSGraphicsContext(bitmapImageRep: rep) {
                let mainOrigin = window.convertPoint(toScreen: .zero)
                NSGraphicsContext.saveGraphicsState()
                NSGraphicsContext.current = ctx
                for child in childWindows {
                    guard let childView = child.contentView else { continue }
                    childView.layoutSubtreeIfNeeded()
                    let renderView = findHostingView(in: childView) ?? childView
                    renderView.layoutSubtreeIfNeeded()
                    let cb = renderView.bounds
                    guard cb.width > 1, cb.height > 1,
                          let childRep = NSBitmapImageRep(
                            bitmapDataPlanes: nil,
                            pixelsWide: Int(cb.width) * scale,
                            pixelsHigh: Int(cb.height) * scale,
                            bitsPerSample: 8,
                            samplesPerPixel: 4,
                            hasAlpha: true,
                            isPlanar: false,
                            colorSpaceName: .deviceRGB,
                            bytesPerRow: 0,
                            bitsPerPixel: 0
                          ) else { continue }
                    childRep.size = cb.size
                    renderView.cacheDisplay(in: cb, to: childRep)
                    let isDark = ThemeStore.shared.colorScheme == .dark
                        || child.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                        || window.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                    let bgColor = isDark
                        ? NSColor(red: 0.14, green: 0.14, blue: 0.16, alpha: 1.0)
                        : NSColor(white: 0.96, alpha: 1.0)
                    let borderColor = isDark
                        ? NSColor(white: 1.0, alpha: 0.18)
                        : NSColor(white: 0.0, alpha: 0.14)
                    let bottomLeftInView = NSPoint(x: 0, y: renderView.isFlipped ? cb.height : 0)
                    let viewInWindow = renderView.convert(bottomLeftInView, to: nil)
                    let childOrigin = child.convertPoint(toScreen: viewInWindow)
                    let destRect = NSRect(
                        x: childOrigin.x - mainOrigin.x,
                        y: childOrigin.y - mainOrigin.y,
                        width: cb.width,
                        height: cb.height
                    )
                    let clipPath = NSBezierPath(roundedRect: destRect, xRadius: 10, yRadius: 10)
                    NSGraphicsContext.saveGraphicsState()
                    clipPath.addClip()
                    bgColor.setFill()
                    clipPath.fill()
                    childRep.draw(in: destRect)
                    NSGraphicsContext.restoreGraphicsState()
                    borderColor.setStroke()
                    clipPath.lineWidth = 1
                    clipPath.stroke()
                }
                NSGraphicsContext.restoreGraphicsState()
            }
            if let png = rep.representation(using: .png, properties: [:]) {
                let url = URL(fileURLWithPath: path)
                try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                try? png.write(to: url, options: .atomic)
            }
        }
    }
}
