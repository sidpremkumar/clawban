import Foundation

/// Versioned changes to the captain and minion instructions. A running thread only ever sees its starting prompt, so
/// when `MateSession.prompt` gains something, add an entry here and bump `currentVersion`: `AgentMonitor` then sends
/// every captain and minion below it one `[Clawban]` message with what changed for its role.
/// Threads Clawban starts get `currentVersion` (their prompt already has it all); adopted threads have nil (version 0).
@MainActor
enum MateUpdates {
    struct Entry {
        var version: Int
        /// Whether a thread in `role` on `board` needs this entry.
        var applies: (_ board: Board, _ role: MateSession.Role) -> Bool
        var text: String
    }

    static let currentVersion = 28

    static let entries: [Entry] = [
        Entry(version: 1, applies: { _, role in role != .minion }, text: MateSession.drawInChat),
        Entry(version: 1, applies: { _, _ in true }, text: canvas),
        Entry(version: 1, applies: { _, role in role == .mateWithMinion }, text: minionSplit),
        // Only the thread that gets the board's events hears about new ones.
        Entry(version: 2, applies: { _, role in role != .mateWithMinion }, text: "**More `[Clawban]` events.** " + MateSession.outsideSignals),
        Entry(version: 3, applies: { _, role in role != .mateWithMinion }, text: "**Subtasks.** " + MateSession.subtasksGuidance),
        // The Inbox replaces [Minion] messages; captains draw what they tell the user.
        Entry(version: 4, applies: { _, role in role == .mate }, text: MateSession.drawInChat),
        Entry(version: 4, applies: { _, role in role == .mateWithMinion },
              text: "**The Inbox.** " + MateSession.mateInbox + "\n\n" + MateSession.drawInChat),
        Entry(version: 4, applies: { _, role in role == .minion }, text: MateSession.minionAndMate),
        // The captain triages the Inbox itself; the minion writes shorter items.
        Entry(version: 5, applies: { _, role in role == .mateWithMinion },
              text: "**You triage the Inbox.** Instead of a digest to relay, Clawban now sends you a `[Clawban] Inbox "
                  + "triage` message soon after items arrive and the chat is quiet. "
                  + MateSession.inboxTriage(inboxLink: "the inbox link in that message")
                  + " Answers you settle yourself go to the minion as `[Captain] Re: …`."),
        Entry(version: 5, applies: { _, role in role == .minion }, text: MateSession.inboxWriting),
        // Napkin sketches: `clawban_sketch` and the Inbox's `sketch`.
        Entry(version: 6, applies: { _, role in role != .minion }, text: MateSession.sketchFirst),
        Entry(version: 6, applies: { _, role in role == .minion }, text: MateSession.sketchInbox),
        // Cards with more to do than their PR: auto_move off, unsettle.
        Entry(version: 7, applies: { _, _ in true }, text: MateSession.multiStepCards),
        // The master is now the captain.
        Entry(version: 8, applies: { _, role in role != .minion }, text: renamedForMate),
        Entry(version: 8, applies: { _, role in role == .minion }, text: renamedForMinion),
        // Sketches now show in the chat; replies are two sentences with the structure in the sketch.
        Entry(version: 9, applies: { _, role in role != .minion }, text: MateSession.chatBudget),
        // Canvases follow the user's light or dark theme.
        Entry(version: 10, applies: { _, _ in true }, text: themedCanvases),
        // Canvases get a description and can be favorites (main canvases, listed first).
        Entry(version: 10, applies: { _, _ in true }, text: canvasOrganizing),
        // Captains ask for decisions with a picker (the built-in question tool); the minion keeps to the Inbox.
        Entry(version: 11, applies: { _, role in role != .minion }, text: askWithOptions),
        Entry(version: 11, applies: { _, role in role == .minion }, text: "**No question tool.** " + MateSession.minionNoAskTool),
        // Captains can show the whole board in their T3 thread, for reading on another device.
        Entry(version: 12, applies: { _, role in role != .minion }, text: MateSession.showBoard),
        // Captains and minions register the PRs they promise to follow; Clawban messages them when those change.
        Entry(version: 13, applies: { _, _ in true }, text: MateSession.watchPRs),
        // Inbox items reach a busy captain with the user's next message; no duplicates of what the captain is handling.
        Entry(version: 14, applies: { _, role in role == .mateWithMinion },
              text: "**Inbox items sooner, and no doubles.** " + MateSession.mateSaysWhatItHandles),
        Entry(version: 14, applies: { _, role in role == .minion },
              text: "**Don't double up with the captain.** " + MateSession.minionSkipsWhatMateHandles),
        // Big jobs run as missions: plan with the user first, then build.
        Entry(version: 15, applies: { _, role in role != .minion }, text: MateSession.missions),
        // Agents' questions to the user go to the captain, which asks them in its chat and passes the answer on.
        Entry(version: 16, applies: { _, role in role != .minion }, text: MateSession.relayAgentQuestions
              + " This replaces the old rule of sending the user to T3 to answer."),
        Entry(version: 16, applies: { _, role in role == .minion },
              text: "**Agents' questions go to the captain.** When a card's agent asks the user something, Clawban now sends "
                  + "it to the captain, who asks the user and passes their answer on. Don't file it in the Inbox."),
        // Missions keep their plan on a linked canvas; the chat panel is a compact, foldable list.
        Entry(version: 17, applies: { _, role in role != .minion }, text: MateSession.missionCanvas),
        // The user can mention a mission in the chat (@ or ⌘-click): a clawban://mission/<id> link.
        Entry(version: 18, applies: { _, role in role != .minion }, text: MateSession.missionMentions),
        // Any canvas can be drawn as a PNG, for a PR's files, comments or description.
        Entry(version: 19, applies: { _, _ in true }, text: canvasPictures),
        // Missions get their own mates; the board's captain reaches them over the message board.
        Entry(version: 20, applies: { _, role in role != .minion && !role.isMissionMate }, text: missionMates),
        // An agent's answer to a message the captain sent it goes back to the captain, not only to the minion.
        Entry(version: 21, applies: { _, role in role == .mateWithMinion || role == .mate }, text: MateSession.answersToYourMessages),
        Entry(version: 21, applies: { _, role in role == .minion },
              text: "**The captain's own questions.** " + MateSession.minionLeavesMateAnswers),
        // Captains brief the user in chat before every decision question (including Inbox items), so they can answer cold.
        Entry(version: 22, applies: { _, role in role == .mate || role == .mateWithMinion }, text: MateSession.decisionBrief),
        // The board's main canvas is shown beside the Board chat in the Shipping Yard, so it has to stay current.
        Entry(version: 23, applies: { _, role in role == .mate || role == .mateWithMinion }, text: MateSession.boardCanvas),
        // The board's mate is now the captain; the threads that run missions are the mates.
        Entry(version: 24, applies: { _, role in role == .mate || role == .mateWithMinion }, text: renamedForCaptain),
        Entry(version: 24, applies: { _, role in role == .minion }, text: renamedForCaptainMinion),
        Entry(version: 24, applies: { _, role in role.isMissionMate }, text: renamedForCaptainMissionMate),
        // Mates delete canvases that stopped being useful instead of letting them pile up.
        Entry(version: 25, applies: { _, _ in true }, text: MateSession.canvasTidying),
        // Mission stage DAGs (`deps`, `write_scopes`, `size`), automatic Waves, and 1-Continue-per-Wave parallel handoffs.
        // Newly launched Rex coordinators also pick up the updated prompt automatically from `MateSession.missions`.
        Entry(version: 26, applies: { _, role in role != .minion }, text: missionStageDAGAndWaves),
        // 4-lens scoping, immutable AC-1..N chain, frozen plan digests, UI-only human amendments, and brief-drift launch guard.
        Entry(version: 27, applies: { _, role in role != .minion }, text: missionScopingAcceptanceAndAmendments),
        // Revision-bound structured 5-lens plan review, max-severity rollup, disagreement matrix, and minion-board wait gate.
        Entry(version: 28, applies: { _, _ in true }, text: missionFiveLensPlanReview),
    ]

