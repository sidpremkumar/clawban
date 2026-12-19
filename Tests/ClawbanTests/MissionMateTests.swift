import XCTest
@testable import Clawban

/// A mission's own mate (docs/missions.md): the prompt, the message board between it and the board's captain, and how the
/// mission tools and messages route to it.
@MainActor
final class MissionMateTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-mmate-\(UUID())/store.json")
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    final class Sent { var items: [(thread: String, text: String)] = [] }

    private let boardMate = ToolContext(t3ThreadID: "mate-1")
    private let offlineMate = ToolContext(t3ThreadID: "mm-offline")
    private let searchMate = ToolContext(t3ThreadID: "mm-search")

    /// A board with a captain, a minion and two open missions, each with its own mate. Returns the missions in order.
    private func setup(minion: Bool = true) -> (AppStore, Board, ToolRouter, Sent, Mission, Mission) {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Trailhead", columns: Board.personalColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        if minion { store.setMinion(MateLink(threadID: "minion-1"), for: b.id) }
        var a = Mission(title: "Offline mode", goal: "Saved trails work offline")
        a.phase = .planning
        a.notes = "Keep the cache small"
        a.decisions = [MissionDecision(number: 1, question: "When do edits sync?", answer: "When back online")]
        a.mate = MateLink(threadID: "mm-offline")
        var s = Mission(title: "Search overhaul", goal: "Faster trail search")
        s.phase = .planning
        s.mate = MateLink(threadID: "mm-search")
        store.updateMissions(boardID: b.id) { $0 = [a, s] }
        let router = ToolRouter(store: store, linear: nil, agents: AgentMonitor(store: store))
        let sent = Sent()
        router.t3Send = { sent.items.append(($0, $1)) }
        return (store, store.board(b.id)!, router, sent, a, s)
    }

    // MARK: Model

    func testOldStoresWithoutMateOrMessagesDecode() throws {
        let m = try JSONDecoder().decode(Mission.self, from: Data(#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g"}"#.utf8))
        XCTAssertNil(m.mate)
        let board = Board(name: "B", columns: Board.personalColumns())
        let data = try JSONEncoder().encode(board)
        let object = try XCTUnwrap(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        XCTAssertNil(object["mateMessages"], "Nothing written until there is a message")
        let back = try JSONDecoder().decode(Board.self, from: data)
        XCTAssertNil(back.mateMessages)
        XCTAssertTrue(back.allMissions.isEmpty)
    }

    func testMissionMateAndMessagesSurviveASaveAndReload() throws {
        let (store, b, _, _, a, _) = setup()
        store.appendMateMessage(MateMessage(from: MateMessage.missionMate(a.title), missionID: a.id, to: MateMessage.boardMate, text: "Plan is up"), to: b.id)
        store.saveNow()
        let reloaded = AppStore(fileURL: fileURL)
        let board = try XCTUnwrap(reloaded.board(b.id))
        XCTAssertEqual(board.allMissions.first?.mate?.threadID, "mm-offline")
        XCTAssertEqual(board.mateMessages?.map(\.text), ["Plan is up"])
    }

    func testTheMessageBoardKeepsTheNewest() {
        var board = Board(name: "B", columns: Board.personalColumns())
        for i in 0..<(MateMessage.keep + 5) { board.appendMateMessage(MateMessage(from: MateMessage.user, text: "n\(i)")) }
        XCTAssertEqual(board.mateMessages?.count, MateMessage.keep)
        XCTAssertEqual(board.mateMessages?.last?.text, "n\(MateMessage.keep + 4)")
        XCTAssertEqual(board.mateMessages?.first?.text, "n5")
    }

    func testMissionMatesAreCoordinatorsWhileTheMissionIsOpen() {
        let (store, b, _, _, a, _) = setup()
        XCTAssertTrue(b.isCoordinator("mm-offline"))
        XCTAssertTrue(b.isCoordinator("mate-1") && b.isCoordinator("minion-1"))
        XCTAssertEqual(b.coordinatorThreadIDs, ["mate-1", "minion-1", "mm-offline", "mm-search"])
        XCTAssertEqual(b.mission(withMateThread: "mm-search")?.title, "Search overhaul")
        XCTAssertNil(b.mission(withMateThread: "mate-1"))
        store.updateMissions(boardID: b.id) { list in list[list.firstIndex { $0.id == a.id }!].phase = .done }
        let after = store.board(b.id)!
        XCTAssertFalse(after.isCoordinator("mm-offline"), "A finished mission's mate is no longer a coordinator")
        XCTAssertNil(after.mission(withMateThread: "mm-offline"))
    }

    func testMateUpdatesResolveAMissionMatesRole() {
        let (_, b, _, _, a, s) = setup()
        XCTAssertEqual(MateUpdates.role(of: "mm-offline", on: b), .missionMate(a.id))
        XCTAssertEqual(MateUpdates.role(of: "mm-search", on: b), .missionMate(s.id))
        XCTAssertEqual(MateUpdates.role(of: "mate-1", on: b), .mateWithMinion)
        XCTAssertTrue(MateUpdates.pending(since: MateUpdates.currentVersion, board: b, role: .missionMate(a.id)).isEmpty,
                       "A mission mate starts with the current instructions, so older changes never reach it")
        XCTAssertTrue(MateUpdates.pending(since: 18, board: b, role: .mate).contains { $0.version == 20 })
        XCTAssertFalse(MateUpdates.pending(since: 18, board: b, role: .minion).contains { $0.version == 20 })
        XCTAssertTrue(MateUpdates.missionMates.contains("clawban_post_to_board") && MateUpdates.missionMates.contains("clawban_tell_mission_mate"))
    }

    func testInstructionsVersionIsStampedOnMissionMates() {
        let (store, b, _, _, _, _) = setup()
        store.setInstructionsVersion(7, threadID: "mm-search", boardID: b.id)
        XCTAssertEqual(store.board(b.id)?.allMissions.last?.mate?.instructionsVersion, 7)
        XCTAssertNil(store.board(b.id)?.allMissions.first?.mate?.instructionsVersion)
    }

    // MARK: Prompt

    func testThePromptCoversItsOwnMissionAndNotAnother() {
        let (_, b, _, _, a, s) = setup()
        for prompt in [MateSession.prompt(for: b, role: .missionMate(a.id)), MateSession.missionMatePrompt(for: b, mission: a)] {
            XCTAssertTrue(prompt.contains("Offline mode") && prompt.contains(a.id.uuidString), prompt)
            XCTAssertTrue(prompt.contains("Saved trails work offline") && prompt.contains("When back online"))
            XCTAssertTrue(prompt.contains("Keep the cache small"))
            XCTAssertFalse(prompt.contains("Search overhaul") || prompt.contains(s.id.uuidString), "Only its own mission")
            XCTAssertFalse(prompt.contains("Faster trail search"))
            XCTAssertTrue(prompt.contains("clawban_post_to_board") && prompt.contains("clawban_mission_ask"))
            XCTAssertTrue(prompt.contains("never message the board's minion") || prompt.contains("never message"))
            XCTAssertTrue(prompt.contains("clawban://mission/\(a.id.uuidString)"))
        }
    }

    func testAMissionMateWithAMissingMissionGetsTheBoardMatePrompt() {
        let (_, b, _, _, _, _) = setup()
        XCTAssertEqual(MateSession.prompt(for: b, role: .missionMate(UUID())), MateSession.prompt(for: b))
    }

    func testTheHandoffPromptBriefsFromTheMissionsState() {
        var (_, b, _, _, a, _) = setup()
        a.phase = .build
        a.plan = "Cache first, then the banner"
        a.canvasID = "canvas-9"
        a.stages = [MissionStage(title: "Cache", brief: "b"), MissionStage(title: "Banner", brief: "b")]
        b.missions = [a]
        let handoff = MateSession.missionMatePrompt(for: b, mission: a, handoff: true)
        XCTAssertTrue(handoff.contains("taking this mission over"))
        XCTAssertTrue(handoff.contains("Phase: Build") && handoff.contains("Cache first, then the banner"))
        XCTAssertTrue(handoff.contains("S1 Cache") && handoff.contains("S2 Banner") && handoff.contains("canvas-9"))
        XCTAssertFalse(MateSession.missionMatePrompt(for: b, mission: a).contains("taking this mission over"))
    }

    func testRexMissionMateGetsTheSamePrompt() {
        var (_, b, _, _, a, _) = setup()
        b.rex = RexWorkspaceLink(repoPath: "/tmp/repo", repoTitle: "repo")
        a.phase = .planning
        let p = MateSession.prompt(for: b, role: .missionMate(a.id))
        XCTAssertTrue(p.contains("Offline mode") && p.contains("Rex terminal panes"), p)
    }

    // MARK: Starting

    final class Starts { var calls: [(project: String, title: String, prompt: String)] = [] }

    private func starter(_ starts: Starts) -> MateSession.ThreadStarter {
        { project, title, prompt, _ in
            starts.calls.append((project, title, prompt))
            return (id: "mm-new-\(starts.calls.count)", link: nil)
        }
    }

    private func t3Board(missionMate: Bool) -> (AppStore, Board, Mission) {
        let store = AppStore(fileURL: fileURL)
        var b = Board(name: "Eng", columns: Board.personalColumns())
        b.t3 = T3Link(projectID: "p-1", projectTitle: "repo", workspaceRoot: "/nonexistent/repo")
        let added = store.addBoard(b)
        store.setMate(MateLink(threadID: "mate-1"), for: added.id)
        var m = Mission(title: "Offline mode", goal: "Saved trails work offline")
        m.phase = .planning
        m.notes = "N1"
        store.updateMissions(boardID: added.id) { $0 = [m] }
        return (store, store.board(added.id)!, m)
    }

    func testStartingAMissionMateStoresItsLink() async throws {
        let (store, b, m) = t3Board(missionMate: false)
        let starts = Starts()
        let sent = Sent()
        let link = try await MateSession.startMissionMate(boardID: b.id, missionID: m.id, store: store, startThread: starter(starts),
                                                          send: { sent.items.append(($0.threadID, $1)) })
        XCTAssertEqual(link.threadID, "mm-new-1")
        XCTAssertEqual(starts.calls.count, 1)
        XCTAssertEqual(starts.calls[0].project, "p-1")
        XCTAssertTrue(starts.calls[0].title.contains("Offline mode"), starts.calls[0].title)
        XCTAssertTrue(starts.calls[0].prompt.contains("You are the **mission mate**"))
        let stored = try XCTUnwrap(store.board(b.id)?.allMissions.first?.mate)
        XCTAssertEqual(stored.threadID, "mm-new-1")
        XCTAssertEqual(stored.instructionsVersion, MateUpdates.currentVersion)
        XCTAssertTrue(store.board(b.id)!.isCoordinator("mm-new-1"))
        XCTAssertTrue(sent.items.isEmpty, "A fresh mission has nothing to hand over")
        XCTAssertNil(store.board(b.id)?.mateMessages)
    }

    func testAHandoffBriefsTheNewMateAndTellsTheBoardMate() async throws {
        let (store, b, m) = t3Board(missionMate: false)
        let starts = Starts()
        let sent = Sent()
        _ = try await MateSession.startMissionMate(boardID: b.id, missionID: m.id, store: store, handoff: true, startThread: starter(starts),
                                                   send: { sent.items.append(($0.threadID, $1)) })
        XCTAssertTrue(starts.calls[0].prompt.contains("taking this mission over") && starts.calls[0].prompt.contains("N1"))
        let told = try XCTUnwrap(sent.items.first)
        XCTAssertEqual(told.thread, "mate-1")
        XCTAssertTrue(told.text.contains("Offline mode") && told.text.contains("own mate"), told.text)
        let note = try XCTUnwrap(store.board(b.id)?.mateMessages?.first)
        XCTAssertEqual(note.missionID, m.id)
        XCTAssertEqual(note.to, MateMessage.missionMate("Offline mode"))
    }

    func testAMissionThatVanishedCantGetAMate() async {
        let (store, b, _) = t3Board(missionMate: false)
        let starts = Starts()
        do {
            _ = try await MateSession.startMissionMate(boardID: b.id, missionID: UUID(), store: store, startThread: starter(starts))
            XCTFail("Expected an error")
        } catch {
            XCTAssertTrue(starts.calls.isEmpty)
        }
    }

    // MARK: post_to_board

    func testAMissionMatePostsToTheBoardMate() async throws {
        let (store, b, r, sent, a, _) = setup()
        let res = await r.call(name: "clawban_post_to_board", arguments: ["text": "  Stage 1 is done  "], context: offlineMate)
        XCTAssertFalse(res.isError, res.text)
        let note = try XCTUnwrap(store.board(b.id)?.mateMessages?.last)
        XCTAssertEqual(note.from, MateMessage.missionMate("Offline mode"))
        XCTAssertEqual(note.to, MateMessage.boardMate)
        XCTAssertEqual(note.missionID, a.id)
        XCTAssertEqual(note.text, "Stage 1 is done")
        let msg = try XCTUnwrap(sent.items.last)
        XCTAssertEqual(msg.thread, "mate-1", "The board's captain gets it, not the minion")
        XCTAssertTrue(msg.text.contains("Offline mode") && msg.text.contains("Stage 1 is done"), msg.text)
    }

    func testPostToBoardIsOnlyForMissionMatesAndNeedsText() async {
        let (store, b, r, sent, _, _) = setup()
        for ctx in [boardMate, ToolContext(t3ThreadID: "minion-1"), ToolContext(t3ThreadID: "card-agent")] {
            let res = await r.call(name: "clawban_post_to_board", arguments: ["text": "hi", "board": "Trailhead"], context: ctx)
            XCTAssertTrue(res.isError, "\(ctx.t3ThreadID ?? "")")
        }
        let blank = await r.call(name: "clawban_post_to_board", arguments: ["text": "   "], context: offlineMate)
        XCTAssertTrue(blank.isError)
        XCTAssertNil(store.board(b.id)?.mateMessages)
        XCTAssertTrue(sent.items.isEmpty)
    }

    func testAPostIsKeptEvenWhenTheBoardMateCantBeReached() async throws {
        let (store, b, r, _, _, _) = setup()
        r.t3Send = { _, _ in throw MissionMateSendFailed() }
        let res = await r.call(name: "clawban_post_to_board", arguments: ["text": "blocked on D2"], context: offlineMate)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertEqual(store.board(b.id)?.mateMessages?.count, 1)
        XCTAssertTrue(res.text.contains("couldn't reach"), res.text)
    }

    func testPostsAreTruncated() async throws {
        let (store, b, r, _, _, _) = setup()
        _ = await r.call(name: "clawban_post_to_board", arguments: ["text": String(repeating: "x", count: MateMessage.textLimit + 500)], context: offlineMate)
        XCTAssertEqual(store.board(b.id)?.mateMessages?.last?.text.count, MateMessage.textLimit)
    }

    // MARK: tell_mission_mate

    func testTheBoardMateTellsAMissionMate() async throws {
        let (store, b, r, sent, a, _) = setup()
        let res = await r.call(name: "clawban_tell_mission_mate", arguments: ["mission": "offline", "text": "Use the shared cache"], context: boardMate)
        XCTAssertFalse(res.isError, res.text)
        let msg = try XCTUnwrap(sent.items.last)
        XCTAssertEqual(msg.thread, "mm-offline")
        XCTAssertTrue(msg.text.contains("Use the shared cache") && msg.text.contains("clawban_post_to_board"), msg.text)
        let note = try XCTUnwrap(store.board(b.id)?.mateMessages?.last)
        XCTAssertEqual(note.from, MateMessage.boardMate)
        XCTAssertEqual(note.to, MateMessage.missionMate("Offline mode"))
        XCTAssertEqual(note.missionID, a.id)
    }

    func testTellMissionMateGating() async throws {
        let (store, b, r, sent, _, _) = setup()
        let args: [String: Any] = ["mission": "offline", "text": "hi", "board": "Trailhead"]
        for ctx in [offlineMate, searchMate, ToolContext(t3ThreadID: "minion-1"), ToolContext(t3ThreadID: "card-agent")] {
            let res = await r.call(name: "clawban_tell_mission_mate", arguments: args, context: ctx)
            XCTAssertTrue(res.isError, "\(ctx.t3ThreadID ?? "")")
        }
        let none = await r.call(name: "clawban_tell_mission_mate", arguments: ["text": "hi"], context: boardMate)
        XCTAssertTrue(none.isError, "Two open missions: which one?")
        let blank = await r.call(name: "clawban_tell_mission_mate", arguments: ["mission": "offline", "text": " "], context: boardMate)
        XCTAssertTrue(blank.isError)
        store.updateMissions(boardID: b.id) { $0[0].mate = nil }
        let noMate = await r.call(name: "clawban_tell_mission_mate", arguments: ["mission": "offline", "text": "hi"], context: boardMate)
        XCTAssertTrue(noMate.isError, "A mission without a captain is the board captain's to run")
        XCTAssertNil(store.board(b.id)?.mateMessages)
        XCTAssertTrue(sent.items.isEmpty)
    }

    // MARK: Mission tools

    func testAMissionMateUsesTheMissionToolsForItsOwnMissionOnly() async throws {
        let (store, b, r, _, a, s) = setup()
        let own = await r.call(name: "clawban_mission_ask", arguments: ["question": "Which edit wins?"], context: offlineMate)
        XCTAssertFalse(own.isError, own.text)
        XCTAssertEqual(store.board(b.id)?.allMissions.first { $0.id == a.id }?.questions.count, 1)

        let other = await r.call(name: "clawban_mission_ask", arguments: ["question": "Q", "mission": s.id.uuidString], context: offlineMate)
        XCTAssertTrue(other.isError, "Not another mission's")
        let update = await r.call(name: "clawban_update_mission", arguments: ["mission": "Search overhaul", "notes": "mine now"], context: offlineMate)
        XCTAssertTrue(update.isError)
        XCTAssertNil(store.board(b.id)?.allMissions.first { $0.id == s.id }?.notes)
        let notes = await r.call(name: "clawban_update_mission", arguments: ["notes": "new notes"], context: offlineMate)
        XCTAssertFalse(notes.isError, notes.text)
        XCTAssertEqual(store.board(b.id)?.allMissions.first { $0.id == a.id }?.notes, "new notes")

        let start = await r.call(name: "clawban_start_mission", arguments: ["goal": "Something new"], context: offlineMate)
        XCTAssertTrue(start.isError, "Only the board's captain proposes missions")
        let tell = await r.call(name: "clawban_tell_minion", arguments: ["message": "hi"], context: offlineMate)
        XCTAssertTrue(tell.isError, "A mission mate never messages the minion")
    }

    func testReviewAndCheckMessagesReachTheMissionsMate() async throws {
        let (store, b, r, sent, a, s) = setup()
        store.updateMissions(boardID: b.id) { list in
            for i in list.indices {
                list[i].phase = .approve
                list[i].stages = [MissionStage(title: "Cache", brief: "brief")]
            }
        }
        let minion = ToolContext(t3ThreadID: "minion-1")
        let review = await r.call(name: "clawban_review_plan", arguments: ["mission": s.id.uuidString, "verdict": "pass", "summary": "Looks right"], context: minion)
        XCTAssertFalse(review.isError, review.text)
        XCTAssertEqual(sent.items.last?.thread, "mm-search", "Not the board's captain")

        store.updateMissions(boardID: b.id) { list in
            let i = list.firstIndex { $0.id == a.id }!
            list[i].phase = .checks
            list[i].ensureChecks()
            for k in list[i].checks.indices { list[i].checks[k].state = .running }
        }
        let check = await r.call(name: "clawban_check_result",
                                 arguments: ["mission": a.id.uuidString, "check": "performance", "result": "fail", "summary": "Slow", "findings": ["S1 slow"]],
                                 context: minion)
        XCTAssertFalse(check.isError, check.text)
        XCTAssertEqual(sent.items.last?.thread, "mm-offline")
        XCTAssertTrue(sent.items.last?.text.contains("FAIL") == true)
    }

    func testAMissionWithoutAMateStillReportsToTheBoardMate() async throws {
        let (store, b, r, sent, a, _) = setup()
        store.updateMissions(boardID: b.id) { list in
            let i = list.firstIndex { $0.id == a.id }!
            list[i].mate = nil
            list[i].phase = .approve
            list[i].stages = [MissionStage(title: "Cache", brief: "brief")]
        }
        let res = await r.call(name: "clawban_review_plan", arguments: ["mission": a.id.uuidString, "verdict": "pass", "summary": "ok"],
                               context: ToolContext(t3ThreadID: "minion-1"))
        XCTAssertFalse(res.isError, res.text)
        XCTAssertEqual(sent.items.last?.thread, "mate-1")
    }

    // MARK: Board status

    func testBoardStatusSummarizesMissionsAndTheMessageBoard() async throws {
        let (store, b, r, _, a, s) = setup()
        store.updateMissions(boardID: b.id) { list in
            list[list.firstIndex { $0.id == s.id }!].mate = nil
            list[list.firstIndex { $0.id == a.id }!].questions = [MissionQuestion(question: "Which edit wins?")]
        }
        for i in 0..<12 {
            store.appendMateMessage(MateMessage(from: MateMessage.missionMate("Offline mode"), missionID: a.id, to: MateMessage.boardMate, text: "note \(i)"), to: b.id)
        }
        let res = await r.call(name: "clawban_board_status", arguments: [:], context: boardMate)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertTrue(res.text.contains("Offline mode") && res.text.contains("waiting on the user") && res.text.contains("has its own mate"), res.text)
        XCTAssertTrue(res.text.contains("Search overhaul") && res.text.contains("no mate of its own"), res.text)
        XCTAssertTrue(res.text.contains("note 11") && res.text.contains("note 2") && !res.text.contains("note 1:") && !res.text.contains("note 0"), "The last 10")
        let data = try XCTUnwrap(res.data as? [String: Any])
        let missions = try XCTUnwrap(data["missions"] as? [[String: Any]])
        XCTAssertEqual(missions.count, 2)
        XCTAssertEqual(missions.first { $0["title"] as? String == "Offline mode" }?["waiting_on_user"] as? Bool, true)
        XCTAssertEqual(missions.first { $0["title"] as? String == "Search overhaul" }?["has_mate"] as? Bool, false)
        XCTAssertEqual((data["messages"] as? [[String: Any]])?.count, 10)
    }

    // MARK: Tools list

    func testTheNewToolsAreListed() {
        let (_, _, r, _, _, _) = setup()
        let names = ToolRouter.tools.compactMap { $0["name"] as? String }
        XCTAssertTrue(names.contains("clawban_post_to_board") && names.contains("clawban_tell_mission_mate"))
    }
}

private struct MissionMateSendFailed: Error {}
