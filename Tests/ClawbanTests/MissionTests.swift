import XCTest
@testable import Clawban

/// Missions (docs/missions.md): the model, the messages to the captain, and the tools it plans with.
@MainActor
final class MissionTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-mission-\(UUID())/store.json")
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    private func setup() -> (AppStore, Board, ToolRouter) {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Trailhead", columns: Board.personalColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        return (store, store.board(b.id)!, ToolRouter(store: store, linear: nil, agents: AgentMonitor(store: store)))
    }

    private let mate = ToolContext(t3ThreadID: "mate-1")

    // MARK: Model

    func testAnswersAreNumberedInTheUsersWords() {
        var m = Mission(title: "Offline", goal: "Saved trails work offline")
        m.phase = .planning
        let q1 = MissionQuestion(question: "Which edit wins?")
        let q2 = MissionQuestion(question: "How many trails?")
        m.questions = [q1, q2]
        let d1 = m.answer(q1.id, with: "  Ask on conflict  ")
        XCTAssertEqual(d1?.tag, "D1")
        XCTAssertEqual(d1?.answer, "Ask on conflict")
        XCTAssertEqual(m.answer(q2.id, with: "50")?.tag, "D2")
        XCTAssertTrue(m.questions.isEmpty)
        XCTAssertNil(m.answer(q1.id, with: "again"), "A question is answered once")
    }

    func testBlankAnswerChangesNothing() {
        var m = Mission(title: "t", goal: "g")
        let q = MissionQuestion(question: "?")
        m.questions = [q]
        XCTAssertNil(m.answer(q.id, with: "   "))
        XCTAssertEqual(m.questions.count, 1)
    }

    func testFindByIdTitleOrTheOnlyOpenMission() {
        let a = Mission(title: "Offline mode", goal: "Saved trails work offline")
        var b = Mission(title: "Search overhaul", goal: "Faster search")
        XCTAssertEqual(Missions.find(nil, in: [a], live: nil)?.id, a.id, "The only open mission")
        XCTAssertNil(Missions.find(nil, in: [a, b], live: nil), "Two open: be specific")
        XCTAssertEqual(Missions.find(nil, in: [a, b], live: b.id)?.id, b.id, "The live one")
        XCTAssertEqual(Missions.find("offline", in: [a, b], live: nil)?.id, a.id)
        XCTAssertEqual(Missions.find(b.id.uuidString, in: [a, b], live: nil)?.id, b.id)
        b.phase = .cancelled
        XCTAssertEqual(Missions.find(nil, in: [a, b], live: nil)?.id, a.id, "A cancelled mission isn't open")
    }

    func testProgressCountsCardsInDoneColumns() {
        let board = Board(name: "B", columns: Board.personalColumns())
        let done = board.column(for: .done)!, todo = board.column(for: .todo)!
        let m = Mission(title: "t", goal: "g")
        var c1 = Card(boardID: board.id, columnID: done.id, title: "a"); c1.missionID = m.id
        var c2 = Card(boardID: board.id, columnID: todo.id, title: "b"); c2.missionID = m.id
        let c3 = Card(boardID: board.id, columnID: done.id, title: "other mission")
        let p = Missions.progress(of: m, cards: [c1, c2, c3], board: board)
        XCTAssertEqual(p.done, 1)
        XCTAssertEqual(p.total, 2)
    }

    func testMessagesCarryWhatTheMateNeeds() {
        var m = Mission(title: "Offline", goal: "Saved trails work offline")
        m.phase = .planning
        m.notes = "TRL-12 first"
        m.decisions = [MissionDecision(number: 1, question: "Which wins?", answer: "Ask on conflict")]
        XCTAssertTrue(Missions.startedMessage(m).contains("don't create cards"))
        let focus = Missions.focusMessage(m, from: Mission(title: "Search", goal: "x"))
        XCTAssertTrue(focus.contains("save where \"Search\" stands"), focus)
        XCTAssertTrue(focus.contains("D1 Ask on conflict"), focus)
        XCTAssertTrue(focus.contains("TRL-12 first"), focus)
        XCTAssertTrue(Missions.answerMessage(m, m.decisions[0]).contains("Decision D1"))
    }

    func testMissionsSurviveASaveAndReload() throws {
        let (store, b, _) = setup()
        var m = Mission(title: "Offline", goal: "g")
        m.phase = .planning
        m.agentDefaults = ["50 trails"]
        store.updateMissions(boardID: b.id) { $0.append(m) }
        store.setLiveMission(m.id, boardID: b.id)
        store.saveNow()
        let reloaded = AppStore(fileURL: fileURL)
        let rb = try XCTUnwrap(reloaded.board(b.id))
        let got = try XCTUnwrap(rb.allMissions.first)
        XCTAssertEqual(rb.allMissions.count, 1)
        XCTAssertEqual(got.id, m.id)
        XCTAssertEqual(got.phase, .planning)
        XCTAssertEqual(got.agentDefaults, ["50 trails"])
        XCTAssertEqual(rb.liveMissionID, m.id)
    }

    // MARK: Tools

    func testStartMissionProposesAndWaitsForTheUser() async throws {
        let (store, b, r) = setup()
        let res = await r.call(name: "clawban_start_mission",
                               arguments: ["goal": "Saved trails work offline", "autonomy": "run_to_end"], context: mate)
        XCTAssertFalse(res.isError, res.text)
        let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(m.phase, .proposed, "Nothing starts until the user says so")
        XCTAssertEqual(m.autonomy, .runToEnd)
        XCTAssertEqual(m.title, "Saved trails work offline")
        let again = await r.call(name: "clawban_start_mission", arguments: ["goal": "saved trails work offline!"], context: mate)
        XCTAssertFalse(again.isError)
        XCTAssertEqual(store.board(b.id)?.allMissions.count, 1, "The same goal isn't proposed twice")
    }

    func testPublishingWithAMissionMakesItTheMissionsCanvas() async throws {
        let (store, b, r) = setup()
        _ = await r.call(name: "clawban_start_mission", arguments: ["goal": "Saved trails work offline"], context: mate)
        let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        let res = await r.call(name: "clawban_canvas_publish",
                               arguments: ["title": "Offline plan", "description": "The mission's plan", "html": "<p>plan</p>",
                                           "mission": "saved trails work offline"], context: mate)
        XCTAssertFalse(res.isError, res.text)
        let canvasID = try XCTUnwrap((res.data as? [String: Any])?["id"] as? String)
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.canvasID, canvasID)
        XCTAssertTrue(res.text.contains("canvas of mission"), res.text)
        XCTAssertEqual(ToolRouter.missionInfo(store.board(b.id)!.allMissions.first!)["canvas"] as? String, canvasID)

        // An unknown mission links nothing and says so.
        let other = await r.call(name: "clawban_canvas_publish",
                                 arguments: ["title": "x", "description": "x", "html": "<p>x</p>", "mission": "nope"], context: mate)
        XCTAssertFalse(other.isError)
        XCTAssertTrue(other.text.contains("No mission \"nope\""), other.text)
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.canvasID, canvasID)
        XCTAssertTrue(Missions.canvasRequest(m).contains("clawban_canvas_publish"))
    }

    func testMissionCanvasAndFoldedPanelSurviveASaveAndOldDataLoads() throws {
        var m = Mission(title: "T", goal: "G")
        m.canvasID = "c-1"
        let back = try JSONDecoder().decode(Mission.self, from: JSONEncoder().encode(m))
        XCTAssertEqual(back.canvasID, "c-1")
        let old = try JSONDecoder().decode(Mission.self, from: Data(#"{"title":"T","goal":"G"}"#.utf8))
        XCTAssertNil(old.canvasID)

        var state = MatePanelState()
        state.missionCollapsed = true
        state.canvasID = "c-1"
        let saved = try JSONDecoder().decode(MatePanelState.self, from: JSONEncoder().encode(state))
        XCTAssertTrue(saved.missionCollapsed)
        XCTAssertEqual(saved.canvasID, "c-1")
        let older = try JSONDecoder().decode(MatePanelState.self, from: Data(#"{"isOpen":true}"#.utf8))
        XCTAssertFalse(older.missionCollapsed)
        XCTAssertNil(older.canvasID)
    }

    func testOnlyTheMateProposes() async {
        let (store, b, r) = setup()
        let res = await r.call(name: "clawban_start_mission", arguments: ["goal": "x", "board": "Trailhead"],
                               context: ToolContext(t3ThreadID: "some-card-agent"))
        XCTAssertTrue(res.isError)
        XCTAssertEqual(store.board(b.id)?.allMissions, [])
    }

    func testAskNeedsPlanningAndIsCapped() async throws {
        let (store, b, r) = setup()
        _ = await r.call(name: "clawban_start_mission", arguments: ["goal": "Saved trails work offline"], context: mate)
        let early = await r.call(name: "clawban_mission_ask", arguments: ["question": "Which edit wins?"], context: mate)
        XCTAssertTrue(early.isError, "Not before the user starts planning")

        store.updateMissions(boardID: b.id) { $0[0].phase = .planning }
        let ok = await r.call(name: "clawban_mission_ask",
                              arguments: ["question": "Which edit wins?", "options": ["Last write", "Ask", "Merge", "Other", "Fifth"],
                                          "blocks": "TRL-12"], context: mate)
        XCTAssertFalse(ok.isError, ok.text)
        let q = try XCTUnwrap(store.board(b.id)?.allMissions[0].questions.first)
        XCTAssertEqual(q.options.count, Missions.maxOptions)
        XCTAssertEqual(q.blocks, "TRL-12")

        let dup = await r.call(name: "clawban_mission_ask", arguments: ["question": "which edit wins"], context: mate)
        XCTAssertFalse(dup.isError)
        XCTAssertEqual(store.board(b.id)?.allMissions[0].questions.count, 1)
        for i in 0..<5 { _ = await r.call(name: "clawban_mission_ask", arguments: ["question": "Q\(i)"], context: mate) }
        XCTAssertEqual(store.board(b.id)?.allMissions[0].questions.count, Missions.pendingQuestionLimit)
    }

    func testUpdateSetsValidatesAndClearsTheMissionsBaseBranch() async throws {
        let (store, b, r) = setup()
        _ = await r.call(name: "clawban_start_mission", arguments: ["goal": "Saved trails work offline"], context: mate)
        func base() -> String? { store.board(b.id)?.allMissions.first?.baseBranch }
        XCTAssertNil(base())

        let set = await r.call(name: "clawban_update_mission", arguments: ["base_branch": " feat/offline-trails "], context: mate)
        XCTAssertFalse(set.isError, set.text)
        XCTAssertEqual(base(), "feat/offline-trails")
        let read = await r.call(name: "clawban_update_mission", arguments: [:], context: mate)
        XCTAssertTrue(read.text.contains("feat/offline-trails"), read.text)

        for bad in ["--upload-pack=x", "a b", "feat/..x"] {
            let res = await r.call(name: "clawban_update_mission", arguments: ["base_branch": bad], context: mate)
            XCTAssertTrue(res.isError, "\(bad) must be refused")
            XCTAssertEqual(base(), "feat/offline-trails", "A refused name changes nothing")
        }

        let cleared = await r.call(name: "clawban_update_mission", arguments: ["base_branch": ""], context: mate)
        XCTAssertFalse(cleared.isError, cleared.text)
        XCTAssertNil(base())
    }

    func testAMissionSavedBeforeBaseBranchStillDecodesAndTheFieldRoundTrips() throws {
        let old = try JSONDecoder().decode(Mission.self, from: Data(#"{"title":"Offline","goal":"Works offline"}"#.utf8))
        XCTAssertNil(old.baseBranch)
        var m = old
        m.baseBranch = "feat/x"
        let back = try JSONDecoder().decode(Mission.self, from: JSONEncoder().encode(m))
        XCTAssertEqual(back.baseBranch, "feat/x")
    }

    func testUpdateKeepsNotesDefaultsAndCards() async throws {
        let (store, b, r) = setup()
        _ = await r.call(name: "clawban_start_mission", arguments: ["goal": "Saved trails work offline"], context: mate)
        let col = try XCTUnwrap(b.column(for: .todo))
        let card = try XCTUnwrap(store.addCard(title: "Offline storage", boardID: b.id, columnID: col.id))
        let res = await r.call(name: "clawban_update_mission",
                               arguments: ["notes": "TRL-12 first", "agent_defaults": ["50 trails", "Wi-Fi only"], "add_cards": ["Offline storage"]],
                               context: mate)
        XCTAssertFalse(res.isError, res.text)
        let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(m.notes, "TRL-12 first")
        XCTAssertEqual(m.agentDefaults, ["50 trails", "Wi-Fi only"])
        XCTAssertEqual(store.data.cards.first { $0.id == card.id }?.missionID, m.id)
        XCTAssertTrue(m.decisions.isEmpty, "The captain can't write the user's decisions")

        let read = await r.call(name: "clawban_update_mission", arguments: [:], context: mate)
        XCTAssertTrue(read.text.contains("Saved trails work offline"), read.text)
    }

    func testACardBelongsToOneMission() async throws {
        let (store, b, r) = setup()
        var a = Mission(title: "Offline", goal: "Saved trails work offline"); a.phase = .planning
        var c = Mission(title: "Search", goal: "Faster search"); c.phase = .planning
        store.updateMissions(boardID: b.id) { $0 = [a, c] }
        let col = try XCTUnwrap(b.column(for: .todo))
        let card = try XCTUnwrap(store.addCard(title: "Shared", boardID: b.id, columnID: col.id))
        let first = await r.call(name: "clawban_update_mission", arguments: ["mission": "Offline", "add_cards": ["Shared"]], context: mate)
        XCTAssertFalse(first.isError, first.text)
        let second = await r.call(name: "clawban_update_mission", arguments: ["mission": "Search", "add_cards": ["Shared"]], context: mate)
        XCTAssertTrue(second.isError, "Already in another open mission")
        XCTAssertEqual(store.data.cards.first { $0.id == card.id }?.missionID, a.id)
    }

    // MARK: Approve

    final class Sent { var items: [(thread: String, text: String)] = [] }

    private static let goodBrief = "**Goal** Store saved trails on the device so they open offline.\n**Context** Mission Offline mode, D1.\n"
        + "**Steps** 1. Add TrailCache in Sources/Trails/TrailCache.swift. 2. Write each saved trail to it on save. "
        + "3. Read from it when the network is down.\n**Done when**\n- [ ] A saved trail opens in airplane mode\n"
        + "**Verify** Run the app, save a trail, turn on airplane mode, open it.\n**Out of scope** Sync.\n"
        + "**Proof** Run the app, save a trail, go offline, open it; save a screenshot of the trail open to /tmp/offline.png."

    private func planning(minion: Bool) -> (AppStore, Board, ToolRouter, Sent, Mission) {
        let (store, b, r) = setup()
        if minion { store.setMinion(MateLink(threadID: "minion-1"), for: b.id) }
        let sent = Sent()
        r.t3Send = { sent.items.append(($0, $1)) }
        var m = Mission(title: "Offline mode", goal: "Saved trails work offline")
        m.phase = .planning
        m.decisions = [MissionDecision(number: 1, question: "When do edits sync?", answer: "When back online")]
        store.updateMissions(boardID: b.id) { $0 = [m] }
        return (store, store.board(b.id)!, r, sent, m)
    }

    private func submit(_ r: ToolRouter, stages: Int = 2) async -> ToolResult {
        await r.call(name: "clawban_submit_plan", arguments: [
            "summary": "Cache first (D1), then the offline banner.",
            "stages": (1...stages).map { ["title": "Stage \($0)", "brief": Self.goodBrief] },
            "agent_defaults": ["50 trails"],
        ], context: mate)
    }

    func testSubmitPlanWaitsForApprovalAndAsksTheMinionToVet() async throws {
        let (store, b, r, sent, _) = planning(minion: true)
        let res = await submit(r)
        XCTAssertFalse(res.isError, res.text)
        let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(m.phase, .approve)
        XCTAssertEqual(m.stages.map(\.title), ["Stage 1", "Stage 2"])
        XCTAssertEqual(m.agentDefaults, ["50 trails"])
        XCTAssertNotNil(m.reviewRequestedAt)
        XCTAssertTrue(store.data.cards.filter { $0.boardID == b.id }.isEmpty, "No cards before the user approves")
        let vet = try XCTUnwrap(sent.items.first)
        XCTAssertEqual(vet.thread, "minion-1")
        XCTAssertTrue(vet.text.contains("S1 Stage 1") && vet.text.contains("D1 When back online"), vet.text)
    }

    func testSubmitPlanRefusesThinBriefsPendingQuestionsAndTheWrongPhase() async throws {
        let (store, b, r, _, _) = planning(minion: false)
        let thin = await r.call(name: "clawban_submit_plan",
                                arguments: ["summary": "s", "stages": [["title": "Do it", "brief": "fix it"]]], context: mate)
        XCTAssertTrue(thin.isError)
        XCTAssertTrue(thin.text.contains("S1"), thin.text)

        store.updateMissions(boardID: b.id) { $0[0].questions = [MissionQuestion(question: "Which edit wins?")] }
        let waiting = await submit(r)
        XCTAssertTrue(waiting.isError, "Decisions first")

        store.updateMissions(boardID: b.id) { $0[0].questions = []; $0[0].phase = .build }
        let late = await submit(r)
        XCTAssertTrue(late.isError, "Already approved")
        let tooMany = await submit(r, stages: Missions.maxStages + 1)
        XCTAssertTrue(tooMany.isError)
    }

    func testWithoutAMinionTheMateIsToldToVetIt() async throws {
        let (store, b, r, sent, _) = planning(minion: false)
        let res = await submit(r)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertTrue(res.text.contains("vet it yourself"), res.text)
        XCTAssertTrue(sent.items.isEmpty)
        XCTAssertNil(store.board(b.id)?.allMissions.first?.reviewRequestedAt)
    }

    func testMinionReadsThePlanThenRecordsAVerdictTheMateHears() async throws {
        let (store, b, r, sent, _) = planning(minion: true)
        _ = await submit(r)
        let minion = ToolContext(t3ThreadID: "minion-1")
        let read = await r.call(name: "clawban_review_plan", arguments: [:], context: minion)
        XCTAssertFalse(read.isError, read.text)
        XCTAssertTrue(read.text.contains("TrailCache.swift"), "The read includes every brief")

        let res = await r.call(name: "clawban_review_plan", arguments: [
            "verdict": "needs_work", "summary": "S2 lacks an error state.", "findings": ["S2: what shows offline with no cache?"],
        ], context: minion)
        XCTAssertFalse(res.isError, res.text)
        let review = try XCTUnwrap(store.board(b.id)?.allMissions.first?.review)
        XCTAssertEqual(review.verdict, .needsWork)
        XCTAssertEqual(review.by, "minion")
        XCTAssertEqual(review.findings, ["S2: what shows offline with no cache?"])
        let toMate = try XCTUnwrap(sent.items.last)
        XCTAssertEqual(toMate.thread, "mate-1")
        XCTAssertTrue(toMate.text.contains("NEEDS WORK"), toMate.text)

        let stranger = await r.call(name: "clawban_review_plan", arguments: ["verdict": "pass", "summary": "ok", "board": "Trailhead"],
                                    context: ToolContext(t3ThreadID: "card-agent"))
        XCTAssertTrue(stranger.isError, "Only the board's minion or captain vets")
        let bad = await r.call(name: "clawban_review_plan", arguments: ["verdict": "maybe", "summary": "?"], context: minion)
        XCTAssertTrue(bad.isError)
    }

    func testResubmittingClearsTheOldVerdict() async throws {
        let (store, b, r, _, _) = planning(minion: true)
        _ = await submit(r)
        store.updateMissions(boardID: b.id) { $0[0].review = MissionReview(verdict: .blocked, summary: "wrong goal", by: "minion") }
        XCTAssertFalse(try XCTUnwrap(store.board(b.id)?.allMissions.first).canApprove, "A blocked plan can't be approved")
        _ = await submit(r, stages: 3)
        let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertNil(m.review)
        XCTAssertEqual(m.stages.count, 3)
        XCTAssertTrue(m.canApprove)
    }

    func testApprovingMakesOneLinkedCardPerStageAndStartsTheBuild() async throws {
        let (store, b, r, _, _) = planning(minion: false)
        _ = await submit(r, stages: 3)
        let id = try XCTUnwrap(store.board(b.id)?.allMissions.first?.id)
        let done = try XCTUnwrap(store.approveMission(id, boardID: b.id))
        XCTAssertEqual(done.mission.phase, .build)
        XCTAssertEqual(done.cards.map(\.title), ["Stage 1", "Stage 2", "Stage 3"])
        let cards = store.data.cards.filter { $0.boardID == b.id }
        XCTAssertEqual(cards.count, 3)
        XCTAssertTrue(cards.allSatisfy { $0.missionID == id && $0.notes == Self.goodBrief && $0.columnID == b.column(for: .todo)?.id })
        XCTAssertEqual(done.mission.stages.compactMap(\.cardID), done.cards.map(\.id), "Each stage knows its card")
        XCTAssertEqual(store.board(b.id)?.liveMissionID, id)
        XCTAssertEqual(Missions.progress(of: done.mission, cards: cards, board: b).total, 3)

        XCTAssertNil(store.approveMission(id, boardID: b.id), "Approving twice makes no more cards")
        XCTAssertEqual(store.data.cards.filter { $0.boardID == b.id }.count, 3)

        let msg = Missions.approvedMessage(done.mission, cards: done.cards)
        XCTAssertTrue(msg.contains("S1 \"Stage 1\"") && msg.contains("S3 \"Stage 3\""), msg)
        XCTAssertTrue(msg.contains("start S1's agent"), "Pause after each stage: one at a time")
        XCTAssertTrue(msg.contains("Never merge"))
    }

    func testKeepPlanningSendsItBackWithoutCards() async throws {
        let (store, b, r, _, _) = planning(minion: true)
        _ = await submit(r)
        let id = try XCTUnwrap(store.board(b.id)?.allMissions.first?.id)
        let back = try XCTUnwrap(store.keepPlanning(id, boardID: b.id))
        XCTAssertEqual(back.phase, .planning)
        XCTAssertNil(back.reviewRequestedAt)
        XCTAssertEqual(back.stages.count, 2, "The captain revises its stages rather than starting over")
        XCTAssertTrue(store.data.cards.filter { $0.boardID == b.id }.isEmpty)
        XCTAssertTrue(Missions.keepPlanningMessage(back, note: "Add an offline banner").contains("Add an offline banner"))
        XCTAssertNil(store.keepPlanning(id, boardID: b.id), "Only from Approve")
    }

    func testOldSavedMissionsStillLoad() throws {
        let json = #"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g","phase":"planning"}"#
        let m = try JSONDecoder().decode(Mission.self, from: Data(json.utf8))
        XCTAssertEqual(m.phase, .planning)
        XCTAssertTrue(m.stages.isEmpty)
        XCTAssertEqual(m.autonomy, .pauseEachStage)
    }

    // MARK: Build

    private final class Recorder: @unchecked Sendable {
        var items: [(thread: String, text: String)] = []
        var notes: [(title: String, body: String, link: DeepLink)] = []
        var failing = false
        struct Down: Error {}
    }

    @MainActor private struct Build {
        let store: AppStore, board: UUID, router: ToolRouter, monitor: AgentMonitor, rec: Recorder, mission: UUID
        var current: Mission { store.board(board)!.allMissions[0] }
        var cards: [Card] { store.cards(in: board) }
        func card(_ i: Int) -> Card { Missions.card(for: current.stages[i], in: cards)! }
        func pr(_ i: Int, _ state: String, status: AgentStatus = .completed) {
            store.setAgent(CardAgent(threadID: "t-\(i)", status: status,
                                     pullRequests: [PullRequestRef(number: 40 + i, url: "https://github.com/demo/trailhead/pull/\(40 + i)", state: state)]),
                           for: card(i).id)
        }
        func deliver() async { await monitor.deliverMissionBuildNotes() }
    }

    /// A 3-stage mission in Build with its cards, and a monitor whose sends are recorded.
    private func building(_ autonomy: MissionAutonomy = .pauseEachStage, minion: Bool = false) async throws -> Build {
        let (store, b, r, _, _) = planning(minion: minion)
        _ = await submit(r, stages: 3)
        let id = try XCTUnwrap(store.board(b.id)?.allMissions.first?.id)
        XCTAssertNotNil(store.approveMission(id, boardID: b.id, overridePendingReview: minion))
        store.updateMissions(boardID: b.id) { $0[0].autonomy = autonomy }
        let rec = Recorder()
        let monitor = AgentMonitor(store: store)
        monitor.sendToThread = { thread, text in
            if rec.failing { throw Recorder.Down() }
            rec.items.append((thread, text))
        }
        monitor.missionNotifier = { title, body, _, link in rec.notes.append((title, body, link)) }
        monitor.now = { Date(timeIntervalSince1970: 2_000_000) }
        return Build(store: store, board: b.id, router: r, monitor: monitor, rec: rec, mission: id)
    }

    func testStageStatusFollowsItsCard() async throws {
        let t = try await building()
        let board = t.store.board(t.board)!
        func statuses() -> [StageStatus] { Missions.statuses(of: t.current, cards: t.cards, board: t.store.board(t.board)!) }
        XCTAssertEqual(statuses(), [.notStarted, .notStarted, .notStarted])
        t.pr(0, "open", status: .running)
        t.store.setAgent(CardAgent(threadID: "t-1", status: .running), for: t.card(1).id)
        XCTAssertEqual(statuses(), [.prOpen, .working, .notStarted])
        t.pr(0, "merged")
        XCTAssertEqual(statuses()[0], .merged)
        t.store.moveCard(t.card(2).id, toRole: .done)
        XCTAssertEqual(statuses()[2], .merged, "A card in Done counts as merged")
        XCTAssertEqual(Missions.pullRequest(of: t.card(0))?.number, 40)
        XCTAssertNil(Missions.pullRequest(of: t.card(1)))
        XCTAssertEqual(Missions.currentStage(of: t.current, cards: t.cards, board: board), 1)
    }

    func testSubmitRefusesBriefsWithoutAProofSection() async throws {
        let (store, b, r, _, _) = planning(minion: false)
        let noProof = String(Self.goodBrief[..<Self.goodBrief.range(of: "**Proof**")!.lowerBound])
        let res = await r.call(name: "clawban_submit_plan", arguments: [
            "summary": "s", "stages": [["title": "A", "brief": Self.goodBrief], ["title": "B", "brief": noProof]]], context: mate)
        XCTAssertTrue(res.isError)
        XCTAssertTrue(res.text.contains("S2") && !res.text.contains("S1,"), res.text)
        XCTAssertTrue(res.text.contains("Proof"))
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.phase, .planning)
        let empty = Self.goodBrief.replacingOccurrences(of: "Run the app, save a trail, go offline, open it; save a screenshot of the trail open to /tmp/offline.png.", with: "")
        XCTAssertFalse(CardBrief.hasProof(empty), "A heading with nothing under it isn't proof")
        XCTAssertTrue(CardBrief.hasProof(Self.goodBrief))
        XCTAssertTrue(CardBrief.hasProof("## Proof\nOpen the app and save a screenshot of the new page to /tmp/x.png\n\n## Verify\nrun tests"))
    }

    func testStageProofIsMateOnlyBuildOnlyAndStored() async throws {
        let t = try await building()
        let args: [String: Any] = ["stage": "S2", "proof": "  Opened the trail, pressed Export; GPX opened. /tmp/s2.png  "]
        let other = await t.router.call(name: "clawban_stage_proof", arguments: args.merging(["board": "Trailhead"]) { a, _ in a },
                                        context: ToolContext(t3ThreadID: "some-card-agent"))
        XCTAssertTrue(other.isError, "Only the captain records proof")
        XCTAssertFalse(t.current.stages[1].hasProof)

        let ok = await t.router.call(name: "clawban_stage_proof", arguments: args, context: mate)
        XCTAssertFalse(ok.isError, ok.text)
        XCTAssertEqual(t.current.stages[1].proof, "Opened the trail, pressed Export; GPX opened. /tmp/s2.png")
        XCTAssertNotNil(t.current.stages[1].provedAt)
        XCTAssertFalse(t.current.stages[0].hasProof)
        XCTAssertTrue(ok.text.contains("pr") || ok.text.contains("proof"), ok.text)

        let byCard = await t.router.call(name: "clawban_stage_proof",
                                         arguments: ["card": t.card(0).id.uuidString, "proof": "Saw it work, /tmp/s1.png"], context: mate)
        XCTAssertFalse(byCard.isError, byCard.text)
        XCTAssertTrue(t.current.stages[0].hasProof)
        let bad = await t.router.call(name: "clawban_stage_proof", arguments: ["stage": "S9", "proof": "x"], context: mate)
        XCTAssertTrue(bad.isError)
        let none = await t.router.call(name: "clawban_stage_proof", arguments: ["proof": "x"], context: mate)
        XCTAssertTrue(none.isError, "Which stage?")

        t.store.updateMissions(boardID: t.board) { $0[0].phase = .planning }
        let early = await t.router.call(name: "clawban_stage_proof", arguments: args, context: mate)
        XCTAssertTrue(early.isError, "Only in Build")
    }

    func testCheckpointIsSentOncePerStageAndPausesTheMate() async throws {
        let t = try await building(.pauseEachStage)
        await t.deliver()
        XCTAssertTrue(t.rec.items.isEmpty, "No PR yet")
        t.pr(0, "open")
        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 1, "Once per stage")
        let text = t.rec.items[0].text
        XCTAssertEqual(t.rec.items[0].thread, "mate-1")
        XCTAssertTrue(text.contains("S1") && text.contains("PR #40") && text.contains("STOP") && text.contains("Continue"), text)
        XCTAssertTrue(text.contains("No proof is recorded") && text.contains("clawban_stage_proof"), text)
        XCTAssertTrue(text.contains("Never merge"))
        XCTAssertNotNil(t.current.stages[0].checkpointAt)
        XCTAssertNil(t.current.stages[1].checkpointAt)

        _ = await t.router.call(name: "clawban_stage_proof", arguments: ["stage": "S2", "proof": "Saw it, /tmp/s2.png"], context: mate)
        t.pr(1, "open")
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 2)
        XCTAssertTrue(t.rec.items[1].text.contains("S2") && t.rec.items[1].text.contains("proof is recorded"), t.rec.items[1].text)
        XCTAssertFalse(t.rec.items[1].text.contains("No proof"))
    }

    func testCheckpointWaitsWhileTheAgentIsStillRunningOrADecisionIsPending() async throws {
        let t = try await building()
        t.pr(0, "open", status: .running)
        await t.deliver()
        XCTAssertTrue(t.rec.items.isEmpty, "Its agent is mid-run")
        t.pr(0, "open")
        t.store.updateMissions(boardID: t.board) { $0[0].questions = [MissionQuestion(question: "Which format?")] }
        await t.deliver()
        XCTAssertTrue(t.rec.items.isEmpty, "A decision waits on the user")
        t.store.updateMissions(boardID: t.board) { $0[0].questions = [] }
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 1)
    }

    func testCheckpointTextDiffersByAutonomy() async throws {
        let pause = try await building(.pauseEachStage), run = try await building(.runToEnd)
        pause.pr(0, "open"); run.pr(0, "open")
        await pause.deliver(); await run.deliver()
        let p = try XCTUnwrap(pause.rec.items.first?.text), r = try XCTUnwrap(run.rec.items.first?.text)
        XCTAssertNotEqual(p, r)
        XCTAssertTrue(p.contains("pause after each stage") && p.contains("STOP"), p)
        XCTAssertTrue(r.contains("run to the end") && r.contains("ready for them to merge") && !r.contains("STOP"), r)
        XCTAssertTrue(r.contains("don't start it yet"), "S2 builds on S1: not before S1 merges")
    }

    func testAPausedStageIsAskedAsAContinueCardWithANotification() async throws {
        let t = try await building(.pauseEachStage)
        func asks() -> [Missions.ContinueAsk] { Missions.continueAsks(on: t.store.board(t.board)!, cards: t.cards) }
        XCTAssertTrue(asks().isEmpty, "S1 has no PR yet")
        t.pr(0, "open")
        XCTAssertEqual(asks().map(\.stageIndex), [1])
        XCTAssertEqual(asks().first?.previousMerged, false)

        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.rec.notes.count, 1, "Notified once, with the checkpoint")
        let note = try XCTUnwrap(t.rec.notes.first)
        XCTAssertEqual(note.link, .mission(t.mission))
        XCTAssertTrue(note.body.contains("S1") && note.body.contains("Continue to S2"), note.body)
        let checkpoint = try XCTUnwrap(t.rec.items.first?.text)
        XCTAssertTrue(checkpoint.contains("\"Continue to S2\" card") && checkpoint.contains("never just tell them to go press Continue")
                      && checkpoint.contains("clawban_update_mission"), checkpoint)

        // Whichever captain the user writes to hears that the card waits.
        let composer = InboxActions.composerNote(board: t.store.board(t.board)!, threadID: "mate-1", cards: t.cards)
        XCTAssertTrue(composer.text.contains(Missions.continueNoteMarker) && composer.text.contains("Continue to S2"), composer.text)
        XCTAssertTrue(InboxActions.composerNoteMarkers.contains(Missions.continueNoteMarker), "Hidden from the user's bubble")

        t.store.continueMission(t.mission, boardID: t.board)
        XCTAssertTrue(asks().isEmpty, "Pressed: the card goes away")
        XCTAssertFalse(InboxActions.composerNote(board: t.store.board(t.board)!, threadID: "mate-1", cards: t.cards)
            .text.contains(Missions.continueNoteMarker))

        // Run to the end never waits on Continue.
        let run = try await building(.runToEnd)
        run.pr(0, "open")
        await run.deliver()
        XCTAssertTrue(Missions.continueAsks(on: run.store.board(run.board)!, cards: run.cards).isEmpty)
        XCTAssertTrue(run.rec.notes.isEmpty)
    }

    func testTheMateCanPressContinueWhenTheUserSaysToGoOn() async throws {
        let t = try await building(.pauseEachStage)
        let early = await t.router.call(name: "clawban_update_mission", arguments: ["continue": "S2"], context: mate)
        XCTAssertTrue(early.isError, "Nothing waits on Continue before S1's PR is up")
        t.pr(0, "merged")
        let wrong = await t.router.call(name: "clawban_update_mission", arguments: ["continue": "S3"], context: mate)
        XCTAssertTrue(wrong.isError && wrong.text.contains("S2"), wrong.text)
        XCTAssertNil(t.current.stages[1].continuedAt)

        let ok = await t.router.call(name: "clawban_update_mission", arguments: ["continue": "s2"], context: mate)
        XCTAssertFalse(ok.isError, ok.text)
        XCTAssertNotNil(t.current.stages[1].continuedAt)
        XCTAssertTrue(ok.text.contains("Pressed Continue to S2") && ok.text.contains("start S2's agent now"), ok.text)
        let again = await t.router.call(name: "clawban_update_mission", arguments: ["continue": "S2"], context: mate)
        XCTAssertTrue(again.isError, "Pressed once per stage")
    }

    func testContinueAsksTheMateToStartTheNextStageAfterTheMerge() async throws {
        let t = try await building(.pauseEachStage)
        XCTAssertNil(Missions.continuable(t.current, cards: t.cards, board: t.store.board(t.board)!), "S1 has no PR yet")
        t.pr(0, "open")
        XCTAssertEqual(Missions.continuable(t.current, cards: t.cards, board: t.store.board(t.board)!), 1, "Offered once S1's PR is up")
        await t.deliver()

        let message = try XCTUnwrap(t.store.continueMission(t.mission, boardID: t.board))
        XCTAssertTrue(message.contains("S2") && message.contains("only after S1"), message)
        XCTAssertTrue(message.contains("waiting on that merge") && message.contains(t.card(1).id.uuidString), message)
        XCTAssertNotNil(t.current.stages[1].continuedAt)
        XCTAssertNil(t.store.continueMission(t.mission, boardID: t.board), "Continue is pressed once per stage")

        // Not merged: nothing more to say. Merged: the captain hears it once, because the user already pressed Continue.
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 1)
        t.pr(0, "merged")
        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 2)
        XCTAssertTrue(t.rec.items[1].text.contains("S1") && t.rec.items[1].text.contains("is merged") && t.rec.items[1].text.contains("Start S2"),
                      t.rec.items[1].text)
        XCTAssertEqual(Missions.continuable(t.current, cards: t.cards, board: t.store.board(t.board)!), 1, "S2 hasn't started yet")

        // When S1 was already merged, Continue says to start right away.
        let t2 = try await building(.pauseEachStage)
        t2.pr(0, "merged")
        let now = try XCTUnwrap(t2.store.continueMission(t2.mission, boardID: t2.board))
        XCTAssertTrue(now.contains("S1 is merged: start S2's agent now"), now)
    }

    func testPauseDoesNotStartTheNextStageOnItsOwnAfterAMerge() async throws {
        let t = try await building(.pauseEachStage)
        t.pr(0, "open")
        await t.deliver()
        t.pr(0, "merged")
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 1, "The user hasn't pressed Continue: the captain isn't told to start S2")
    }

    func testRunToEndStartsTheNextStageOnlyAfterTheMergeAndOnce() async throws {
        let t = try await building(.runToEnd)
        t.pr(0, "open")
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 1)
        XCTAssertFalse(t.rec.items[0].text.contains("Start S2"))
        t.pr(0, "merged")
        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 2, "One note when S1 merges")
        let text = t.rec.items[1].text
        XCTAssertTrue(text.contains("S1") && text.contains("is merged") && text.contains("Start S2") && text.contains("clawban_start_agent"), text)
        XCTAssertTrue(text.contains(t.card(1).id.uuidString))
        XCTAssertNotNil(t.current.stages[0].mergedNoteAt)

        // A stage that merged before its PR was ever seen up gets just the merge note.
        let u = try await building(.runToEnd)
        u.pr(0, "merged")
        await u.deliver()
        await u.deliver()
        XCTAssertEqual(u.rec.items.count, 1)
        XCTAssertTrue(u.rec.items[0].text.contains("Start S2"))
        XCTAssertNotNil(u.current.stages[0].checkpointAt)
    }

    func testEveryStageMergedMovesToChecksWithOneMessage() async throws {
        let t = try await building(.runToEnd)
        for i in 0..<3 { t.pr(i, "merged") }
        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 2, "The move to Checks, then the one request for the sweeps (no minion: to the captain)")
        XCTAssertEqual(t.current.phase, .checks)
        let text = t.rec.items[0].text
        XCTAssertTrue(text.contains("moves to Checks") && text.contains("performance sweep") && text.contains("bug sweep"), text)
        XCTAssertTrue(text.contains("checks, not PRs"), text)
    }

    func testAFailedSendIsRetriedWithoutDuplicates() async throws {
        let t = try await building(.runToEnd)
        t.pr(0, "open")
        t.rec.failing = true
        await t.deliver()
        XCTAssertTrue(t.rec.items.isEmpty)
        XCTAssertNil(t.current.stages[0].checkpointAt, "Not marked sent, so it is tried again")
        t.rec.failing = false
        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 1)
        XCTAssertNotNil(t.current.stages[0].checkpointAt)

        // The move to Checks is also retried, and happens once.
        for i in 0..<3 { t.pr(i, "merged") }
        t.rec.failing = true
        await t.deliver()
        XCTAssertEqual(t.current.phase, .build)
        t.rec.failing = false
        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.current.phase, .checks)
        XCTAssertEqual(t.rec.items.count, 3, "Checkpoint, the move to Checks, the checks request")
    }

    func testAskIsAllowedInBuildAndTheStepperShowsPlanWhileItIsPending() async throws {
        let t = try await building()
        XCTAssertEqual(t.current.shownPhase, .build)
        let res = await t.router.call(name: "clawban_mission_ask",
                                      arguments: ["question": "The cache can't hold 50 trails: raise the cap?", "blocks": "S2"], context: mate)
        XCTAssertFalse(res.isError, res.text)
        let m = t.current
        XCTAssertEqual(m.phase, .build, "The cards already exist, so the stored phase stays")
        XCTAssertEqual(m.questions.count, 1)
        XCTAssertTrue(m.isReplanning)
        XCTAssertEqual(m.shownPhase, .planning)
        t.pr(0, "open")
        XCTAssertNil(Missions.continuable(m, cards: t.cards, board: t.store.board(t.board)!), "No Continue while a decision waits")
        let q = try XCTUnwrap(m.questions.first)
        t.store.updateMissions(boardID: t.board) { _ = $0[0].answer(q.id, with: "Raise it") }
        XCTAssertEqual(t.current.shownPhase, .build)

        t.store.updateMissions(boardID: t.board) { $0[0].phase = .checks }
        let late = await t.router.call(name: "clawban_mission_ask", arguments: ["question": "Another?"], context: mate)
        XCTAssertTrue(late.isError, "Not once the build is over")
    }

    func testMissionInfoShowsStageStatusPrAndProof() async throws {
        let t = try await building()
        t.pr(0, "open")
        let res = await t.router.call(name: "clawban_update_mission", arguments: [:], context: mate)
        XCTAssertFalse(res.isError, res.text)
        let info = try XCTUnwrap(res.data as? [String: Any])
        let stages = try XCTUnwrap(info["stages"] as? [[String: Any]])
        XCTAssertEqual(stages[0]["status"] as? String, "prOpen")
        XCTAssertEqual(stages[0]["pr"] as? Int, 40)
        XCTAssertEqual(stages[0]["proof"] as? String, "missing", "No proof yet: the captain sees it is missing")
        XCTAssertEqual(stages[2]["status"] as? String, "notStarted")
    }

    func testOldSavedStagesWithoutBuildFieldsStillDecode() throws {
        let json = #"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g","phase":"build","stages":[{"id":"7F9619FF-8B86-D011-B42D-00C04FC964FF","title":"S","brief":"b","cardID":"8F9619FF-8B86-D011-B42D-00C04FC964FF"}]}"#
        let m = try JSONDecoder().decode(Mission.self, from: Data(json.utf8))
        XCTAssertEqual(m.stages.count, 1)
        XCTAssertNil(m.stages[0].proof)
        XCTAssertNil(m.stages[0].checkpointAt)
        XCTAssertNil(m.stages[0].continuedAt)
        XCTAssertNil(m.stages[0].mergedNoteAt)
        XCTAssertFalse(m.stages[0].hasProof)
        XCTAssertNil(m.stages[0].proofSource)
        XCTAssertFalse(m.stages[0].proofFromPR)
        XCTAssertNil(m.stages[0].proofHeadSHA)
        XCTAssertNil(m.stages[0].proofPRURL)
    }

    func testOldSavedProofWithoutASourceCountsAsTheMates() throws {
        let json = #"{"id":"7F9619FF-8B86-D011-B42D-00C04FC964FF","title":"S","brief":"b","proof":"Saw it, /tmp/s.png"}"#
        let st = try JSONDecoder().decode(MissionStage.self, from: Data(json.utf8))
        XCTAssertNil(st.proofSource)
        XCTAssertTrue(st.hasProof)
        XCTAssertFalse(st.proofFromPR, "Proof saved before the source existed was the captain's, so it's never replaced")
    }

    // MARK: Proof from the PR

    /// What the PR poll read for stage `i`'s PR (#40 + i): its description's Proof section, state, and head SHA.
    private func seedPR(_ t: Build, _ i: Int, proof: String?, headSHA: String? = nil, state: String = "open") {
        var d = PRDetails(url: "https://github.com/demo/trailhead/pull/\(40 + i)", number: 40 + i, title: "S\(i + 1)", state: state,
                          isDraft: false, review: .reviewRequired, checks: .passing)
        d.proofText = proof
        d.headSHA = headSHA
        t.monitor.prs.seed([d])
    }

    private func capture(_ t: Build) -> Int {
        t.store.captureStageProofs(boardID: t.board, details: { t.monitor.prs.details($0) }, now: t.monitor.now())
    }

    func testProofIsTakenFromThePROnceAndTheCheckpointSaysSo() async throws {
        let t = try await building()
        let text = "1. Opened Trail 4 and pressed Export.\n2. The GPX opened.\n![Result](https://example.com/s1.png)"
        seedPR(t, 0, proof: text)
        t.pr(0, "open")
        await t.deliver()
        let s = t.current.stages[0]
        XCTAssertEqual(s.proof, text)
        XCTAssertEqual(s.proofSource, MissionStage.fromPR)
        XCTAssertEqual(s.proofSource, "pr")
        XCTAssertTrue(s.proofFromPR)
        XCTAssertEqual(s.provedAt, Date(timeIntervalSince1970: 2_000_000))
        XCTAssertFalse(t.current.stages[1].hasProof, "Only the stage whose PR has a Proof section")

        XCTAssertEqual(t.rec.items.count, 1)
        let note = t.rec.items[0].text
        XCTAssertTrue(note.contains("taken from the PR description"), note)
        XCTAssertFalse(note.contains("No proof is recorded"), note)

        XCTAssertEqual(capture(t), 0, "The same text again changes nothing")
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 1)

        let res = await t.router.call(name: "clawban_update_mission", arguments: [:], context: mate)
        let stages = try XCTUnwrap((res.data as? [String: Any])?["stages"] as? [[String: Any]])
        XCTAssertEqual(stages[0]["proof"] as? String, text)
        XCTAssertEqual(stages[0]["proof_source"] as? String, "pr", "The captain sees where the proof came from")
        XCTAssertNil(stages[1]["proof_source"])
    }

    func testAPRWithoutAProofSectionLeavesItMissing() async throws {
        let t = try await building()
        seedPR(t, 0, proof: nil)
        t.pr(0, "open")
        await t.deliver()
        XCTAssertFalse(t.current.stages[0].hasProof)
        XCTAssertTrue(t.rec.items.first?.text.contains("No proof is recorded") == true)
    }

    func testTheMatesProofIsNeverReplaced() async throws {
        let t = try await building()
        let rec = await t.router.call(name: "clawban_stage_proof", arguments: ["stage": "S1", "proof": "Captain saw it, /tmp/s1.png"],
                                      context: mate)
        XCTAssertFalse(rec.isError, rec.text)
        XCTAssertEqual(t.current.stages[0].proofSource, MissionStage.fromMate)
        seedPR(t, 0, proof: "The agent's own words.")
        t.pr(0, "open")
        await t.deliver()
        XCTAssertEqual(t.current.stages[0].proof, "Captain saw it, /tmp/s1.png")
        XCTAssertEqual(t.current.stages[0].proofSource, "mate")
        let note = try XCTUnwrap(t.rec.items.first?.text)
        XCTAssertTrue(note.contains("proof is recorded") && !note.contains("taken from the PR"), note)

        // Proof saved before the source existed (nil) is the captain's too.
        t.store.updateMissions(boardID: t.board) { $0[0].stages[0].proofSource = nil }
        XCTAssertEqual(capture(t), 0)
        XCTAssertEqual(t.current.stages[0].proof, "Captain saw it, /tmp/s1.png")
    }

    func testTheMateCanReplaceProofTakenFromThePRAndItThenStays() async throws {
        let t = try await building()
        seedPR(t, 0, proof: "From the PR.")
        t.pr(0, "open")
        await t.deliver()
        XCTAssertTrue(t.current.stages[0].proofFromPR)
        _ = await t.router.call(name: "clawban_stage_proof", arguments: ["stage": "S1", "proof": "Captain's own, /tmp/s1.png"], context: mate)
        XCTAssertEqual(t.current.stages[0].proofSource, "mate")
        seedPR(t, 0, proof: "From the PR, edited.")
        XCTAssertEqual(capture(t), 0)
        XCTAssertEqual(t.current.stages[0].proof, "Captain's own, /tmp/s1.png")
    }

    func testProofFromThePRFollowsEditsAndIsKeptWhenTheSectionGoes() async throws {
        let t = try await building()
        seedPR(t, 0, proof: "First take.")
        t.pr(0, "open")
        await t.deliver()
        XCTAssertEqual(t.current.stages[0].proof, "First take.")

        t.monitor.now = { Date(timeIntervalSince1970: 2_000_500) }
        seedPR(t, 0, proof: "Second take, with a video link.")
        await t.deliver()
        XCTAssertEqual(t.current.stages[0].proof, "Second take, with a video link.")
        XCTAssertEqual(t.current.stages[0].proofSource, "pr")
        XCTAssertEqual(t.current.stages[0].provedAt, Date(timeIntervalSince1970: 2_000_500))
        XCTAssertEqual(t.rec.items.count, 1, "An edit doesn't send the checkpoint again")

        seedPR(t, 0, proof: nil)
        XCTAssertEqual(capture(t), 0)
        XCTAssertEqual(t.current.stages[0].proof, "Second take, with a video link.", "Removing the section keeps what was taken")
        XCTAssertTrue(t.current.stages[0].proofFromPR)
        seedPR(t, 0, proof: "")
        XCTAssertEqual(capture(t), 0, "An empty section doesn't clear it either")
    }

    func testProofIsOnlyTakenInBuild() async throws {
        let t = try await building()
        seedPR(t, 0, proof: "Saw it.")
        t.pr(0, "open")
        for phase in [MissionPhase.planning, .checks] {
            t.store.updateMissions(boardID: t.board) { $0[0].phase = phase }
            XCTAssertTrue(Missions.capturedProofs(t.current, cards: t.cards, details: { t.monitor.prs.details($0) }).isEmpty)
            XCTAssertEqual(capture(t), 0, "\(phase)")
            XCTAssertFalse(t.current.stages[0].hasProof)
        }
        t.store.updateMissions(boardID: t.board) { $0[0].phase = .build }
        XCTAssertEqual(capture(t), 1)
        XCTAssertEqual(t.current.stages[0].proof, "Saw it.")
    }

    func testMissionStageAgentsAreToldToPutProofInThePR() {
        XCTAssertTrue(CardBrief.proofInPR.contains("## Proof"))
        XCTAssertTrue(CardBrief.proof.contains(CardBrief.proofInPR))
    }

    // MARK: Closing checks

    private let minion = ToolContext(t3ThreadID: "minion-1")

    /// A 3-stage mission with every stage merged and one poll done: it is in Checks and the request has gone out.
    private func checking(minion: Bool) async throws -> (t: Build, tools: Sent) {
        let t = try await building(.runToEnd, minion: minion)
        let tools = Sent()
        t.router.t3Send = { tools.items.append(($0, $1)) }
        for i in 0..<3 { t.pr(i, "merged") }
        await t.deliver()
        return (t, tools)
    }

    private func record(_ t: Build, _ ctx: ToolContext, _ check: String, _ result: String, summary: String = "Looks fine",
                        findings: [String] = []) async -> ToolResult {
        await t.router.call(name: "clawban_check_result",
                            arguments: ["check": check, "result": result, "summary": summary, "findings": findings], context: ctx)
    }

    func testEnteringChecksAsksTheMinionOnceAndMarksBothRunning() async throws {
        let (t, _) = try await checking(minion: true)
        XCTAssertEqual(t.current.phase, .checks)
        let toMinion = t.rec.items.filter { $0.thread == "minion-1" }
        XCTAssertEqual(toMinion.count, 1)
        XCTAssertEqual(t.rec.items.filter { $0.thread == "mate-1" }.count, 1, "The captain hears the build merged")
        let text = toMinion[0].text
        XCTAssertTrue(text.contains("clawban_check_result") && text.contains("Performance sweep") && text.contains("Bug sweep"), text)
        XCTAssertTrue(text.contains("fresh eyes") && text.contains("never open, merge or push"), text)
        XCTAssertTrue(text.contains("S1 \"Stage 1\"") && text.contains("PR #40") && text.contains("D1 When back online"), text)
        XCTAssertEqual(t.current.checks.map(\.kind), [.performance, .bugs])
        XCTAssertTrue(t.current.checks.allSatisfy { $0.state == .running && $0.by == "minion" })
        XCTAssertNotNil(t.current.checkRequestedAt)
        await t.deliver()
        await t.monitor.deliverMissionChecks()
        XCTAssertEqual(t.rec.items.count, 2, "A second poll sends nothing more")
    }

    func testWithoutAMinionTheMateGetsTheRequest() async throws {
        let (t, _) = try await checking(minion: false)
        XCTAssertEqual(t.rec.items.count, 2)
        XCTAssertTrue(t.rec.items.allSatisfy { $0.thread == "mate-1" })
        XCTAssertTrue(t.rec.items[1].text.contains("no minion"), t.rec.items[1].text)
        XCTAssertTrue(t.current.checks.allSatisfy { $0.state == .running && $0.by == "mate" })
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 2)
    }

    func testAFailedChecksRequestIsRetriedOnceWithoutDuplicates() async throws {
        let t = try await building(.runToEnd, minion: true)
        for i in 0..<3 { t.pr(i, "merged") }
        await t.deliver()
        XCTAssertEqual(t.current.phase, .checks)
        let before = t.rec.items.count
        // Start again from a mission whose request never went out.
        t.store.startChecks(t.mission, boardID: t.board)
        t.rec.failing = true
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, before, "Nothing got through")
        XCTAssertNil(t.current.checkRequestedAt, "Not marked sent, so it is tried again")
        XCTAssertTrue(t.current.checks.allSatisfy { $0.state == .pending })
        t.rec.failing = false
        await t.deliver()
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, before + 1)
        XCTAssertEqual(t.rec.items.last?.thread, "minion-1")
        XCTAssertTrue(t.current.checks.allSatisfy { $0.state == .running })
    }

    func testCheckResultWithoutArgumentsReadsTheBuild() async throws {
        let (t, _) = try await checking(minion: true)
        t.store.updateMissions(boardID: t.board) { $0[0].stages[0].proof = "Ran it; /tmp/p.png" }
        let res = await t.router.call(name: "clawban_check_result", arguments: [:], context: minion)
        XCTAssertFalse(res.isError, res.text)
        let data = try XCTUnwrap(res.data as? [String: Any])
        let stages = try XCTUnwrap(data["stages"] as? [[String: Any]])
        XCTAssertEqual(stages.count, 3)
        XCTAssertEqual(stages[0]["proof"] as? String, "Ran it; /tmp/p.png")
        XCTAssertEqual(stages[1]["proof"] as? String, "missing")
        let prs = try XCTUnwrap(stages[0]["prs"] as? [[String: Any]])
        XCTAssertEqual(prs.first?["number"] as? Int, 40)
        XCTAssertEqual((data["sweeps"] as? [[String: Any]])?.count, 2)
        XCTAssertTrue(t.current.checks.allSatisfy { $0.state == .running }, "Reading records nothing")
    }

    func testRecordingAPassAndAFail() async throws {
        let (t, tools) = try await checking(minion: true)
        let pass = await record(t, minion, "performance", "pass", summary: "No regressions, 60 fps")
        XCTAssertFalse(pass.isError, pass.text)
        XCTAssertEqual(t.current.check(.performance)?.state, .passed)
        XCTAssertEqual(t.current.check(.performance)?.by, "minion")
        XCTAssertEqual(t.current.check(.bugs)?.state, .running)
        XCTAssertEqual(t.current.phase, .checks)
        XCTAssertEqual(tools.items.count, 1)
        XCTAssertEqual(tools.items[0].thread, "mate-1")

        let fail = await record(t, minion, "bugs", "fail", summary: "Crash on empty cache", findings: ["S2: TrailCache.swift force-unwraps"])
        XCTAssertFalse(fail.isError, fail.text)
        XCTAssertEqual(t.current.check(.bugs)?.state, .failed)
        XCTAssertEqual(t.current.check(.bugs)?.findings, ["S2: TrailCache.swift force-unwraps"])
        XCTAssertEqual(t.current.phase, .checks, "A failure doesn't finish it")
        XCTAssertTrue(t.current.anyCheckFailed && t.current.canFinishAnyway && !t.current.allChecksPassed)
        XCTAssertEqual(tools.items.count, 2)
        let msg = tools.items[1].text
        XCTAssertTrue(msg.contains("FAIL") && msg.contains("S2: TrailCache.swift") && msg.contains("clawban_add_cards") && msg.contains("fix"), msg)
        XCTAssertFalse(tools.items.contains { $0.text.contains("is done: both") })
    }

    func testCheckResultRefusals() async throws {
        let (t, tools) = try await checking(minion: true)
        let card = await record(t, ToolContext(t3ThreadID: "t-0"), "bugs", "pass")
        XCTAssertTrue(card.isError, "A card agent can't record checks")
        let bad = await record(t, minion, "security", "pass")
        XCTAssertTrue(bad.isError)
        let badResult = await record(t, minion, "bugs", "maybe")
        XCTAssertTrue(badResult.isError)
        let noSummary = await record(t, minion, "bugs", "pass", summary: "  ")
        XCTAssertTrue(noSummary.isError)
        let noResult = await t.router.call(name: "clawban_check_result", arguments: ["check": "bugs", "summary": "x"], context: minion)
        XCTAssertTrue(noResult.isError)
        XCTAssertTrue(t.current.checks.allSatisfy { $0.state == .running }, "Nothing was recorded")
        XCTAssertTrue(tools.items.isEmpty)

        t.store.updateMissions(boardID: t.board) { $0[0].phase = .build }
        let early = await record(t, minion, "bugs", "pass")
        XCTAssertTrue(early.isError, "Only in Checks")
        let earlyRead = await t.router.call(name: "clawban_check_result", arguments: [:], context: minion)
        XCTAssertTrue(earlyRead.isError)
        t.store.updateMissions(boardID: t.board) { $0[0].phase = .done }
        let late = await record(t, minion, "bugs", "pass")
        XCTAssertTrue(late.isError, "Not after it is done")
    }

    func testBothPassedFinishesTheMissionAndTellsTheMateOnce() async throws {
        let (t, tools) = try await checking(minion: true)
        _ = await record(t, minion, "performance", "pass", summary: "Fine")
        let last = await record(t, minion, "bugs", "pass", summary: "Clean")
        XCTAssertFalse(last.isError, last.text)
        XCTAssertEqual(t.current.phase, .done)
        XCTAssertTrue(t.current.allChecksPassed)
        let dones = tools.items.filter { $0.text.contains("is done: both") }
        XCTAssertEqual(dones.count, 1)
        XCTAssertEqual(dones[0].thread, "mate-1")
        XCTAssertTrue(dones[0].text.contains("Performance sweep PASS") && dones[0].text.contains("Bug sweep PASS"), dones[0].text)
        // A repeat is refused and tells nobody.
        let again = await record(t, minion, "bugs", "pass", summary: "Clean")
        XCTAssertTrue(again.isError)
        XCTAssertEqual(tools.items.filter { $0.text.contains("is done: both") }.count, 1)
        // The monitor leaves a done mission alone.
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, 2)
    }

    func testTheMateRunsTheChecksItselfWhenThereIsNoMinion() async throws {
        let (t, tools) = try await checking(minion: false)
        _ = await record(t, mate, "performance", "pass")
        XCTAssertEqual(t.current.check(.performance)?.by, "mate")
        let last = await record(t, mate, "bugs", "pass")
        XCTAssertEqual(t.current.phase, .done)
        XCTAssertTrue(last.text.contains("Tell the user"), last.text)
        XCTAssertTrue(tools.items.isEmpty, "The captain is the caller, so Clawban doesn't message it")
    }

    func testRunChecksAgainResetsAndResendsOnce() async throws {
        let (t, _) = try await checking(minion: true)
        _ = await record(t, minion, "performance", "pass")
        _ = await record(t, minion, "bugs", "fail", summary: "Broken", findings: ["S1: x"])
        let before = t.rec.items.count
        let m = try XCTUnwrap(t.store.rerunChecks(t.mission, boardID: t.board))
        XCTAssertTrue(m.checks.allSatisfy { $0.state == .pending && $0.findings.isEmpty })
        XCTAssertNil(m.checkRequestedAt)
        XCTAssertTrue(Missions.rerunMessage(m, runner: "minion").contains("earlier results are cleared"))
        await t.monitor.deliverMissionChecks()
        await t.monitor.deliverMissionChecks()
        XCTAssertEqual(t.rec.items.count, before + 1)
        XCTAssertEqual(t.rec.items.last?.thread, "minion-1")
        XCTAssertTrue(t.current.checks.allSatisfy { $0.state == .running })
        XCTAssertNil(t.store.rerunChecks(UUID(), boardID: t.board))
        t.store.updateMissions(boardID: t.board) { $0[0].phase = .done }
        XCTAssertNil(t.store.rerunChecks(t.mission, boardID: t.board), "Only in Checks")
    }

    func testFinishAnywayClosesTheMissionOnlyFromChecks() async throws {
        let (t, _) = try await checking(minion: true)
        XCTAssertTrue(t.current.canFinishAnyway, "Even before the checks report")
        _ = await record(t, minion, "bugs", "fail", summary: "Broken", findings: ["S3: y"])
        let done = try XCTUnwrap(t.store.finishAnyway(t.mission, boardID: t.board))
        XCTAssertEqual(done.phase, .done)
        let msg = Missions.finishedAnywayMessage(done)
        XCTAssertTrue(msg.contains("Finish anyway") && msg.contains("S3: y"), msg)
        XCTAssertNil(t.store.finishAnyway(t.mission, boardID: t.board), "Once")
        let late = await record(t, minion, "performance", "pass")
        XCTAssertTrue(late.isError)
        XCTAssertEqual(t.current.phase, .done)
    }

    func testAResultRecordedWhileTheRequestWasSendingIsKept() async throws {
        let t = try await building(.runToEnd, minion: true)
        for i in 0..<3 { t.pr(i, "merged") }
        t.store.updateMissions(boardID: t.board) { $0[0].phase = .build }
        await t.deliver()
        t.store.startChecks(t.mission, boardID: t.board)
        // The minion answers during the send.
        t.monitor.sendToThread = { [store = t.store, board = t.board, id = t.mission] _, _ in
            await MainActor.run {
                _ = store.recordCheck(id, boardID: board, MissionCheck(kind: .performance, state: .passed, summary: "ok", by: "minion", at: .now))
            }
        }
        await t.monitor.deliverMissionChecks()
        XCTAssertEqual(t.current.check(.performance)?.state, .passed)
        XCTAssertEqual(t.current.check(.bugs)?.state, .running)
    }

    func testOldSavedMissionsWithoutChecksDecode() throws {
        let json = #"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g","phase":"checks"}"#
        var m = try JSONDecoder().decode(Mission.self, from: Data(json.utf8))
        XCTAssertEqual(m.phase, .checks)
        XCTAssertTrue(m.checks.isEmpty)
        XCTAssertNil(m.checkRequestedAt)
        XCTAssertFalse(m.allChecksPassed)
        XCTAssertTrue(m.canFinishAnyway)
        m.ensureChecks()
        XCTAssertEqual(m.checks.map(\.kind), [.performance, .bugs])
        let back = try JSONDecoder().decode(Mission.self, from: JSONEncoder().encode(m))
        XCTAssertEqual(back.checks.count, 2)
    }

    func testMateRulesMentionTheCheckTool() {
        XCTAssertTrue(MateSession.missions.contains("clawban_check_result"))
    }

    func testMateGetsTheMissionRules() {
        XCTAssertTrue(MateSession.missions.contains("clawban_start_mission"))
        XCTAssertTrue(MateSession.missions.contains("clawban_submit_plan"))
        XCTAssertTrue(MateSession.missions.contains("clawban_stage_proof") && MateSession.missions.contains("Proof"))
        XCTAssertTrue(MateSession.missions.contains("Continue") && MateSession.missions.contains("has merged"))
        XCTAssertTrue(MateUpdates.entries.contains { $0.version == 14 })
    }

    // MARK: Board filter and Shipping Yard

    func testFilterKeepsOnlyThatMissionsCardsAndNilKeepsAll() {
        let board = Board(name: "B", columns: Board.personalColumns())
        let todo = board.column(for: .todo)!
        let m = Mission(title: "t", goal: "g"), other = Mission(title: "o", goal: "g")
        var a = Card(boardID: board.id, columnID: todo.id, title: "a"); a.missionID = m.id
        var b = Card(boardID: board.id, columnID: todo.id, title: "b"); b.missionID = other.id
        let c = Card(boardID: board.id, columnID: todo.id, title: "no mission")
        XCTAssertEqual(Missions.filter(cards: [a, b, c], missionID: m.id).map(\.title), ["a"])
        XCTAssertEqual(Missions.filter(cards: [a, b, c], missionID: nil).map(\.title), ["a", "b", "no mission"])
    }

    func testBoardFilterOnlyNamesAnOpenMission() {
        var open = Mission(title: "open", goal: "g"); open.phase = .build
        var done = Mission(title: "done", goal: "g"); done.phase = .done
        var proposed = Mission(title: "proposed", goal: "g"); proposed.phase = .proposed
        let all = [open, done, proposed]
        XCTAssertEqual(Missions.boardFilter(open.id, in: all)?.id, open.id)
        XCTAssertNil(Missions.boardFilter(done.id, in: all))
        XCTAssertNil(Missions.boardFilter(proposed.id, in: all))
        XCTAssertNil(Missions.boardFilter(nil, in: all))
        XCTAssertNil(Missions.boardFilter(UUID(), in: all))
    }

    func testPanelStateFromAnOlderVersionStillLoads() throws {
        let mission = UUID()
        let old = #"{"isOpen":true,"tab":"Canvas","width":520,"missionID":"\#(mission.uuidString)"}"#
        let state = try JSONDecoder().decode(MatePanelState.self, from: Data(old.utf8))
        XCTAssertEqual(state, MatePanelState(isOpen: true, tab: .canvas, width: 520, missionID: mission))
        XCTAssertNil(state.filterMissionID)
        XCTAssertFalse(state.fullView)
        // Even older: no mission either.
        XCTAssertEqual(try JSONDecoder().decode(MatePanelState.self, from: Data(#"{"isOpen":false,"tab":"Chat"}"#.utf8)),
                       MatePanelState())
        // And the new fields survive a round trip.
        var now = MatePanelState(isOpen: true); now.filterMissionID = mission; now.fullView = true
        XCTAssertEqual(try JSONDecoder().decode(MatePanelState.self, from: JSONEncoder().encode(now)), now)
    }

    func testFilterFollowsAMissionSwitchAndTheBoardChatClearsIt() {
        let a = UUID(), b = UUID()
        var state = MatePanelState()
        state.select(missionID: a)
        XCTAssertEqual(state.missionID, a)
        XCTAssertNil(state.filterMissionID, "switching doesn't turn the filter on")
        state.filterMissionID = a
        state.select(missionID: b)
        XCTAssertEqual(state.missionID, b)
        XCTAssertEqual(state.filterMissionID, b, "the filter moves to the mission picked")
        state.select(missionID: nil)
        XCTAssertNil(state.missionID)
        XCTAssertNil(state.filterMissionID, "the Board chat clears it")
    }

    func testPickingTheBoardChatClearsTheFilterInTheStore() {
        let (store, board, _) = setup()
        var m = Mission(title: "Export", goal: "g"); m.phase = .build
        store.updateMissions(boardID: board.id) { $0 = [m] }
        store.updateMatePanel(for: board.id) { $0.missionID = m.id; $0.filterMissionID = m.id }
        store.switchMission(nil, board: store.board(board.id)!, chat: MateChat(threadID: "mate-1"))
        XCTAssertNil(store.matePanel(for: board.id).filterMissionID)
        XCTAssertNil(store.matePanel(for: board.id).missionID)
    }

    func testADoneOrCancelledMissionClearsTheFilter() {
        let (store, board, _) = setup()
        var m = Mission(title: "Export", goal: "g"); m.phase = .checks
        var other = Mission(title: "Search", goal: "g"); other.phase = .planning
        store.updateMissions(boardID: board.id) { $0 = [m, other] }
        store.updateMatePanel(for: board.id) { $0.filterMissionID = m.id }
        // Another mission changing leaves it alone.
        store.updateMissions(boardID: board.id) { $0[1].phase = .cancelled }
        XCTAssertEqual(store.matePanel(for: board.id).filterMissionID, m.id)
        store.updateMissions(boardID: board.id) { $0[0].phase = .done }
        XCTAssertNil(store.matePanel(for: board.id).filterMissionID)
        m.phase = .build
        store.updateMissions(boardID: board.id) { $0 = [m] }
        store.updateMatePanel(for: board.id) { $0.filterMissionID = m.id }
        store.updateMissions(boardID: board.id) { $0[0].phase = .cancelled }
        XCTAssertNil(store.matePanel(for: board.id).filterMissionID)
    }

    func testColumnIDsByMissionFollowACardJoiningTheMission() {
        let (store, board, _) = setup()
        let todo = board.column(for: .todo)!
        let m = Mission(title: "Export", goal: "g")
        let a = store.addCard(title: "a", boardID: board.id, columnID: todo.id)!
        let b = store.addCard(title: "b", boardID: board.id, columnID: todo.id)!
        XCTAssertEqual(store.cardIDs(in: board.id, column: todo.id, mission: nil), [a.id, b.id])
        XCTAssertEqual(store.cardIDs(in: board.id, column: todo.id, mission: m.id), [])
        var card = store.card(b.id)!
        card.missionID = m.id
        store.updateCard(card)
        XCTAssertEqual(store.cardIDs(in: board.id, column: todo.id, mission: m.id), [b.id])
    }

    // MARK: S3 — SHA-pinned proof, lifecycle fixes & hard stage/replan guards

    func testIsProofStaleOnlyOnOpenPRWhenSHAAdvances() {
        var st = MissionStage(title: "S1", brief: "b")
        // Missing proof -> never stale.
        XCTAssertFalse(st.isProofStale(currentHeadSHA: "def5678901234", prIsOpen: true))

        st.proof = "Opened app and verified."
        // Explicit unknown state when proofHeadSHA is nil.
        XCTAssertFalse(st.isProofStale(currentHeadSHA: "def5678901234", prIsOpen: true))
        XCTAssertNil(st.staleSHADiff(currentHeadSHA: "def5678901234", prIsOpen: true))

        st.proofHeadSHA = "abc1234567890abcdef1234567890abcdef12345"
        // Explicit unknown state when currentHeadSHA is nil.
        XCTAssertFalse(st.isProofStale(currentHeadSHA: nil, prIsOpen: true))
        // Exact match -> fresh.
        XCTAssertFalse(st.isProofStale(currentHeadSHA: "abc1234567890abcdef1234567890abcdef12345", prIsOpen: true))
        // Short SHA prefix match -> fresh.
        XCTAssertFalse(st.isProofStale(currentHeadSHA: "abc1234", prIsOpen: true))
        // Open PR + newer commit -> stale with short SHA diff!
        XCTAssertTrue(st.isProofStale(currentHeadSHA: "def5678901234567890abcdef1234567890abcde", prIsOpen: true))
        XCTAssertEqual(st.staleSHADiff(currentHeadSHA: "def5678901234567890abcdef1234567890abcde", prIsOpen: true),
                       "abc1234 → def5678")
        // Merged or closed PR -> NEVER stale even if SHA changed (squash/rebase merge).
        XCTAssertFalse(st.isProofStale(currentHeadSHA: "def5678901234567890abcdef1234567890abcde", prIsOpen: false))
        XCTAssertNil(st.staleSHADiff(currentHeadSHA: "def5678901234567890abcdef1234567890abcde", prIsOpen: false))
    }

    func testCapturedProofsPinsSHAAtomicallyAndNeverOverwritesOnUnchangedText() async throws {
        let t = try await building()
        let sha1 = "abc1234567890abcdef1234567890abcdef12345"
        let sha2 = "def5678901234567890abcdef1234567890abcde"
        seedPR(t, 0, proof: "1. Opened app.\n2. Saw export.", headSHA: sha1)
        t.pr(0, "open")
        XCTAssertEqual(capture(t), 1)
        XCTAssertEqual(t.current.stages[0].proofHeadSHA, sha1)
        XCTAssertEqual(t.current.stages[0].proofPRURL, "https://github.com/demo/trailhead/pull/40")
        XCTAssertFalse(t.current.stages[0].isProofStale(currentHeadSHA: sha1, prIsOpen: true))

        // New commit pushed without updating ## Proof: polling must NOT stamp sha2 onto unchanged text.
        seedPR(t, 0, proof: "1. Opened app.\n2. Saw export.", headSHA: sha2)
        XCTAssertEqual(capture(t), 0, "Unchanged proof text must never overwrite proofHeadSHA")
        XCTAssertEqual(t.current.stages[0].proofHeadSHA, sha1)
        XCTAssertTrue(t.current.stages[0].isProofStale(currentHeadSHA: sha2, prIsOpen: true))

        // Stale proof does NOT block Continue.
        XCTAssertEqual(Missions.continuable(t.current, cards: t.cards, board: t.store.board(t.board)!), 1)

        // Updating ## Proof text re-captures atomically at sha2 -> fresh again.
        seedPR(t, 0, proof: "1. Re-verified after fix.\n2. Saw export.", headSHA: sha2)
        XCTAssertEqual(capture(t), 1)
        XCTAssertEqual(t.current.stages[0].proofHeadSHA, sha2)
        XCTAssertFalse(t.current.stages[0].isProofStale(currentHeadSHA: sha2, prIsOpen: true))

        // Unknown headSHA stays explicitly nil.
        seedPR(t, 1, proof: "Verified S2.", headSHA: nil)
        t.pr(1, "open")
        XCTAssertEqual(capture(t), 1)
        XCTAssertNil(t.current.stages[1].proofHeadSHA)
        XCTAssertEqual(t.current.stages[1].proofPRURL, "https://github.com/demo/trailhead/pull/41")
        XCTAssertFalse(t.current.stages[1].isProofStale(currentHeadSHA: sha2, prIsOpen: true))
    }

    func testStageProofToolAcceptsHeadSHAAndFallsBackToCachedPRDetails() async throws {
        let t = try await building()
        let router = ToolRouter(store: t.store, linear: nil, agents: t.monitor)
        let cachedSHA = "111222333444555666777888999000aaabbbcccd"
        let explicitSHA = "999888777666555444333222111000fffeeedddc"
        seedPR(t, 0, proof: nil, headSHA: cachedSHA)
        t.pr(0, "open")

        // Omitting head_sha falls back to cached PRDetails.headSHA.
        let fallback = await router.call(name: "clawban_stage_proof",
                                         arguments: ["stage": "S1", "proof": "Ran app, saw it work."], context: mate)
        XCTAssertFalse(fallback.isError, fallback.text)
        XCTAssertEqual(t.current.stages[0].proofHeadSHA, cachedSHA)
        XCTAssertEqual(t.current.stages[0].proofPRURL, "https://github.com/demo/trailhead/pull/40")

        // Passing head_sha explicitly overrides cached headSHA.
        let explicit = await router.call(name: "clawban_stage_proof",
                                         arguments: ["stage": "S1", "proof": "Re-ran on newer commit.", "head_sha": explicitSHA],
                                         context: mate)
        XCTAssertFalse(explicit.isError, explicit.text)
        XCTAssertEqual(t.current.stages[0].proofHeadSHA, explicitSHA)
    }

    func testCheckpointAndProofLineWarnOnStaleOpenPRButNeverOnMergedPR() async throws {
        let t = try await building()
        let sha1 = "abc1234567890abcdef1234567890abcdef12345"
        let sha2 = "def5678901234567890abcdef1234567890abcde"
        seedPR(t, 0, proof: "Verified on sha1.", headSHA: sha1)
        t.pr(0, "open")
        XCTAssertEqual(capture(t), 1)

        // Advance HEAD without updating proof.
        seedPR(t, 0, proof: "Verified on sha1.", headSHA: sha2)
        await t.deliver()
        let note = try XCTUnwrap(t.rec.items.first?.text)
        XCTAssertTrue(note.contains("Proof stale") && note.contains("abc1234 → def5678"), note)

        // Merged PR does not produce a stale warning.
        let mergedMsg = Missions.checkpointMessage(t.current, stageIndex: 0, card: t.card(0), merged: true, currentHeadSHA: sha2)
        XCTAssertFalse(mergedMsg.contains("Proof stale"), mergedMsg)
    }

    func testRunToEndApprovedMessageWaitsForMergeBeforeDependentStages() async throws {
        let t = try await building(.runToEnd)
        let msg = Missions.approvedMessage(t.current, cards: t.cards)
        XCTAssertTrue(msg.contains("start S1's agent"), msg)
        XCTAssertTrue(msg.contains("merge message") || msg.contains("wait for Clawban's merge"), msg)
        XCTAssertFalse(msg.contains("as the one before it opens its PR"), "run_to_end must NOT tell the mate to start dependent stages on PR open: \(msg)")
    }

    func testUnansweredReplanningQuestionBlocksAllMergedTransitionToChecks() async throws {
        let t = try await building(.runToEnd)
        for i in 0..<3 { t.pr(i, "merged") }
        t.store.updateMissions(boardID: t.board) { $0[0].questions = [MissionQuestion(question: "Wait — keep the legacy route?")] }
        XCTAssertTrue(t.current.isReplanning)
        await t.deliver()
        XCTAssertEqual(t.current.phase, .build, "Unanswered replanning question must guard BEFORE .allMerged")
        XCTAssertTrue(t.rec.items.isEmpty)

        // Answering the question unblocks Checks.
        let qID = try XCTUnwrap(t.current.questions.first?.id)
        t.store.updateMissions(boardID: t.board) { _ = $0[0].answer(qID, with: "Drop legacy route") }
        await t.deliver()
        XCTAssertEqual(t.current.phase, .checks)
    }

    func testDeliverMissionBuildNotesRevalidatesMissionStateAfterAsyncSend() async throws {
        let t = try await building(.runToEnd)
        for i in 0..<3 { t.pr(i, "merged") }
        // Simulate a replanning question arriving while the async send for .allMerged is in flight.
        t.monitor.sendToThread = { [store = t.store, board = t.board] _, _ in
            await MainActor.run {
                store.updateMissions(boardID: board) {
                    $0[0].questions.append(MissionQuestion(question: "Hold on — check migration?"))
                }
            }
        }
        await t.deliver()
        XCTAssertEqual(t.current.phase, .build, "Must not advance to Checks if replanning started during async send")

        // Also test cancellation during an in-flight checkpoint send.
        let t2 = try await building(.pauseEachStage)
        t2.pr(0, "open")
        t2.monitor.sendToThread = { [store = t2.store, board = t2.board] _, _ in
            await MainActor.run {
                store.updateMissions(boardID: board) { $0[0].phase = .cancelled }
            }
        }
        await t2.deliver()
        XCTAssertEqual(t2.current.phase, .cancelled)
        XCTAssertNil(t2.current.stages[0].checkpointAt, "Must not stamp checkpointAt after mission left Build")
        XCTAssertTrue(t2.rec.notes.isEmpty, "Must not post user Continue notification for a cancelled mission")
    }

    func testRexMissionCardPromptAppendsProofInPRJustLikeT3() {
        var rexBoard = Board(name: "RexBoard", columns: Board.projectColumns())
        rexBoard.rex = RexWorkspaceLink(repoPath: "/tmp/repo", repoTitle: "repo")
        var t3Board = Board(name: "T3Board", columns: Board.projectColumns())
        t3Board.t3 = T3Link(projectID: "p1", projectTitle: "repo", workspaceRoot: "/tmp/repo")

        var rexMissionCard = Card(boardID: rexBoard.id, columnID: rexBoard.columns[0].id, title: "S1", notes: "Do S1")
        rexMissionCard.missionID = UUID()
        let rexRegularCard = Card(boardID: rexBoard.id, columnID: rexBoard.columns[0].id, title: "Regular", notes: "Do regular")

        var t3MissionCard = Card(boardID: t3Board.id, columnID: t3Board.columns[0].id, title: "S1", notes: "Do S1")
        t3MissionCard.missionID = UUID()

        let rexPrompt = AgentMonitor.prompt(for: rexMissionCard, board: rexBoard, extra: "")
        let t3Prompt = AgentMonitor.prompt(for: t3MissionCard, board: t3Board, extra: "")
        let rexRegularPrompt = AgentMonitor.prompt(for: rexRegularCard, board: rexBoard, extra: "")

        XCTAssertTrue(rexPrompt.contains(CardBrief.proofInPR), "Rex mission cards must receive CardBrief.proofInPR: \(rexPrompt)")
        XCTAssertTrue(t3Prompt.contains(CardBrief.proofInPR))
        XCTAssertFalse(rexRegularPrompt.contains(CardBrief.proofInPR), "Non-mission Rex cards do not append mission PR proof")
    }

    func testPrerequisitesAndStartGateRefusalLogic() async throws {
        let t = try await building(.runToEnd)
        let board = t.store.board(t.board)!

        XCTAssertEqual(Missions.prerequisites(of: 0, in: t.current), [])
        XCTAssertEqual(Missions.prerequisites(of: 1, in: t.current), [0])
        XCTAssertEqual(Missions.prerequisites(of: 2, in: t.current), [0, 1])

        // S1 has no prerequisites -> allowed.
        XCTAssertNil(Missions.startGateRefusal(for: t.card(0).id, in: t.current, cards: t.cards, board: board))
        // S2 blocked while S1 not started.
        XCTAssertNotNil(Missions.startGateRefusal(for: t.card(1).id, in: t.current, cards: t.cards, board: board))

        // PR-backed S1 with open PR dragged to Done MUST still refuse S2 (cannot bypass via Done column).
        t.pr(0, "open")
        t.store.moveCard(t.card(0).id, toRole: .done)
        let draggedRefusal = Missions.startGateRefusal(for: t.card(1).id, in: t.current, cards: t.cards, board: board)
        XCTAssertNotNil(draggedRefusal, "PR-backed prerequisite dragged to Done with open PR must remain blocked")
        XCTAssertTrue(draggedRefusal?.contains("PR #40") == true, draggedRefusal ?? "")

        // Once PR #40 is confirmed merged -> S2 allowed, S3 still blocked on S2.
        t.pr(0, "merged")
        XCTAssertNil(Missions.startGateRefusal(for: t.card(1).id, in: t.current, cards: t.cards, board: board))
        XCTAssertNotNil(Missions.startGateRefusal(for: t.card(2).id, in: t.current, cards: t.cards, board: board))

        // PR-less S2 moved to Done -> S3 allowed.
        t.store.moveCard(t.card(1).id, toRole: .done)
        XCTAssertNil(Missions.startGateRefusal(for: t.card(2).id, in: t.current, cards: t.cards, board: board))

        // Active replanning refuses even S1 (no prerequisites).
        t.store.updateMissions(boardID: t.board) { $0[0].questions = [MissionQuestion(question: "Change scope?")] }
        let replanRefusal = Missions.startGateRefusal(for: t.card(0).id, in: t.current, cards: t.cards, board: board)
        XCTAssertNotNil(replanRefusal)
        XCTAssertTrue(replanRefusal?.contains("replanning") == true, replanRefusal ?? "")
    }

    func testStartAgentMCPGateEnforcesOrderAndReplanningOnBothT3AndRex() async throws {
        // 1. T3 board path
        let t = try await building(.runToEnd)
        let t3Router = ToolRouter(store: t.store, linear: nil, agents: t.monitor)
        t.pr(0, "open")
        t.store.moveCard(t.card(0).id, toRole: .done) // Dragged to Done while PR #40 is still open
        let t3OutOfOrder = await t3Router.call(name: "clawban_start_agent",
                                               arguments: ["card": t.card(1).id.uuidString], context: mate)
        XCTAssertTrue(t3OutOfOrder.isError)
        XCTAssertTrue(t3OutOfOrder.text.contains("prerequisite"), t3OutOfOrder.text)

        t.pr(0, "merged")
        t.store.updateMissions(boardID: t.board) { $0[0].questions = [MissionQuestion(question: "Replan?")] }
        let t3Replanning = await t3Router.call(name: "clawban_start_agent",
                                               arguments: ["card": t.card(1).id.uuidString], context: mate)
        XCTAssertTrue(t3Replanning.isError)
        XCTAssertTrue(t3Replanning.text.contains("replanning"), t3Replanning.text)

        // 2. Rex board path — gate MUST fire BEFORE the Rex launch branch!
        t.store.updateMissions(boardID: t.board) { $0[0].questions = [] }
        t.store.syncMutate { data in
            guard let i = data.boards.firstIndex(where: { $0.id == t.board }) else { return }
            data.boards[i].rex = RexWorkspaceLink(repoPath: "/tmp/rex-repo", repoTitle: "rex-repo")
        }
        t.pr(0, "open")
        let rexOutOfOrder = await t3Router.call(name: "clawban_start_agent",
                                                arguments: ["card": t.card(1).id.uuidString], context: mate)
        XCTAssertTrue(rexOutOfOrder.isError)
        XCTAssertTrue(rexOutOfOrder.text.contains("prerequisite"), "Rex path must hit stage gate before Rex launch: \(rexOutOfOrder.text)")

        t.pr(0, "merged")
        t.store.updateMissions(boardID: t.board) { $0[0].questions = [MissionQuestion(question: "Replan on Rex?")] }
        let rexReplanning = await t3Router.call(name: "clawban_start_agent",
                                                arguments: ["card": t.card(1).id.uuidString], context: mate)
        XCTAssertTrue(rexReplanning.isError)
        XCTAssertTrue(rexReplanning.text.contains("replanning"), "Rex path must hit replanning gate before Rex launch: \(rexReplanning.text)")
    }

    // MARK: S4 — Mission Stage DAG, Write Scopes, Waves & Wave-Aware Handoffs

    /// Helper: builds a 5-stage parallel-Wave DAG mission in Build:
    /// - Wave 1: S1 (root)
    /// - Wave 2 (3 parallel stages): S2, S3, S4 (all depend on S1, disjoint write_scopes)
    /// - Wave 3: S5 (depends on S2, S3, S4)
    private func buildingDAG(_ autonomy: MissionAutonomy = .pauseEachStage) async throws -> Build {
        let (store, b, r, _, _) = planning(minion: false)
        let stages: [[String: Any]] = [
            ["title": "Foundation store", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/Store/*.swift"], "size": "S"],
            ["title": "Export writer", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/Export/Writer.swift"], "size": "S"],
            ["title": "Share sheet", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/UI/ShareSheet.swift"], "size": "M"],
            ["title": "CLI exporter", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/CLI/ExportCmd.swift"], "size": "S"],
            ["title": "Integration polish", "brief": Self.goodBrief, "deps": ["S2", "S3", "S4"], "write_scopes": ["Sources/App/Wiring.swift"], "size": "S"]
        ]
        let res = await r.call(name: "clawban_submit_plan", arguments: ["summary": "DAG plan", "stages": stages], context: mate)
        XCTAssertFalse(res.isError, res.text)
        let id = try XCTUnwrap(store.board(b.id)?.allMissions.first?.id)
        XCTAssertNotNil(store.approveMission(id, boardID: b.id))
        store.updateMissions(boardID: b.id) { $0[0].autonomy = autonomy }
        let rec = Recorder()
        let monitor = AgentMonitor(store: store)
        monitor.sendToThread = { thread, text in
            if rec.failing { throw Recorder.Down() }
            rec.items.append((thread, text))
        }
        monitor.missionNotifier = { title, body, _, link in rec.notes.append((title, body, link)) }
        monitor.now = { Date(timeIntervalSince1970: 2_000_000) }
        return Build(store: store, board: b.id, router: r, monitor: monitor, rec: rec, mission: id)
    }

    func testMissionStageDAGFieldsAreBackwardCompatibleInStoreJSON() throws {
        // Legacy stage JSON without depStageIDs, writeScopes, or size decodes cleanly as nil.
        let legacyJSON = #"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Legacy","brief":"b"}"#
        let decoded = try JSONDecoder().decode(MissionStage.self, from: Data(legacyJSON.utf8))
        XCTAssertNil(decoded.depStageIDs)
        XCTAssertNil(decoded.writeScopes)
        XCTAssertNil(decoded.size)

        // New DAG stage fields round-trip cleanly.
        let depID = UUID()
        let dagStage = MissionStage(title: "Parallel", brief: "b", depStageIDs: [depID],
                                    writeScopes: ["Sources/Foo/*.swift", "new: Sources/Foo/Bar.swift"], size: "M")
        let back = try JSONDecoder().decode(MissionStage.self, from: JSONEncoder().encode(dagStage))
        XCTAssertEqual(back.depStageIDs, [depID])
        XCTAssertEqual(back.writeScopes, ["Sources/Foo/*.swift", "new: Sources/Foo/Bar.swift"])
        XCTAssertEqual(back.size, "M")
    }

    func testSubmitPlanValidatesDAGAndExposesWavesDepsAndScopes() async throws {
        let (store, b, r, _, _) = planning(minion: false)
        // Cycle rejected before leaving .planning
        let cycle = await r.call(name: "clawban_submit_plan", arguments: [
            "summary": "bad",
            "stages": [
                ["title": "A", "brief": Self.goodBrief, "deps": ["S2"]],
                ["title": "B", "brief": Self.goodBrief, "deps": ["S1"]]
            ]
        ], context: mate)
        XCTAssertTrue(cycle.isError)
        XCTAssertTrue(cycle.text.contains("PKT-GRAPH-002") && cycle.text.contains("S1 -> S2 -> S1"), cycle.text)
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.phase, .planning)

        // Overlapping unordered write_scopes rejected
        let overlap = await r.call(name: "clawban_submit_plan", arguments: [
            "summary": "overlap",
            "stages": [
                ["title": "Root", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/Root.swift"]],
                ["title": "A", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/Models/*.swift"]],
                ["title": "B", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/**/Missions.swift"]]
            ]
        ], context: mate)
        XCTAssertTrue(overlap.isError)
        XCTAssertTrue(overlap.text.contains("PKT-SCOPE-002"), overlap.text)

        // Valid DAG passes and reports Waves/deps/write_scopes/size in missionInfo and review_plan
        let ok = await r.call(name: "clawban_submit_plan", arguments: [
            "summary": "good dag",
            "stages": [
                ["title": "Root", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/Root.swift"], "size": "S"],
                ["title": "A", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/A/*.swift"], "size": "M"],
                ["title": "B", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/B/*.swift"], "size": "S"]
            ]
        ], context: mate)
        XCTAssertFalse(ok.isError, ok.text)
        let info = try XCTUnwrap(ok.data as? [String: Any])
        let stages = try XCTUnwrap(info["stages"] as? [[String: Any]])
        XCTAssertEqual(stages.map { $0["wave"] as? Int }, [1, 2, 2])
        XCTAssertEqual(stages[1]["deps"] as? [String], ["S1"])
        XCTAssertEqual(stages[1]["write_scopes"] as? [String], ["Sources/A/*.swift"])
        XCTAssertEqual(stages[1]["size"] as? String, "M")

        // review_plan returns DAG fields too
        let reviewRead = await r.call(name: "clawban_review_plan", arguments: [:], context: mate)
        XCTAssertFalse(reviewRead.isError, reviewRead.text)
        let reviewData = try XCTUnwrap(reviewRead.data as? [String: Any])
        let reviewStages = try XCTUnwrap(reviewData["stages"] as? [[String: Any]])
        XCTAssertEqual(reviewStages.map { $0["wave"] as? Int }, [1, 2, 2])
        XCTAssertEqual(reviewStages[2]["deps"] as? [String], ["S1"])
    }

    func testOneContinueAuthorizesFullNextWaveAndRefillsSlotsWithoutExtraContinue() async throws {
        let t = try await buildingDAG(.pauseEachStage)
        let board = { t.store.board(t.board)! }

        // S1 PR opens -> Wave 2 (S2, S3, S4) is continuable as ONE Wave ask.
        t.pr(0, "open")
        let asksW2 = Missions.continueAsks(on: board(), cards: t.cards)
        XCTAssertEqual(asksW2.count, 1)
        let askW2 = try XCTUnwrap(asksW2.first)
        XCTAssertEqual(askW2.wave, 2)
        XCTAssertEqual(askW2.stageIndices, [1, 2, 3])
        XCTAssertEqual(askW2.prerequisiteIndices, [0])
        XCTAssertFalse(askW2.previousMerged)
        XCTAssertNotEqual(askW2.id, t.mission.uuidString, "ContinueAsk.id must be keyed by wave/stage, not bare mission ID")

        // Checkpoint mentions Wave 2 and fires ONE Continue notification.
        await t.deliver()
        XCTAssertEqual(t.rec.notes.count, 1)
        XCTAssertTrue(t.rec.notes[0].body.contains("Wave 2 (S2, S3, S4)"), t.rec.notes[0].body)

        // Pressing Continue ONCE via MCP with "W2" authorizes ALL three stages in Wave 2.
        let cont = await t.router.call(name: "clawban_update_mission", arguments: ["continue": "W2"], context: mate)
        XCTAssertFalse(cont.isError, cont.text)
        XCTAssertNotNil(t.current.stages[1].continuedAt)
        XCTAssertNotNil(t.current.stages[2].continuedAt)
        XCTAssertNotNil(t.current.stages[3].continuedAt)
        XCTAssertNil(t.current.stages[4].continuedAt, "Wave 3 must NOT be authorized by Wave 2's Continue")
        XCTAssertTrue(Missions.continueAsks(on: board(), cards: t.cards).isEmpty, "No further Continue asks for Wave 2")

        // S1 merges -> ONE merge note dispatches 2 stages (S2, S3) and queues S4 for slot refill.
        t.pr(0, "merged")
        await t.deliver()
        let mergeW1 = try XCTUnwrap(t.rec.items.last?.text)
        XCTAssertTrue(mergeW1.contains("S2") && mergeW1.contains("S3"), mergeW1)
        XCTAssertTrue(mergeW1.contains("S4") && mergeW1.contains("no extra Continue"), mergeW1)

        // S2 and S3 start working (2 active slots -> cap reached).
        t.store.setAgent(CardAgent(threadID: "t-1", status: .running), for: t.card(1).id)
        t.store.setAgent(CardAgent(threadID: "t-2", status: .running), for: t.card(2).id)
        let capRefusal = Missions.startGateRefusal(for: t.card(3).id, in: t.current, cards: t.cards, board: board(), useWorktree: true)
        XCTAssertNotNil(capRefusal)
        XCTAssertTrue(capRefusal?.contains("cap (2)") == true, capRefusal ?? "")

        // S2 merges while S3 is still running -> S4 refills automatically WITHOUT another Continue!
        t.pr(1, "merged")
        XCTAssertNil(Missions.startGateRefusal(for: t.card(3).id, in: t.current, cards: t.cards, board: board(), useWorktree: true),
                     "S4 must be allowed to start once S2 frees a slot")
        XCTAssertTrue(Missions.continueAsks(on: board(), cards: t.cards).isEmpty, "S4 is in already-authorized Wave 2")
        let countBeforeRefill = t.rec.items.count
        await t.deliver()
        XCTAssertEqual(t.rec.items.count, countBeforeRefill + 1)
        let refillNote = try XCTUnwrap(t.rec.items.last?.text)
        XCTAssertTrue(refillNote.contains("S2") && refillNote.contains("Start S4"), refillNote)

        // S3 and S4 open PRs -> Wave 3 (S5) becomes continuable with a distinct ContinueAsk.id.
        t.pr(2, "open")
        t.pr(3, "open")
        let asksW3 = Missions.continueAsks(on: board(), cards: t.cards)
        XCTAssertEqual(asksW3.count, 1)
        let askW3 = try XCTUnwrap(asksW3.first)
        XCTAssertEqual(askW3.wave, 3)
        XCTAssertEqual(askW3.stageIndices, [4])
        XCTAssertNotEqual(askW3.id, askW2.id, "Wave 3 ContinueAsk.id must differ from Wave 2")
    }

    func testParallelStageLimitIsASettingWithADefaultAndACeiling() throws {
        let name = "mission-parallel-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }

        XCTAssertEqual(Missions.maxParallelStages(defaults), Missions.defaultMaxParallelStages, "Unset means the default")
        defaults.set(5, forKey: Missions.maxParallelStagesKey)
        XCTAssertEqual(Missions.maxParallelStages(defaults), 5)
        defaults.set(99, forKey: Missions.maxParallelStagesKey)
        XCTAssertEqual(Missions.maxParallelStages(defaults), Missions.maxStages, "Never more than a plan can hold")
        defaults.set(-3, forKey: Missions.maxParallelStagesKey)
        XCTAssertEqual(Missions.maxParallelStages(defaults), Missions.defaultMaxParallelStages, "Nonsense falls back to the default")
    }

    func testMatePromptStatesTheChosenParallelStageLimitEverywhere() {
        let key = Missions.maxParallelStagesKey
        let saved = UserDefaults.standard.object(forKey: key)
        defer { UserDefaults.standard.set(saved, forKey: key) }
        UserDefaults.standard.set(7, forKey: key)

        let prompt = MateSession.missions
        for phrase in ["can run up to 7 in parallel", "dispatching up to 7 ready", "start up to 7 ready stages", "(up to cap 7)"] {
            XCTAssertTrue(prompt.contains(phrase), "Missing: \(phrase)")
        }
        XCTAssertFalse(prompt.contains("up to 2"))
    }

    func testParallelLaunchSafetyCapStartingCardIDsWorktreeAndUnknownScopes() async throws {
        let t = try await buildingDAG(.runToEnd)
        let board = { t.store.board(t.board)! }
        t.pr(0, "merged") // S1 merged -> S2, S3, S4 all have satisfied prerequisites.

        // 1. Pre-await `startingCardIDs` counts toward concurrency cap 2!
        let twoStarting: Set<UUID> = [t.card(1).id, t.card(2).id]
        let raceCapRefusal = Missions.startGateRefusal(
            for: t.card(3).id, in: t.current, cards: t.cards, board: board(),
            startingCardIDs: twoStarting, useWorktree: true
        )
        XCTAssertNotNil(raceCapRefusal)
        XCTAssertTrue(raceCapRefusal?.contains("cap (2)") == true, raceCapRefusal ?? "")

        // Real concurrent `AgentMonitor.startAgent` race test: S2 and S3 suspend inside `startThread` while
        // `startingCardIDs` holds both pre-await; a 3rd concurrent launch (S4) must be refused by cap 2.
        t.store.syncMutate { data in
            guard let i = data.boards.firstIndex(where: { $0.id == t.board }) else { return }
            data.boards[i].t3 = T3Link(projectID: "p-1", projectTitle: "trailhead", workspaceRoot: "/tmp/repo")
        }
        t.monitor.isGitRepo = { _ in true }
        t.monitor.startThread = { req in
            try await Task.sleep(for: .milliseconds(150))
            return ("t-\(req.title ?? "x")", nil)
        }
        let launch1 = Task { await t.monitor.startAgent(cardID: t.card(1).id, useWorktree: true) }
        let launch2 = Task { await t.monitor.startAgent(cardID: t.card(2).id, useWorktree: true) }
        try await Task.sleep(for: .milliseconds(30))
        XCTAssertTrue(t.monitor.startingCardIDs.contains(t.card(1).id))
        XCTAssertTrue(t.monitor.startingCardIDs.contains(t.card(2).id))
        let thirdInFlight = await t.monitor.startAgent(cardID: t.card(3).id, useWorktree: true)
        XCTAssertNotNil(thirdInFlight, "3rd concurrent stage must be refused while 2 are in startingCardIDs")
        XCTAssertTrue(thirdInFlight?.contains("cap (2)") == true, thirdInFlight ?? "")
        let res1 = await launch1.value
        let res2 = await launch2.value
        XCTAssertNil(res1)
        XCTAssertNil(res2)

        // 2. Parallel sibling requires isolated worktrees (`worktree != false`).
        let noWorktreeRefusal = Missions.startGateRefusal(
            for: t.card(2).id, in: t.current, cards: t.cards, board: board(),
            startingCardIDs: [t.card(1).id], useWorktree: false
        )
        XCTAssertNotNil(noWorktreeRefusal)
        XCTAssertTrue(noWorktreeRefusal?.contains("isolated worktrees") == true, noWorktreeRefusal ?? "")

        // With isolated worktree and disjoint scopes -> allowed!
        t.store.setAgent(nil, for: t.card(1).id)
        t.store.setAgent(nil, for: t.card(2).id)
        XCTAssertNil(Missions.startGateRefusal(
            for: t.card(2).id, in: t.current, cards: t.cards, board: board(),
            startingCardIDs: [t.card(1).id], useWorktree: true
        ))

        // 3. Unknown (nil) writeScopes serializes against any active sibling, but runs alone cleanly.
        t.store.updateMissions(boardID: t.board) { $0[0].stages[2].writeScopes = nil }
        let unknownRefusal = Missions.startGateRefusal(
            for: t.card(2).id, in: t.current, cards: t.cards, board: board(),
            startingCardIDs: [t.card(1).id], useWorktree: true
        )
        XCTAssertNotNil(unknownRefusal)
        XCTAssertTrue(unknownRefusal?.contains("unknown write_scopes") == true, unknownRefusal ?? "")
        // When no sibling is active, nil writeScopes IS allowed (serialized alone).
        XCTAssertNil(Missions.startGateRefusal(
            for: t.card(2).id, in: t.current, cards: t.cards, board: board(),
            startingCardIDs: [], useWorktree: true
        ))

        // 4. Overlapping writeScopes at runtime refuses parallel launch.
        t.store.updateMissions(boardID: t.board) { $0[0].stages[2].writeScopes = ["Sources/Export/*.swift"] }
        let overlapRefusal = Missions.startGateRefusal(
            for: t.card(2).id, in: t.current, cards: t.cards, board: board(),
            startingCardIDs: [t.card(1).id], useWorktree: true
        )
        XCTAssertNotNil(overlapRefusal)
        XCTAssertTrue(overlapRefusal?.contains("overlapping write_scopes") == true, overlapRefusal ?? "")
    }

    func testMissionBriefAndStageListIncludeWaveDepsAndScopes() async throws {
        let t = try await buildingDAG(.pauseEachStage)
        let board = t.store.board(t.board)!
        let list = Missions.stageList(t.current)
        XCTAssertTrue(list.contains("[W1] S1") && list.contains("[W2] S2") && list.contains("deps: S1"), list)
        XCTAssertTrue(list.contains("Sources/Export/Writer.swift"), list)

        let brief = MateSession.missionBrief(t.current, board: board, cards: t.cards)
        XCTAssertTrue(brief.contains("[W2] S2") && brief.contains("deps: S1") && brief.contains("scopes: Sources/Export/Writer.swift"), brief)

        let approved = Missions.approvedMessage(t.current, cards: t.cards)
        XCTAssertTrue(approved.contains("[W2] S2") && approved.contains("Waves"), approved)
    }
}
