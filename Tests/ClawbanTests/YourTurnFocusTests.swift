import XCTest
@testable import Clawban

final class YourTurnFocusTests: XCTestCase {
    private let t0 = Date(timeIntervalSince1970: 1_000_000)

    private func fixture() throws -> (board: Board, mission: Mission, a: Card, b: Card, loose: Card) {
        var board = Board(name: "B", columns: Board.projectColumns())
        board.mate = MateLink(threadID: "mate-1")
        // The captain doesn't hear this board's events, so a finished card is the person's (the mate-has-it cases
        // below turn it back on).
        board.notifyMate = false
        let col = try XCTUnwrap(board.column(for: .inProgress)).id
        func card(_ title: String, finished: TimeInterval, mission: UUID? = nil) -> Card {
            var c = Card(boardID: board.id, columnID: col, title: title)
            c.agent = CardAgent(threadID: title, status: .completed, lastFinishedAt: t0 + finished)
            c.missionID = mission
            return c
        }
        var mission = Mission(title: "M", goal: "g")
        var a = card("A", finished: 100), b = card("B", finished: 0)
        var s1 = MissionStage(title: "one", brief: ""), s2 = MissionStage(title: "two", brief: "")
        s1.cardID = a.id
        s2.cardID = b.id
        mission.stages = [s1, s2]
        a.missionID = mission.id
        b.missionID = mission.id
        board.missions = [mission]
        let loose = card("Loose", finished: -500)
        return (board, mission, a, b, loose)
    }

    func testOrderPutsMissionCardsFirstThenLongestWait() throws {
        let f = try fixture()
        let cards = [f.loose, f.a, f.b]
        let ids = YourTurnFocus.order(cards.map(\.id), card: { id in cards.first { $0.id == id } }, board: f.board)
        XCTAssertEqual(ids, [f.b.id, f.a.id, f.loose.id], "Mission cards by wait, then the rest")
    }

    func testDetailShowsStageTheMatesAskAndTheWait() throws {
        var f = try fixture()
        XCTAssertEqual(YourTurnFocus.detail(for: f.a, on: f.board, now: t0 + 100 + 3 * 3600),
                       "S1  ·  waiting for the captain's summary  ·  3h")
        f.board.inbox = [InboxItem(kind: .action, summary: "Run terraform apply in monitoring/", detail: "", cardID: f.a.id,
                                   createdAt: t0 + 200)]
        XCTAssertEqual(YourTurnFocus.detail(for: f.a, on: f.board, now: t0 + 200 + 2 * 3600),
                       "S1  ·  Run terraform apply in monitoring/  ·  2h", "The wait counts from the captain's ask")
    }

    func testWaitingCountForMission() throws {
        let f = try fixture()
        XCTAssertEqual(YourTurnFocus.waitingCount(for: f.mission, cards: [f.a, f.b, f.loose], board: f.board), 2)
    }

    func testReminderWaitsThenRepeatsDailyThreeTimes() throws {
        let f = try fixture()
        var card = f.a
        let since = t0 + 100
        let after: TimeInterval = 4 * 3600
        XCTAssertNil(YourTurnFocus.reminderDue(card, on: f.board, now: since + 3 * 3600, after: after), "Not before the delay")
        var state = try XCTUnwrap(YourTurnFocus.reminderDue(card, on: f.board, now: since + 4 * 3600, after: after))
        XCTAssertEqual(state.count, 1)
        card.agent?.reminder = state
        XCTAssertNil(YourTurnFocus.reminderDue(card, on: f.board, now: since + 20 * 3600, after: after), "Once a day")
        state = try XCTUnwrap(YourTurnFocus.reminderDue(card, on: f.board, now: since + 29 * 3600, after: after))
        XCTAssertEqual(state.count, 2)
        card.agent?.reminder = Nudger.State(since: since, count: 3, lastAt: since + 60 * 3600)
        XCTAssertNil(YourTurnFocus.reminderDue(card, on: f.board, now: since + 90 * 3600, after: after), "Three at most")
        card.agent?.lastFinishedAt = since + 80 * 3600
        XCTAssertNotNil(YourTurnFocus.reminderDue(card, on: f.board, now: since + 90 * 3600, after: 3600), "A new wait starts over")
    }