    /// The role a board's coordinator thread plays, or nil when it is neither the board's captain nor its minion.
    static func role(of threadID: String, on board: Board) -> MateSession.Role? {
        if board.minion?.threadID == threadID { return .minion }
        if board.mate?.threadID == threadID { return board.minion == nil ? .mate : .mateWithMinion }
        if let mission = board.mission(withMateThread: threadID) { return .missionMate(mission.id) }
        return nil
    }

    /// What a thread told up to `version` still needs, in order.
    static func pending(since version: Int?, board: Board, role: MateSession.Role) -> [Entry] {
        entries.filter { $0.version > (version ?? 0) && $0.version <= currentVersion && $0.applies(board, role) }
    }

    /// The one message for a thread at `version`, or nil when nothing applies to it (it's then just marked current).
    static func message(since version: Int?, board: Board, role: MateSession.Role) -> String? {
        let all = pending(since: version, board: board, role: role)
        // An entry a later one repeats (v1's drawing rule, rewritten in v4) is sent once, in its newer place.
        let items = all.enumerated().filter { i, e in !all[(i + 1)...].contains { $0.text.contains(e.text) } }.map(\.element)
        guard !items.isEmpty else { return nil }
        let who = role == .minion ? "board's minion" : role.isMissionMate ? "mission's mate" : "board's captain"
        let list = items.enumerated().map { "\($0.offset + 1). \($0.element.text)" }.joined(separator: "\n\n")
        return "[Clawban] Your instructions as this \(who) have been updated. What changed:\n\n" + list
            + "\n\nThese replace anything older in your starting instructions. Reply in one line to confirm."
    }

