import XCTest
@testable import Clawban

/// Mission mates in the captain panel (docs/missions.md): which conversation a tab shows (`MissionMates.chatRoute`), and
/// the user's side of the Captains message board (`MateBoardPost`). No windows.
@MainActor
final class MissionChatRouteTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        MissionMates.resetForTesting()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-mmchat-\(UUID())/store.json")
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }

    override func tearDown() {
        MissionMates.resetForTesting()
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    private func mission(_ title: String = "Offline mode", phase: MissionPhase = .build, mate: MateLink? = nil) -> Mission {
        var m = Mission(title: title, goal: "g")
        m.phase = phase
        m.mate = mate
        return m
    }

    private func settled(_ id: String) -> MateLink {
        var link = MateLink(threadID: id)
        link.settled = true
        return link
    }

    // MARK: Which conversation a tab shows

    func testTheBoardTabShowsTheBoardMate() {
        XCTAssertEqual(MissionMates.chatRoute(for: nil), .board)
        XCTAssertNil(MissionMates.ChatRoute.board.missionMate)
        XCTAssertNil(MissionMates.ChatRoute.board.note)
    }

    func testAMissionWithItsOwnMateShowsThatMate() {
        let own = MateLink(threadID: "mm-1")
        let route = MissionMates.chatRoute(for: mission(mate: own))
        XCTAssertEqual(route, .own(own))
        XCTAssertEqual(route.missionMate?.threadID, "mm-1")
        XCTAssertNil(route.note, "No note once the mission has its own mate")
    }

    func testAMissionFromBeforeMissionMatesStaysOnTheBoardMateWhileItIsHandedOff() {
        let route = MissionMates.chatRoute(for: mission(mate: nil))
        XCTAssertEqual(route, .boardFallback(handingOff: true))
        XCTAssertNil(route.missionMate)
        XCTAssertEqual(route.note, "handing off…")
    }

    func testASettledMateOnAnOpenMissionFallsBackToTheBoardMate() {
        let route = MissionMates.chatRoute(for: mission(mate: settled("mm-old")))
        XCTAssertNil(route.missionMate)
        XCTAssertEqual(route, .boardFallback(handingOff: true))
    }

    func testAfterAFailedStartTheTabSaysWithBoardMateEvenOnceARetryIsAllowed() {
        let m = mission(mate: nil)
        let failed = Date(timeIntervalSince1970: 1_000_000)
        MissionMates.failedAt[m.id] = failed
        XCTAssertEqual(MissionMates.chatRoute(for: m, now: failed.addingTimeInterval(10)), .boardFallback(handingOff: false))
        XCTAssertEqual(MissionMates.chatRoute(for: m, now: failed.addingTimeInterval(10)).note, "with board captain")
        XCTAssertEqual(MissionMates.chatRoute(for: m, now: failed.addingTimeInterval(MissionMates.retryAfter + 1)),
                       .boardFallback(handingOff: false), "Nothing retries until the tab is opened again")
    }

    func testAStartInFlightSaysHandingOff() async throws {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Trailhead", columns: Board.projectColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        let m = mission(mate: nil)
        store.updateMissions(boardID: b.id) { $0 = [m] }
        let release = AsyncStream<Void>.makeStream()
        let task = Task {
            await MissionMates.ensureMate(boardID: b.id, missionID: m.id, store: store, handoff: true, start: { bid, mid, s, _ in
                for await _ in release.stream { break }
                let link = MateLink(threadID: "mm-new")
                s.setMissionMate(link, missionID: mid, boardID: bid)
                return link
            })
        }
        for _ in 0..<20 where !MissionMates.starting.contains(m.id) { await Task.yield() }
        XCTAssertTrue(MissionMates.starting.contains(m.id))
        XCTAssertEqual(MissionMates.chatRoute(for: m), .boardFallback(handingOff: true))
        release.continuation.yield()
        release.continuation.finish()
        _ = await task.value
        let handed = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(MissionMates.chatRoute(for: handed).missionMate?.threadID, "mm-new")
    }

    // MARK: The Captains composer

    private func boardWithMissions() -> (AppStore, UUID, [Mission]) {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Trailhead", columns: Board.projectColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        let list = [
            mission("Offline mode", phase: .build, mate: MateLink(threadID: "mm-offline")),
            mission("Legacy", phase: .build, mate: nil),
            mission("Settled", phase: .checks, mate: settled("mm-settled")),
            mission("Done", phase: .done, mate: MateLink(threadID: "mm-done")),
            mission("Sync", phase: .planning, mate: MateLink(threadID: "mm-sync")),
        ]
        store.updateMissions(boardID: b.id) { $0 = list }
        return (store, b.id, list)
    }

    func testRecipientsAreTheBoardMateThenOpenMissionsWithTheirOwnMate() {
        let (store, b, list) = boardWithMissions()
        let r = MateBoardPost.recipients(board: store.board(b)!)
        XCTAssertEqual(r.map(\.label), ["Board captain", "Offline mode", "Sync"])
        XCTAssertEqual(r.map(\.link.threadID), ["mate-1", "mm-offline", "mm-sync"])
        XCTAssertEqual(r[0].id, MateBoardPost.boardID)
        XCTAssertNil(r[0].missionID)
        XCTAssertEqual(r[0].to, MateMessage.boardMate)
        XCTAssertEqual(r[1].missionID, list[0].id)
        XCTAssertEqual(r[1].to, MateMessage.missionMate("Offline mode"))
    }

    func testNoBoardMateNoBoardRecipient() {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Empty", columns: Board.projectColumns()))
        XCTAssertEqual(MateBoardPost.recipients(board: store.board(b.id)!), [])
    }

    final class Sent: @unchecked Sendable {
        var items: [(thread: String, text: String, automated: Bool)] = []
    }

    func testSendingRecordsTheUsersMessageAndDeliversItPrefixed() async throws {
        let (store, b, list) = boardWithMissions()
        let to = MateBoardPost.recipients(board: store.board(b)!)[1]
        let sent = Sent()
        let error = await MateBoardPost.send("  Use the 50 MB cap  ", to: to, boardID: b, store: store,
                                             sender: { link, text, automated in sent.items.append((link.threadID, text, automated)) })
        XCTAssertNil(error)
        let posts = try XCTUnwrap(store.board(b)?.mateMessages)
        XCTAssertEqual(posts.count, 1)
        XCTAssertEqual(posts[0].from, MateMessage.user)
        XCTAssertEqual(posts[0].to, MateMessage.missionMate("Offline mode"))
        XCTAssertEqual(posts[0].missionID, list[0].id)
        XCTAssertEqual(posts[0].text, "Use the 50 MB cap")
        XCTAssertEqual(sent.items.count, 1)
        XCTAssertEqual(sent.items[0].thread, "mm-offline")
        XCTAssertFalse(sent.items[0].automated, "The user's words, not a Clawban note")
        XCTAssertTrue(sent.items[0].text.hasPrefix("[Message board] From the user: Use the 50 MB cap"), sent.items[0].text)
        XCTAssertTrue(sent.items[0].text.contains("clawban_post_to_board"))
    }

    func testSendingToTheBoardMateTellsItHowToReachAMissionMate() async {
        let (store, b, _) = boardWithMissions()
        let to = MateBoardPost.recipients(board: store.board(b)!)[0]
        let sent = Sent()
        await MateBoardPost.send("How are the missions?", to: to, boardID: b, store: store,
                                 sender: { link, text, automated in sent.items.append((link.threadID, text, automated)) })
        XCTAssertEqual(sent.items.map(\.thread), ["mate-1"])
        XCTAssertTrue(sent.items[0].text.contains("clawban_tell_mission_mate"))
        XCTAssertEqual(store.board(b)?.mateMessages?.last?.to, MateMessage.boardMate)
        XCTAssertNil(store.board(b)?.mateMessages?.last?.missionID)
    }

    func testBlankTextIsNeitherSavedNorSent() async {
        let (store, b, _) = boardWithMissions()
        let to = MateBoardPost.recipients(board: store.board(b)!)[0]
        let sent = Sent()
        let error = await MateBoardPost.send(" \n ", to: to, boardID: b, store: store,
                                             sender: { link, text, automated in sent.items.append((link.threadID, text, automated)) })
        XCTAssertNil(error)
        XCTAssertTrue(sent.items.isEmpty)
        XCTAssertTrue(store.board(b)?.mateMessages?.isEmpty ?? true)
    }

    func testAFailedSendKeepsTheMessageAndSaysSo() async {
        struct Down: Error, LocalizedError { var errorDescription: String? { "T3 is down" } }
        let (store, b, _) = boardWithMissions()
        let to = MateBoardPost.recipients(board: store.board(b)!)[1]
        let error = await MateBoardPost.send("Hello", to: to, boardID: b, store: store, sender: { _, _, _ in throw Down() })
        XCTAssertEqual(store.board(b)?.mateMessages?.count, 1)
        XCTAssertEqual(error, "Saved on the board, but couldn't reach \"Offline mode\"'s captain: T3 is down")
    }

    func testShortNames() {
        XCTAssertEqual(MateBoardPost.shortName("mission mate: Offline mode", tagged: true), "mission mate")
        XCTAssertEqual(MateBoardPost.shortName("mission mate: Offline mode", tagged: false), "mission mate: Offline mode")
        XCTAssertEqual(MateBoardPost.shortName(MateMessage.boardMate, tagged: true), "board captain")
        XCTAssertEqual(MateBoardPost.shortName(nil, tagged: false), "everyone")
    }

    // MARK: The Captains section's panel state

    func testPickingATabClosesTheMatesSection() {
        var state = MatePanelState()
        state.matesOpen = true
        state.select(missionID: UUID())
        XCTAssertFalse(state.matesOpen)
        state.matesOpen = true
        state.select(missionID: nil)
        XCTAssertFalse(state.matesOpen)
    }

    func testPanelStateSavedBeforeTheMatesSectionStillLoads() throws {
        let old = #"{"isOpen":true,"tab":"Chat","missionCollapsed":true}"#
        let state = try JSONDecoder().decode(MatePanelState.self, from: Data(old.utf8))
        XCTAssertFalse(state.matesOpen)
        XCTAssertTrue(state.missionCollapsed)
        var open = state
        open.matesOpen = true
        let back = try JSONDecoder().decode(MatePanelState.self, from: JSONEncoder().encode(open))
        XCTAssertTrue(back.matesOpen)
    }
}
