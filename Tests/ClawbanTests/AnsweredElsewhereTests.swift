import XCTest
@testable import Clawban

/// Prompts the user already answered somewhere else: an Inbox item answered to the card's agent or in a mission
/// captain's chat, a mission question card answered by typing in the chat, and the notification of an item that is
/// resolved. Every send and read is a fake.
@MainActor
final class AnsweredElsewhereTests: XCTestCase {
    private var fileURL: URL!
    private let t0 = Date(timeIntervalSince1970: 1_000_000)

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-elsewhere-\(UUID())/store.json")
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    private final class Sent: @unchecked Sendable {
        private let lock = NSLock()
        private var _items: [(thread: String, text: String)] = []
        var items: [(thread: String, text: String)] { lock.withLock { _items } }
        func add(_ thread: String, _ text: String) { lock.withLock { _items.append((thread, text)) } }
    }

    private final class Messages: @unchecked Sendable {
        private let lock = NSLock()
        private var _latest: [String: T3UserMessages.Message] = [:]
        var latest: [String: T3UserMessages.Message] { get { lock.withLock { _latest } } set { lock.withLock { _latest = newValue } } }
    }

    private final class Clock: @unchecked Sendable { var now: Date; init(_ d: Date) { now = d } }

    private struct Fixture {
        var store: AppStore
        var monitor: AgentMonitor
        var sent: Sent
        var messages: Messages
        var clock: Clock
        var board: Board
        var card: Card
        var other: Card
    }