    // MARK: Version 28

    static let missionFiveLensPlanReview = """
    **Structured 5-lens plan review & revision-bound vetting.** Every `clawban_submit_plan` increments `plan_revision`. \
    When vetting via `clawban_review_plan`, call it with only `mission` first to read `plan_revision`, stage `deps`, \
    `write_scopes`, `scoping`, `acceptance`, and briefs. Then submit `plan_revision`, overall `verdict`, `summary`, \
    structured `lenses` (all 5 unique lenses: `product`, `architecture`, `design`, `devex`, `security` — you may fan out \
    to parallel read-only subagents and synthesize), and optional `disagreements` (max 10) calling out tensions between \
    lenses. `effectiveVerdict` takes the max severity (`blocked > needs_work > pass`) across overall `verdict` and every \
    lens, so a lens rollup can never downgrade `blocked`. Delayed reviews for an older `plan_revision` are refused. \
    On minion boards, primary Approve waits for the current `plan_revision`'s review to complete (with an explicit UI \
    Approve anyway override while pending; `blocked` disables Approve). Legacy flat `{verdict, summary, findings}` remains supported.
    """

    // MARK: Version 27

    static let missionScopingAcceptanceAndAmendments = """
    **4-lens scoping, immutable AC-1..N chain, frozen digests & UI-only amendments.** During Plan, record 4-lens \
    blast-radius `scoping` (`code`, `product_surfaces`, `related_features`, `history` with `covered`/`nothing_found`/`not_searched`) \
    and `acceptance` (`AC-1..N`, unique IDs, all starting `failing`, mapped to valid stages with non-empty `proof_signal`) via \
    `clawban_update_mission` or `clawban_submit_plan`. Human approval freezes `originalPlanDigest` and `effectivePlanDigest`: \
    after freeze, direct `acceptance` edits and detaching frozen stage cards are refused, and `clawban_start_agent` refuses any \
    stage whose `card.notes` drifted from its approved brief. Propose changes via `clawban_update_mission` `{pending_amendment}` \
    (only the user can approve/reject amendments in the Clawban UI, never via MCP) and record gaps via `escapes`. In \
    `clawban_stage_proof`, pass explicit `passing_ac: [{id, evidence, head_sha?}]` (or structured `- [x] AC-N: <evidence>` lines \
    with a pinned `head_sha`) to flip verified ACs to `passing` — generic proof prose never flips ACs automatically.
    """

    // MARK: Version 26