    func testReminderStopsWhenThePersonHasItOrItIsNotTheirs() throws {
        var f = try fixture()
        let now = t0 + 100 + 6 * 3600
        let after: TimeInterval = 4 * 3600
        XCTAssertNotNil(YourTurnFocus.reminderDue(f.a, on: f.board, now: now, after: after))
        var item = InboxItem(kind: .action, summary: "Apply", detail: "", cardID: f.a.id, createdAt: t0 + 100)
        f.board.inbox = [item]
        XCTAssertNotNil(YourTurnFocus.reminderDue(f.a, on: f.board, now: now, after: after))
        item.discussedAt = now - 60
        f.board.inbox = [item]
        XCTAssertNil(YourTurnFocus.reminderDue(f.a, on: f.board, now: now, after: after), "Being talked through with the captain")
        f.board.inbox = []
        var hands = f.a
        hands.mateHandsOff = true
        XCTAssertNil(YourTurnFocus.reminderDue(hands, on: f.board, now: now, after: after), "Hands-off cards are the user's")
        var running = f.a
        running.agent?.status = .running
        XCTAssertNil(YourTurnFocus.reminderDue(running, on: f.board, now: now, after: after), "Not waiting any more")
        XCTAssertNil(YourTurnFocus.reminderDue(f.a, on: f.board, now: t0 + 100 + 8 * 24 * 3600, after: after), "Old waits are left")
    }

    func testReminderTextNamesTheAsk() throws {
        var f = try fixture()
        f.board.inbox = [InboxItem(kind: .action, summary: "Run terraform apply", detail: "", cardID: f.a.id, createdAt: t0)]
        let state = Nudger.State(since: t0, count: 2, lastAt: t0)
        let text = YourTurnFocus.reminderText(for: f.a, on: f.board, state: state, now: t0 + 5 * 3600)
        XCTAssertEqual(text.title, "Still waiting on you (5h)")
        XCTAssertEqual(text.body, "A — Run terraform apply")
    }

    // MARK: The captain gets the first try

    func testReminderWaitsWhileTheMateHasIt() throws {
        var f = try fixture()
        f.board.notifyMate = true
        let since = t0 + 100
        let after: TimeInterval = 4 * 3600
        XCTAssertTrue(Nudger.mateHasIt(f.a, on: f.board, now: since + 5 * 3600))
        XCTAssertFalse(f.board.awaitsUser(f.a, now: since + 5 * 3600), "Not the person's turn while the captain has it")
        XCTAssertTrue(f.board.mateHasIt(f.a, now: since + 5 * 3600))
        XCTAssertNil(YourTurnFocus.reminderDue(f.a, on: f.board, now: since + 5 * 3600, after: after),
                     "The captain is still on it: no ping")

        // A captain decision the captain hasn't reviewed yet is still the captain's.
        var item = InboxItem(kind: .decision, summary: "Pick", detail: "", cardID: f.a.id, createdAt: since + 60)
        f.board.minion = MateLink(threadID: "minion-1")
        f.board.inbox = [item]
        XCTAssertTrue(Nudger.mateHasIt(f.a, on: f.board, now: since + 5 * 3600))

        // Once the captain reviewed it and left it for the person, it's theirs.
        item.reviewedAt = since + 120
        f.board.inbox = [item]
        XCTAssertFalse(Nudger.mateHasIt(f.a, on: f.board, now: since + 5 * 3600))
        XCTAssertNotNil(YourTurnFocus.reminderDue(f.a, on: f.board, now: since + 5 * 3600, after: after))
    }

    func testTheMateLetsGoWhenItsNudgesAreSpentOrTheWaitIsOld() throws {
        var f = try fixture()
        f.board.notifyMate = true
        let since = t0 + 100
        var card = f.a
        card.agent?.nudge = Nudger.State(since: since, count: Nudger.maxNudges - 1, lastAt: since + 2 * 3600)
        XCTAssertTrue(Nudger.mateHasIt(card, on: f.board, now: since + 5 * 3600), "A nudge is still to come")
        card.agent?.nudge = Nudger.State(since: since, count: Nudger.maxNudges, lastAt: since + 4 * 3600)
        XCTAssertFalse(Nudger.mateHasIt(card, on: f.board, now: since + 5 * 3600), "Nudges spent: the person's turn")
        XCTAssertTrue(f.board.awaitsUser(card, now: since + 5 * 3600))
        card.agent?.nudge = Nudger.State(since: since - 999, count: Nudger.maxNudges, lastAt: since - 1)
        XCTAssertTrue(Nudger.mateHasIt(card, on: f.board, now: since + 5 * 3600), "An older wait's nudges don't count")
        XCTAssertFalse(Nudger.mateHasIt(f.a, on: f.board, now: since + Nudger.maxAge + 60), "Too old to be the captain's")
    }

    func testNobodyHasItWithoutAMateOrWhenHandsOffOrBusy() throws {
        var f = try fixture()
        f.board.notifyMate = true
        let now = t0 + 100 + 5 * 3600
        var hands = f.a
        hands.mateHandsOff = true
        XCTAssertFalse(Nudger.mateHasIt(hands, on: f.board, now: now))
        var running = f.a
        running.agent?.status = .running
        XCTAssertFalse(Nudger.mateHasIt(running, on: f.board, now: now), "Not waiting any more")
        f.board.mate = nil
        XCTAssertFalse(Nudger.mateHasIt(f.a, on: f.board, now: now), "No captain on the board")
    }
}