    private func make(handsOff: Bool = false) throws -> Fixture {
        let store = AppStore(fileURL: fileURL)
        var b = Board(name: "Work", columns: Board.projectColumns())
        b.t3 = T3Link(projectID: "p-1", projectTitle: "repo", workspaceRoot: "/nonexistent/repo")
        b.mate = MateLink(threadID: "mate-1")
        b.minion = MateLink(threadID: "minion-1")
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: .review))
        var card = try XCTUnwrap(store.addCard(title: "S2S auth", boardID: board.id, columnID: col.id))
        card.mateHandsOff = handsOff ? true : nil
        store.updateCard(card)
        store.setAgent(CardAgent(threadID: "t-1", status: .completed), for: card.id)
        let other = try XCTUnwrap(store.addCard(title: "Lint fix", boardID: board.id, columnID: col.id))

        let monitor = AgentMonitor(store: store)
        let sent = Sent(), messages = Messages(), clock = Clock(t0)
        monitor.mateBatchDelay = .milliseconds(1)
        monitor.postNotification = { _, _, _, _, _ in }
        monitor.sendToThread = { thread, text in sent.add(thread, text) }
        monitor.userMessages = { ids in messages.latest.filter { ids.contains($0.key) } }
        monitor.now = { clock.now }
        return Fixture(store: store, monitor: monitor, sent: sent, messages: messages, clock: clock,
                       board: try XCTUnwrap(store.board(board.id)), card: try XCTUnwrap(store.card(card.id)), other: other)
    }

    private func ask(_ summary: String, card: UUID?, kind: InboxItem.Kind = .decision, created: Date) -> InboxItem {
        InboxItem(kind: kind, summary: summary, detail: summary, cardID: card, createdAt: created)
    }

    private func flush(_ monitor: AgentMonitor) async throws {
        monitor.flushMateOutbox()
        try await Task.sleep(for: .milliseconds(50))
    }

    private func typeInT3(_ f: Fixture, _ text: String) async {
        f.messages.latest = ["t-1": .init(id: "i-0", text: "earlier")]
        await f.monitor.reportUserMessages()
        f.messages.latest = ["t-1": .init(id: "i-1", text: text)]
        await f.monitor.reportUserMessages()
    }

    // MARK: Answered to the card's agent

    func testMessageToTheAgentCarriesTheCardsOpenItemsAndHoldsTheirNotification() async throws {
        let f = try make()
        let mine = ask("Approve the S2S auth proposal?", card: f.card.id, created: t0 - 3600)
        let fyi = ask("Checks are green", card: f.card.id, kind: .fyi, created: t0 - 3600)
        let elsewhere = ask("Who fixes lint?", card: f.other.id, created: t0 - 3600)
        for i in [mine, fyi, elsewhere] { f.store.addInboxItem(i, to: f.board.id) }

        await typeInT3(f, "Approved, go with the JWT option")
        try await flush(f.monitor)

        XCTAssertEqual(f.sent.items.map(\.thread), ["minion-1"])
        let text = f.sent.items[0].text
        XCTAssertTrue(text.contains("Approved, go with the JWT option"), text)
        XCTAssertTrue(text.contains("Still open in the Inbox about this card: \(mine.id) [Decision]"), text)
        XCTAssertTrue(text.contains("clawban_inbox_resolve"), text)
        XCTAssertFalse(text.contains(fyi.id), "An FYI asks nothing")
        XCTAssertFalse(text.contains(elsewhere.id), "Only this card's items")

        XCTAssertEqual(f.store.inboxItem(mine.id)?.item.userSpokeAt, t0)
        XCTAssertNil(f.store.inboxItem(elsewhere.id)?.item.userSpokeAt)
    }

    func testMessageWithoutOpenItemsIsToldAsBefore() async throws {
        let f = try make()
        await typeInT3(f, "Skip the migration")
        try await flush(f.monitor)
        XCTAssertEqual(f.sent.items.count, 1)
        XCTAssertFalse(f.sent.items[0].text.contains("Still open in the Inbox"))
    }

    func testHandsOffCardStillTellsTheMinionAboutItsItemsOnly() async throws {
        let f = try make(handsOff: true)
        await typeInT3(f, "nothing to see here")
        try await flush(f.monitor)
        XCTAssertTrue(f.sent.items.isEmpty, "A hands-off card with nothing in the Inbox stays quiet")

        let item = ask("Approve the S2S auth proposal?", card: f.card.id, created: t0 - 60)
        f.store.addInboxItem(item, to: f.board.id)
        f.messages.latest = ["t-1": .init(id: "i-2", text: "baseline")]
        await f.monitor.reportUserMessages()
        f.messages.latest = ["t-1": .init(id: "i-3", text: "Approved")]
        await f.monitor.reportUserMessages()
        try await flush(f.monitor)
        XCTAssertEqual(f.sent.items.map(\.thread), ["minion-1"])
        let text = f.sent.items[0].text
        XCTAssertTrue(text.contains("isn't yours to steer"), text)
        XCTAssertTrue(text.contains(item.id), text)
    }

    func testMessageSentFromClawbanCarriesTheItemsToo() async throws {
        let f = try make()
        let item = ask("Approve it?", card: f.card.id, kind: .action, created: t0 - 60)
        f.store.addInboxItem(item, to: f.board.id)
        f.monitor.tellUserMessaged(f.card, "yes, approved", via: "Clawban")
        try await flush(f.monitor)
        XCTAssertTrue(f.sent.items.first?.text.contains("\(item.id) [Action]") == true, f.sent.items.first?.text ?? "")
        XCTAssertNotNil(f.store.inboxItem(item.id)?.item.userSpokeAt)
    }

    // MARK: Notifications

    func testNotificationWaitsAfterTheUserSpokeElsewhere() {
        var item = ask("Pick", card: nil, created: t0)
        item.digestedAt = t0
        item.reviewedAt = t0 + 60
        let later = t0 + 120
        XCTAssertTrue(InboxActions.shouldNotify(item, now: later))
        item.userSpokeAt = later - 60
        XCTAssertFalse(InboxActions.shouldNotify(item, now: later), "The thread that heard them gets its chance")
        XCTAssertTrue(InboxActions.shouldNotify(item, now: later - 60 + InboxActions.notifyAnywayAfter), "Not forever")
    }

    func testResolvedItemTakesItsNotificationBack() async throws {
        let f = try make()
        var withdrawn: [String] = []
        f.monitor.inboxNotificationWithdrawer = { withdrawn.append($0) }
        f.monitor.inboxNotifier = { _, _, _, _ in }
        f.monitor.canMessageThreads = { true }
        f.monitor.restartThread = { _ in 0 }
        f.monitor.recentTranscript = { _ in [] }
        f.monitor.latestRun = { _ in InboxActions.LatestRun(active: true, endedAt: nil) }
        var item = ask("Pick", card: nil, created: t0 - 3600)
        item.digestedAt = t0 - 3500
        item.reviewedAt = t0 - 3400
        f.store.addInboxItem(item, to: f.board.id)
        await f.monitor.sendInboxDigests()
        XCTAssertNotNil(f.store.inboxItem(item.id)?.item.notifiedAt, "Reviewed by the captain and left open")
        XCTAssertTrue(withdrawn.isEmpty)

        f.store.resolveInboxItem(item.id, boardID: f.board.id, resolution: "Withdrawn: answered to the agent")
        f.clock.now += AgentMonitor.digestCheckInterval
        await f.monitor.sendInboxDigests()
        XCTAssertEqual(withdrawn, ["inbox-\(item.id)-"])
        f.clock.now += AgentMonitor.digestCheckInterval
        await f.monitor.sendInboxDigests()
        XCTAssertEqual(withdrawn.count, 1, "Once")
    }

    // MARK: Answered in a captain's chat

    func testComposerNoteForTheBoardMateAndAMissionMate() throws {
        let f = try make()
        var mission = Mission(title: "S2S", goal: "Services authenticate to each other")
        mission.phase = .planning
        mission.mate = MateLink(threadID: "mission-mate-1")
        mission.questions = [MissionQuestion(question: "Which token lifetime?")]
        f.store.updateMissions(boardID: f.board.id) { $0.append(mission) }
        var card = try XCTUnwrap(f.store.card(f.card.id))
        card.missionID = mission.id
        f.store.updateCard(card)

        var fresh = ask("Fresh one", card: f.other.id, created: t0)
        fresh.digestedAt = nil
        var lint = ask("Who fixes lint?", card: f.other.id, created: t0 - 60)
        lint.digestedAt = t0
        var s2s = ask("Approve the S2S proposal?", card: f.card.id, kind: .action, created: t0 - 120)
        s2s.digestedAt = t0
        s2s.discussedAt = t0
        let fyi = ask("FYI only", card: f.card.id, kind: .fyi, created: t0)
        for i in [fresh, lint, s2s, fyi] { f.store.addInboxItem(i, to: f.board.id) }
        let board = try XCTUnwrap(f.store.board(f.board.id))
        let cards = f.store.cards(in: board.id)

        let toMate = InboxActions.composerNote(board: board, threadID: "mate-1", cards: cards)
        XCTAssertEqual(toMate.firstTold, [fresh.id, fyi.id], "Everything it hasn't heard about, as before")
        XCTAssertTrue(toMate.text.contains(InboxActions.busyNoteMarker))
        XCTAssertTrue(toMate.text.contains(InboxActions.stillOpenMarker))
        XCTAssertTrue(toMate.text.contains(lint.id) && toMate.text.contains(s2s.id), "Held items too")
        XCTAssertTrue(toMate.spokeAbout.isEmpty)

        let toMission = InboxActions.composerNote(board: board, threadID: "mission-mate-1", cards: cards)
        XCTAssertTrue(toMission.firstTold.isEmpty, "The board's captain still triages")
        XCTAssertEqual(toMission.spokeAbout, [s2s.id], "Its mission's cards")
        let text = toMission.text
        XCTAssertTrue(text.hasPrefix("\n\n" + InboxActions.stillOpenMarker), text)
        let s2sAt = try XCTUnwrap(text.range(of: s2s.id)), lintAt = try XCTUnwrap(text.range(of: lint.id))
        XCTAssertLessThan(s2sAt.lowerBound, lintAt.lowerBound, "Its own mission's items first")
        XCTAssertFalse(text.contains(fyi.id))
        XCTAssertTrue(text.contains(Missions.questionsNoteMarker) && text.contains("Q1 Which token lifetime?"), text)

        XCTAssertEqual(InboxActions.composerNote(board: board, threadID: "minion-1", cards: cards), .init())
        XCTAssertEqual(InboxActions.composerNote(board: board, threadID: nil, cards: cards), .init())

        XCTAssertEqual(MateTranscript.stripInboxNote("Approved." + toMission.text), "Approved.")
        XCTAssertEqual(MateTranscript.stripInboxNote("Approved." + toMate.text), "Approved.")
    }

    func testMissionMateResolvesTheBoardsItemAndTheMinionHearsIt() async throws {
        let f = try make()
        var mission = Mission(title: "S2S", goal: "Services authenticate to each other")
        mission.phase = .build
        mission.mate = MateLink(threadID: "mission-mate-1")
        f.store.updateMissions(boardID: f.board.id) { $0.append(mission) }
        let item = ask("Approve the S2S proposal?", card: f.card.id, kind: .action, created: t0)
        f.store.addInboxItem(item, to: f.board.id)
        let r = ToolRouter(store: f.store, linear: nil, agents: f.monitor)
        let sent = Sent()
        r.t3Send = { thread, text in sent.add(thread, text) }
        let res = await r.call(name: "clawban_inbox_resolve", arguments: ["item": item.id, "answer": "Approved as-is"],
                               context: ToolContext(t3ThreadID: "mission-mate-1"))
        XCTAssertFalse(res.isError, res.text)
        XCTAssertFalse(f.store.inboxItem(item.id)?.item.isOpen ?? true)
        XCTAssertEqual(sent.items.map(\.thread), ["minion-1"])
        XCTAssertTrue(sent.items[0].text.contains("Approved as-is"))
    }

    // MARK: Mission question cards answered in the chat

    func testMissionMateRecordsAnAnswerTypedInTheChat() async throws {
        let f = try make()
        var mission = Mission(title: "S2S", goal: "Services authenticate to each other")
        mission.phase = .planning
        let q1 = MissionQuestion(question: "Which token lifetime?"), q2 = MissionQuestion(question: "Rotate keys how?")
        mission.questions = [q1, q2]
        f.store.updateMissions(boardID: f.board.id) { $0.append(mission) }
        let r = ToolRouter(store: f.store, linear: nil, agents: f.monitor)
        let mate = ToolContext(t3ThreadID: "mate-1")

        let res = await r.call(name: "clawban_update_mission",
                               arguments: ["decided": [["question": "Q2", "answer": "Monthly, by hand"]]], context: mate)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertTrue(res.text.contains("Recorded D1"), res.text)
        var m = try XCTUnwrap(f.store.board(f.board.id)?.allMissions.first)
        XCTAssertEqual(m.questions.map(\.id), [q1.id], "Its card is gone")
        XCTAssertEqual(m.decisions.map(\.answer), ["Monthly, by hand"])
        XCTAssertEqual(m.decisions.first?.question, "Rotate keys how?")

        let byText = await r.call(name: "clawban_update_mission",
                                  arguments: ["decided": [["question": "which token LIFETIME?", "answer": "1 hour"]]], context: mate)
        XCTAssertFalse(byText.isError, byText.text)
        m = try XCTUnwrap(f.store.board(f.board.id)?.allMissions.first)
        XCTAssertTrue(m.questions.isEmpty)
        XCTAssertEqual(m.decisions.map(\.tag), ["D1", "D2"])

        let gone = await r.call(name: "clawban_update_mission",
                                arguments: ["decided": [["question": "Q1", "answer": "again"]]], context: mate)
        XCTAssertTrue(gone.isError, "Nothing waits any more")
        let blank = await r.call(name: "clawban_update_mission", arguments: ["decided": "Q1"], context: mate)
        XCTAssertTrue(blank.isError)
    }

    // MARK: Mission decisions asked in the board's chat

    func testBoardTabAsksEachMissionsFirstWaitingDecision() {
        var b = Board(name: "Work", columns: Board.projectColumns())
        var lake = Mission(title: "Lake", goal: "g"); lake.phase = .planning
        let q1 = MissionQuestion(question: "Cap?"), q2 = MissionQuestion(question: "Region?")
        lake.questions = [q1, q2]
        var quiet = Mission(title: "Quiet", goal: "g"); quiet.phase = .build
        var proposed = Mission(title: "Proposed", goal: "g"); proposed.questions = [MissionQuestion(question: "Not yet?")]
        var done = Mission(title: "Done", goal: "g"); done.phase = .done; done.questions = [MissionQuestion(question: "Old?")]
        b.missions = [lake, quiet, proposed, done]

        let asks = Missions.waitingAsks(on: b)
        XCTAssertEqual(asks.map(\.question.id), [q1.id], "One per open mission past its proposal, its first decision")
        XCTAssertEqual(asks.first?.waiting, 2)
        XCTAssertEqual(Missions.boardQuestionsNote(Board(name: "Empty", columns: [])), "")
    }

    func testTheBoardMateHearsMissionDecisionsWithOrWithoutAMinion() throws {
        let f = try make()
        var mission = Mission(title: "Lake", goal: "CDC to the lake")
        mission.phase = .planning
        mission.mate = MateLink(threadID: "mission-mate-1")
        mission.questions = [MissionQuestion(question: "What cap should prod get?")]
        f.store.updateMissions(boardID: f.board.id) { $0.append(mission) }

        for minion in [true, false] {
            if !minion { f.store.setMinion(nil, for: f.board.id) }
            let board = try XCTUnwrap(f.store.board(f.board.id))
            let note = InboxActions.composerNote(board: board, threadID: "mate-1", cards: f.store.cards(in: board.id))
            XCTAssertTrue(note.text.contains(Missions.boardQuestionsNoteMarker), note.text)
            XCTAssertTrue(note.text.contains("Q1 What cap should prod get?") && note.text.contains(mission.id.uuidString), note.text)
            XCTAssertEqual(MateTranscript.stripInboxNote("16GB." + note.text), "16GB.")
            let toMission = InboxActions.composerNote(board: board, threadID: "mission-mate-1", cards: f.store.cards(in: board.id))
            XCTAssertFalse(toMission.text.contains(Missions.boardQuestionsNoteMarker), "Its own note says it already")
        }
    }

    func testBoardMateRecordsAMissionsDecisionAndItsMateHearsIt() async throws {
        let f = try make()
        var mission = Mission(title: "Lake", goal: "CDC to the lake")
        mission.phase = .planning
        mission.mate = MateLink(threadID: "mission-mate-1")
        let q = MissionQuestion(question: "What cap should prod get?")
        mission.questions = [q, MissionQuestion(question: "Which region?")]
        f.store.updateMissions(boardID: f.board.id) { $0.append(mission) }
        let r = ToolRouter(store: f.store, linear: nil, agents: f.monitor)
        let sent = Sent()
        r.t3Send = { thread, text in sent.add(thread, text) }

        let res = await r.call(name: "clawban_update_mission",
                               arguments: ["mission": mission.id.uuidString, "decided": [["question": "Q1", "answer": "16GB"]]],
                               context: ToolContext(t3ThreadID: "mate-1"))
        XCTAssertFalse(res.isError, res.text)
        XCTAssertTrue(res.text.contains("Passed on to the mission's mate"), res.text)
        XCTAssertEqual(sent.items.map(\.thread), ["mission-mate-1"])
        XCTAssertEqual(sent.items.first?.text, "[Clawban] Decision D1 on mission \"Lake\" (the user's words): What cap should prod get? -> 16GB")
        let m = try XCTUnwrap(f.store.board(f.board.id)?.allMissions.first)
        XCTAssertEqual(m.questions.map(\.question), ["Which region?"])

        // The mission's own mate recording an answer is told nothing: it made the record.
        let own = await r.call(name: "clawban_update_mission", arguments: ["decided": [["question": "Q1", "answer": "us-east-1"]]],
                               context: ToolContext(t3ThreadID: "mission-mate-1"))
        XCTAssertFalse(own.isError, own.text)
        XCTAssertFalse(own.text.contains("Passed on"), own.text)
        XCTAssertEqual(sent.items.count, 1)
    }

    func testFindQuestion() {
        var m = Mission(title: "t", goal: "g")
        let a = MissionQuestion(question: "First?"), b = MissionQuestion(question: "Second?")
        m.questions = [a, b]
        XCTAssertEqual(Missions.findQuestion("Q2", in: m)?.id, b.id)
        XCTAssertEqual(Missions.findQuestion("q1", in: m)?.id, a.id)
        XCTAssertEqual(Missions.findQuestion(b.id.uuidString, in: m)?.id, b.id)
        XCTAssertEqual(Missions.findQuestion("  first? ", in: m)?.id, a.id)
        XCTAssertNil(Missions.findQuestion("Q3", in: m))
        XCTAssertEqual(Missions.questionsNote(Mission(title: "t", goal: "g")), "")
    }
}