    static let missionStageDAGAndWaves = """
    **Mission stage DAGs, write scopes, and Waves.** `clawban_submit_plan` now accepts optional per-stage `deps` \
    (stage tags like `["S1"]`, or `[]` for Wave 1 roots; omit on all stages for legacy linear order), `write_scopes` \
    (repo-relative globs like `"Sources/Foo/*.swift"` or `"new: Sources/Foo/Bar.swift"`), and `size` (`XS`/`S`/`M`/`L`/`XL`). \
    Clawban validates the DAG (rejecting cycles and overlapping unordered `write_scopes`) and groups stages into Waves \
    automatically. Up to 2 non-overlapping stages can run in parallel in isolated worktrees (`worktree` must not be false; \
    stages without `write_scopes` run serialized). Under "pause after each stage", one Continue authorizes the entire next \
    Wave (`clawban_update_mission` `{continue: "W2"}` or a stage tag in that Wave), dispatching up to 2 ready stages and \
    refilling slots in that Wave as siblings merge without another Continue.
    """

    // MARK: Version 20

    static let missionMates = """
    **Missions have their own mates.** When the user starts planning a mission (or opens an older one's tab), Clawban \
    starts a separate mate thread that owns just that mission: the user talks to it in the mission's tab, so your chat \
    stays free for the rest of the board. That mission mate plans and builds its mission and gets the mission's \
    `[Clawban]` events (the plan's review, stage PRs, checks, answers); you no longer drive those missions yourself. It \
    reports to you with `clawban_post_to_board`, which reaches you as `[Clawban] Mission mate for "<title>": ...`: keep \
    track of it on your canvas and tell the user only what is theirs. Write to a mission's mate with \
    `clawban_tell_mission_mate` {mission, text} (the message board keeps both directions). A mission that has no mate \
    yet is still yours to run. `clawban_board_status` now summarizes each open mission (phase, whether it waits on the \
    user, whether it has its own mate) and the latest messages on the board. You may still call `clawban_review_plan` \
    and `clawban_check_result` on a mission that has its own mate, but its mate normally does.
    """

    // MARK: Version 1

    static let canvas = """
    **Your canvas.** You have your own canvas inside Clawban: an HTML page you publish with `clawban_canvas_publish` \
    {board, html, title?, id?, data?}; pass the same `id` to update it (`clawban_canvas_get`, `clawban_canvas_list` and \
    `clawban_canvas_delete` manage it). Clawban shows it in the captain panel's Canvas tab and inline in the chat. Keep \
    one canvas per board and keep it current after every meaningful change and every `[Clawban]` event: where the \
    project stands, what is running, what is waiting on the user (a short "what I need from you" callout at the top), \
    what is blocked and by what, with a flow or dependency diagram of the plan and small charts. Read live card data \
    from `clawban.board` in the page (it updates itself) instead of copying it in, and write your own analysis and \
    diagrams around it; the tool's description lists the page's helpers. If Grafana is set up, check a query with \
    `clawban_grafana_query` (`clawban_grafana_datasources` lists the sources), then declare it in `data` to show real numbers.
    """

    static let minionSplit = """
    **You and your minion.** This board has a minion: a second thread that runs it day to day. It gets every \
    `[Clawban]` event (agents needing input, PRs opened, merged, green or failing, agents finishing or failing) \
    instead of you, plans and starts work, steers agents and keeps the canvas current, so your chat with the user \
    stays free of board noise. Pass the user's requests, priorities and answers to it with `clawban_tell_minion` \
    rather than driving cards and agents yourself, unless the user asks you to. Its `[Minion]` messages are what the \
    user may need to know, decide or do: tell them only what is really theirs (`clawban_notify_user`, and your \
    canvas's "what I need from you"), answer the minion with `clawban_tell_minion` once they've decided, and drop \
    what isn't theirs. For status questions, call `clawban_board_status` and read the canvas instead of asking the minion.
    """

    // MARK: Version 8

    static let renamedForMate = """
    **You are now the captain.** The board's coordinator thread is called the **captain**, not the master. Everything in \
    your instructions about "the master" means you. The tools are now `clawban_set_mate` and `clawban_tell_mate`, and \
    their arguments `make_me_mate`, `mate_thread_id` and `start_mate`; `clawban_inbox_resolve` takes `by: "captain"`. \
    Messages you send the minion start with `[Captain]`, and your panel in Clawban is the captain panel.
    """

