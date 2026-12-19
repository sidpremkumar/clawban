import XCTest
@testable import Clawban

/// Notifications say where they come from (the board, then the captain, a mission or a card's agent) and a click lands
/// on what they're about, in Clawban: a mission's question opens the mission's chat, "your turn" the agent's chat.
@MainActor
final class NotificationOriginTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-origin-\(UUID())/store.json")
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    private func store() -> (AppStore, Board) {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "OVH Migration", columns: Board.projectColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        return (store, store.board(b.id)!)
    }

    // MARK: Subtitles

    func testSubtitleNamesTheBoardThenWhoIsAsking() {
        let board = Board(name: "OVH Migration", columns: Board.projectColumns())
        XCTAssertEqual(NotificationOrigin.mate(board).subtitle, "OVH Migration › ⛵ Captain")
        XCTAssertEqual(NotificationOrigin.inbox(board).subtitle, "OVH Migration › 📥 Inbox")
        let mission = Mission(title: "Debezium claim-check", goal: "g")
        XCTAssertEqual(NotificationOrigin.mission(mission, on: board).subtitle,
                       "OVH Migration › 🎯 Mission: Debezium claim-check")
    }

    func testCardAgentUnderItsMissionUsesTheLinearID() {
        var board = Board(name: "OVH Migration", columns: Board.projectColumns())
        let mission = Mission(title: "Debezium claim-check", goal: "g")
        board.missions = [mission]
        var card = Card(boardID: board.id, columnID: board.columns[0].id, title: "Nightly migration of the claim table")
        card.linear = CardLinear(issueID: "i", identifier: "PLA-1999", url: "https://linear.app/x")
        card.agent = CardAgent(threadID: "t-1", status: .completed)
        card.missionID = mission.id

        let origin = NotificationOrigin.card(card, on: board)
        XCTAssertEqual(origin.speaker, .agent)
        XCTAssertEqual(origin.cardID, card.id)
        XCTAssertEqual(origin.subtitle, "OVH Migration › 🎯 Mission: Debezium claim-check › 🤖 Agent · PLA-1999")

        card.agent = nil
        card.linear = nil
        card.missionID = nil
        XCTAssertEqual(NotificationOrigin.card(card, on: board).subtitle,
                       "OVH Migration › Nightly migration of the claim table")
    }

    func testLongNamesAreCutToOneShortLine() {
        XCTAssertEqual(NotificationOrigin.short("Line one\nline two"), "Line one")
        let long = String(repeating: "a", count: 60)
        XCTAssertEqual(NotificationOrigin.short(long).count, 40)
        XCTAssertTrue(NotificationOrigin.short(long).hasSuffix("…"))
    }

    // MARK: The notification

    func testContentCarriesSubtitleGroupAndOriginForTheClick() throws {
        let board = Board(name: "OVH Migration", columns: Board.projectColumns())
        let origin = NotificationOrigin.mate(board)
        let content = AgentMonitor.notificationContent(title: "Captain has a question", body: "Ship it?",
                                                       link: .mate(board.id), urgent: true, origin: origin)
        XCTAssertEqual(content.subtitle, "OVH Migration › ⛵ Captain")
        XCTAssertEqual(content.threadIdentifier, "board-\(board.id.uuidString)", "Grouped by board in Notification Center")

        let tap = NotificationTap(userInfo: content.userInfo, title: content.title)
        XCTAssertEqual(tap.link, .mate(board.id))
        XCTAssertEqual(tap.origin, origin)
        XCTAssertEqual(tap.title, "Captain has a question")
    }

    func testContentWithoutOriginStaysAsBefore() {
        let content = AgentMonitor.notificationContent(title: "t", body: "b", link: nil, urgent: false)
        XCTAssertEqual(content.subtitle, "")
        XCTAssertEqual(content.threadIdentifier, "")
        XCTAssertNil(content.userInfo["origin"])
    }

    func testOriginIsWorkedOutFromTheLinkWhenTheSenderDidntSay() throws {
        let (store, board) = store()
        let card = try XCTUnwrap(store.addCard(title: "Fix it", boardID: board.id, columnID: board.columns[0].id))
        store.setAgent(CardAgent(threadID: "t-9", status: .running), for: card.id)
        XCTAssertEqual(NotificationOrigin.of(.card(card.id), in: store)?.speaker, .agent)
        XCTAssertEqual(NotificationOrigin.of(.mate(board.id), in: store)?.speaker, .mate)
        XCTAssertEqual(NotificationOrigin.of(.inbox(board.id), in: store)?.speaker, .inbox)
        XCTAssertNil(NotificationOrigin.of(.card(UUID()), in: store))
    }

    // MARK: Landing

    func testAgentChatLinkRoundTrips() throws {
        let id = UUID()
        let link = DeepLink.agentChat(id)
        XCTAssertEqual(link.string, "clawban://card/\(id.uuidString)/chat")
        XCTAssertEqual(DeepLink(url: link.url), link)
        XCTAssertEqual(DeepLink(url: DeepLink.card(id).url), .card(id))
    }

    func testYourTurnOpensTheAgentChatInClawban() {
        let id = UUID()
        XCTAssertEqual(Navigator.destination(for: NotificationTap(link: .card(id), t3Link: "t3://thread/x")), .agentChat(id))
        XCTAssertEqual(Navigator.destination(for: NotificationTap(link: .card(id))), .card(id))
        XCTAssertNil(Navigator.destination(for: NotificationTap(t3Link: "t3://thread/x")))
    }

    func testLandingNamesTheBoardCardAndWhoAsked() throws {
        let (store, board) = store()
        let card = try XCTUnwrap(store.addCard(title: "Fix it", boardID: board.id, columnID: board.columns[0].id))
        store.setAgent(CardAgent(threadID: "t-9", status: .completed), for: card.id)
        let tap = NotificationTap(link: .card(card.id), t3Link: "t3://thread/x", title: "Agent finished, your turn")
        let landing = try XCTUnwrap(Navigator.landing(for: tap, at: .agentChat(card.id), in: store))
        XCTAssertEqual(landing.boardID, board.id)
        XCTAssertEqual(landing.cardID, card.id)
        XCTAssertEqual(landing.t3Link, "t3://thread/x", "The bar offers T3")
        XCTAssertEqual(landing.text, "Agent finished, your turn — 🤖 Agent · Fix it")
        XCTAssertNil(Navigator.landing(for: tap, at: .card(UUID()), in: store), "Nothing to land on")
    }

    // MARK: Spotlight

    func testSpotlightPointsAtItsCardWithoutALandingBar() throws {
        let (store, board) = store()
        let card = try XCTUnwrap(store.addCard(title: "Fix it", boardID: board.id, columnID: board.columns[0].id))
        store.spotlight = CardSpotlight(cardID: card.id, boardID: board.id)
        XCTAssertNil(store.landing, "No notification bar for a card picked from the bar")
        XCTAssertEqual(store.pointedCard?.cardID, card.id)
        XCTAssertEqual(store.pointedCard?.boardID, board.id)
    }

    func testPointedCardIsTheNewerOfLandingAndSpotlight() {
        let board = UUID(), a = UUID(), b = UUID()
        let old = Date(timeIntervalSince1970: 100), new = Date(timeIntervalSince1970: 200)
        let landing = NotificationLanding(title: "t", boardID: board, cardID: a, at: old)
        let spot = CardSpotlight(cardID: b, boardID: board, at: new)

        XCTAssertNil(CardSpotlight.target(landing: nil, spotlight: nil))
        XCTAssertEqual(CardSpotlight.target(landing: landing, spotlight: nil)?.cardID, a)
        XCTAssertEqual(CardSpotlight.target(landing: nil, spotlight: spot)?.cardID, b)
        XCTAssertEqual(CardSpotlight.target(landing: landing, spotlight: spot)?.cardID, b)
        var later = landing
        later.at = Date(timeIntervalSince1970: 300)
        XCTAssertEqual(CardSpotlight.target(landing: later, spotlight: spot)?.cardID, a)
        var boardOnly = later
        boardOnly.cardID = nil
        XCTAssertEqual(CardSpotlight.target(landing: boardOnly, spotlight: spot)?.cardID, b,
                       "A landing on the board without a card doesn't take the spotlight's place")
        XCTAssertNil(CardSpotlight.target(landing: boardOnly, spotlight: nil))
    }

    // MARK: clawban_notify_user

    private func router(_ store: AppStore) -> ToolRouter {
        let r = ToolRouter(store: store, linear: nil, agents: nil)
        r.t3Projects = { [] }
        r.t3Threads = { _ in T3ThreadListing() }
        r.detectBranch = { _ in "main" }
        r.opener = { _ in true }
        r.t3Requests = { _ in [] }
        return r
    }

    final class Sent: @unchecked Sendable {
        var items: [(title: String, body: String, link: DeepLink?, origin: NotificationOrigin?)] = []
    }

    func testMissionMatesQuestionOpensTheMissionChat() async throws {
        let (store, board) = store()
        var m = Mission(title: "Debezium claim-check", goal: "g")
        m.mate = MateLink(threadID: "mm-1")
        store.updateMissions(boardID: board.id) { $0 = [m] }
        let r = router(store)
        let sent = Sent()
        r.notifier = { title, body, _, link, _, origin in sent.items.append((title, body, link, origin)) }

        let result = await r.call(name: "clawban_notify_user", arguments: ["message": "Snapshot or stream?"],
                                  context: ToolContext(t3ThreadID: "mm-1"))
        XCTAssertFalse(result.isError, result.text)
        let n = try XCTUnwrap(sent.items.first)
        XCTAssertEqual(n.link, .mission(m.id), "Not the board's captain chat: the question's picker is in the mission's")
        XCTAssertEqual(n.title, "Mission mate has a question")
        XCTAssertEqual(n.origin?.subtitle, "OVH Migration › 🎯 Mission: Debezium claim-check")
    }

    func testMatesQuestionAboutACardOpensTheChatAndAnUpdateOpensTheCard() async throws {
        let (store, board) = store()
        let card = try XCTUnwrap(store.addCard(title: "Fix it", boardID: board.id, columnID: board.columns[0].id))
        let r = router(store)
        let sent = Sent()
        r.notifier = { title, body, _, link, _, origin in sent.items.append((title, body, link, origin)) }

        _ = await r.call(name: "clawban_notify_user", arguments: ["message": "Retry?", "card": card.id.uuidString],
                         context: ToolContext(t3ThreadID: "mate-1"))
        _ = await r.call(name: "clawban_notify_user",
                         arguments: ["message": "Merged.", "card": card.id.uuidString, "kind": "update"],
                         context: ToolContext(t3ThreadID: "mate-1"))
        XCTAssertEqual(sent.items.count, 2)
        XCTAssertEqual(sent.items[0].link, .mate(board.id), "A question is answered in the chat")
        XCTAssertEqual(sent.items[0].body, "Fix it — Retry?")
        XCTAssertEqual(sent.items[0].origin?.speaker, .mate)
        XCTAssertEqual(sent.items[0].origin?.cardID, card.id, "The bar still points at the card")
        XCTAssertEqual(sent.items[1].link, .card(card.id))
    }
}