    static let renamedForMinion = """
    **The master is now the captain.** The thread the user talks to is called the board's **captain**, not the master. \
    Put items in the user's Inbox with `clawban_tell_mate` (it replaces `clawban_tell_master`). The captain's messages \
    to you start with `[Captain]`, and answers it settles arrive as `[Captain] Re: …`.
    """

    // MARK: Version 24

    static let renamedForCaptain = """
    **You are the captain, not the mate.** The board's coordinator thread is now called the **captain**: everything in \
    your instructions about "the mate" (the board's, not a mission's) means you, and your panel in Clawban is the captain \
    panel. The threads that run missions are now just **mates**. Messages you send the minion start with `[Captain]`, and \
    answers you settle arrive as `[Captain] Re: …`. Only the names changed: the tools keep their names \
    (`clawban_tell_mate`, `clawban_set_mate`, `clawban_tell_mission_mate`) and `clawban_inbox_resolve` takes `by: "captain"` \
    (`"mate"` still works).
    """

    static let renamedForCaptainMinion = """
    **The mate is now the captain.** The thread the user talks to is called the board's **captain** now. Put items in the \
    user's Inbox with `clawban_tell_mate` (same tool, new name for who reads it). The captain's messages to you start with \
    `[Captain]`, and answers it settles arrive as `[Captain] Re: …`.
    """

    static let renamedForCaptainMissionMate = """
    **The board's mate is now its captain.** What your instructions call the board's mate is now the board's **captain**, \
    and its messages reach you as `[Board captain]`. You are still the mate of your mission. The tools keep their names \
    (`clawban_post_to_board`, `clawban_tell_mate`).
    """

    // MARK: Version 10

    static let themedCanvases = """
    **Canvases follow the user's theme, light or dark.** Canvas and Inbox pages used to be dark only; now they take \
    the user's theme, which may be light. Never hardcode text or background colors (no white or near-white text, no \
    dark panels): use the CSS variables (`--text`, `--dim`, `--panel`, `--line`, `--green`, …) and the classes. If a \
    canvas you drew earlier hardcodes them, republish it with the variables the next time you update it.
    """

    static let canvasOrganizing = """
    **Canvas descriptions and favorites.** `clawban_canvas_publish` and `clawban_sketch` take `description` (one line \
    on what the canvas is for, shown under its tab) and `favorite` (true for a main canvas that represents the whole \
    project or board, such as its plan and status page). Clawban lists favorites first, then the newest. Give every new \
    canvas a description, and favorite the one or two canvases that represent the project, never one-off sketches. \
    Leaving them out of an update keeps them; `clawban_canvas_list` shows both. Next time you update an existing \
    canvas, add its description, and favorite your main status canvas.
    """

    // MARK: Version 19

    static let canvasPictures = """
    **Canvases as pictures, for PRs.** `clawban_canvas_png` {board?, id?, selector?, width?, scale?, theme?, path?, pr?, \
    placement?, caption?, alt?} draws a canvas exactly as the user sees it (live board data and Grafana charts included) \
    as a PNG, or just the part `selector` names ("#plan", ".kpi", "svg", "table"). Use it whenever a picture would \
    help a PR's reader: a diagram of what changed, a status page, a chart, a before and after. `theme: "light"` reads \
    best on GitHub. Three ways to get it onto a PR: (1) as a file: pass `path` (an absolute .png inside the worktree, \
    e.g. `docs/img/plan.png`), then commit it and link it relatively; (2) as an image in a comment or the description: \
    pass `pr` (URL or owner/repo#12) and `placement: "comment"` (default) or `"description"`, plus an optional \
    `caption`; Clawban stores it on the repo's `clawban-assets` branch and the PR shows it inline; (3) just the file, \
    to look at it or attach it yourself. It returns the file's path and the markdown to reuse. Card agents can call it \
    too (with `clawban_canvas_list` to find a canvas id), so when you send an agent to open a PR, you can tell it to \
    show its work this way. Don't post a picture to a PR the user didn't ask you to work on.
    """

    // MARK: Version 11

    /// The ask-with-options rule, plus the change from before: the options used to go in the notification.
    static let askWithOptions = MateSession.askWithOptions + " Until now you put the options in the "
        + "`clawban_notify_user` message; now the notification just says what you're asking, and the options go in the picker."
}
