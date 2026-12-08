import XCTest
@testable import Clawban

/// macOS notifications about card agents: on observed transitions only, hands-off cards included.
@MainActor
final class AgentNotificationTests: XCTestCase {
    private var fileURL: URL!
    private let project = T3Link(projectID: "p-1", projectTitle: "repo", workspaceRoot: "/nonexistent/repo")
    private let openPR = PullRequestRef(number: 42, url: "https://github.com/o/r/pull/42", state: "open")

    override func setUp() {
        super.setUp()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-notify-\(UUID()).json")
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: fileURL)
        super.tearDown()
    }

    private final class Recorder {
        var posted: [(title: String, body: String, cardID: UUID)] = []
        var titles: [String] { posted.map(\.title) }
        var masterMessages = 0
    }

    private final class Box<T>: @unchecked Sendable {
        private let lock = NSLock()
        private var _value: T
        init(_ value: T) { _value = value }
        var value: T { get { lock.withLock { _value } } set { lock.withLock { _value = newValue } } }
    }

    private final class Thread: @unchecked Sendable {
        private let lock = NSLock()
        private var _snap = T3ThreadSnapshot(threadID: "t-1", status: .running, pendingRequestCount: 0, pullRequests: [])
        var snap: T3ThreadSnapshot { get { lock.withLock { _snap } } set { lock.withLock { _snap = newValue } } }
    }

    private func setUp(handsOff: Bool, status: AgentStatus = .running)
        throws -> (AppStore, AgentMonitor, Thread, Recorder, Card) {
        let store = AppStore(fileURL: fileURL)
        var b = Board(name: "Work", columns: Board.projectColumns())
        b.t3 = project
        b.master = MasterLink(threadID: "master-1")
        let board = store.addBoard(b)
        let col = try XCTUnwrap(board.column(for: .inProgress))
        var card = try XCTUnwrap(store.addCard(title: "Fix the export", boardID: board.id, columnID: col.id))
        card.masterHandsOff = handsOff ? true : nil
        store.updateCard(card)
        store.setAgent(CardAgent(threadID: "t-1", status: status), for: card.id)

        let monitor = AgentMonitor(store: store)
        let thread = Thread()
        thread.snap.status = status
        let rec = Recorder()
        monitor.showThread = { _ in thread.snap }
        monitor.waitingRequests = { _ in nil }
        monitor.backgroundWork = { _ in nil }
        monitor.canRetitle = { false }
        monitor.masterBatchDelay = .milliseconds(1)
        monitor.postNotification = { title, body, _, cardID in rec.posted.append((title, body, cardID)) }
        monitor.sendToThread = { _, _ in await MainActor.run { rec.masterMessages += 1 } }
        return (store, monitor, thread, rec, try XCTUnwrap(store.card(card.id)))
    }

    func testFinishNotifiesOnce() async throws {
        let (_, monitor, thread, rec, card) = try setUp(handsOff: false)
        await monitor.refresh(cardID: card.id) // baseline
        XCTAssertEqual(rec.titles, [])

        thread.snap.status = .completed
        thread.snap.lastAssistantMessage = "Done — have a look."
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Your turn"], "Handed back without a PR")
        XCTAssertEqual(rec.posted.first?.body, "Fix the export")
        XCTAssertEqual(rec.posted.first?.cardID, card.id, "Clicking opens the card")

        await monitor.refresh(cardID: card.id)
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Your turn"], "Once")
    }

    func testHandsOffFinishNotifiesTheUserNotTheMaster() async throws {
        let (_, monitor, thread, rec, card) = try setUp(handsOff: true)
        await monitor.refresh(cardID: card.id)
        thread.snap.pullRequests = [openPR] // opened mid-run: told when the run ends
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, [])

        thread.snap.status = .completed
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Agent opened a PR"], "One notification for the finish")
        // A refresh that sees a new PR must never reach gh or GitHub: fetching and labelling are off in tests.
        XCTAssertFalse(monitor.prs.isLive)
        XCTAssertEqual(monitor.prs.requestCount, 0)
        monitor.flushMasterOutbox()
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertEqual(rec.masterMessages, 0, "Hands-off: the master hears nothing")
    }

    func testFinishWhileWatchingNotifiesWhenTheRunEndsNotWhenTheWatchEnds() async throws {
        let (_, monitor, thread, rec, card) = try setUp(handsOff: false)
        let watching = Box<String?>("Watching PR #42")
        monitor.backgroundWork = { _ in watching.value }
        await monitor.refresh(cardID: card.id) // baseline: running

        thread.snap.status = .completed
        thread.snap.pullRequests = [openPR]
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Agent opened a PR · watching PR #42"])

        await monitor.refresh(cardID: card.id)
        watching.value = nil // T3 stops watching
        await monitor.refresh(cardID: card.id)
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles.count, 1, "The watch ending isn't a second finish")

        var merged = openPR
        merged.state = "merged"
        thread.snap.pullRequests = [merged]
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles.last, "PR #42 merged", "Something new still notifies")
    }

    func testSeenAtLaunchWhileWatchingIsSilentWhenTheWatchEnds() async throws {
        let (_, monitor, thread, rec, card) = try setUp(handsOff: false, status: .completed)
        let watching = Box<String?>("Watching PR #42")
        monitor.backgroundWork = { _ in watching.value }
        thread.snap.status = .completed
        await monitor.refresh(cardID: card.id) // baseline: already watching
        watching.value = nil
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, [])
    }

    func testWatchingSuffixOnFinishTitles() {
        var a = CardAgent(threadID: "t", status: .completed)
        a.backgroundWork = "Watching PR #7"
        let titles = MasterNotifications.userNotifications(for: [.completed(lastMessage: nil)], agent: a).map(\.title)
        XCTAssertEqual(titles.count, 1)
        XCTAssertTrue(titles[0].hasSuffix(" · watching PR #7"), titles[0])
    }

    func testHandsOffNeedsInputAndMergeNotify() async throws {
        let (_, monitor, thread, rec, card) = try setUp(handsOff: true)
        await monitor.refresh(cardID: card.id)
        thread.snap.status = .waiting
        thread.snap.lastAssistantMessage = "Which table?"
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Agent needs your input"])

        thread.snap.status = .completed
        thread.snap.pullRequests = [openPR]
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Agent needs your input"], "Answered in T3 and finished: not a run ending we saw")

        var merged = openPR
        merged.state = "merged"
        thread.snap.pullRequests = [merged]
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Agent needs your input", "PR #42 merged"])
    }

    func testNothingChangedOrAlreadyFinishedAtLaunchIsSilent() async throws {
        // The store still says running (the app was quit mid-run); T3 says it finished meanwhile.
        let (_, monitor, thread, rec, card) = try setUp(handsOff: false)
        thread.snap.status = .completed
        await monitor.refresh(cardID: card.id)
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, [], "The first look after launch is only the baseline")

        let (_, quiet, _, rec2, card2) = try setUp(handsOff: true, status: .running)
        await quiet.refresh(cardID: card2.id)
        await quiet.refresh(cardID: card2.id)
        await quiet.refresh(cardID: card2.id)
        XCTAssertEqual(rec2.titles, [], "Still running")
    }

    func testFailedNotifiesCancelledDoesNot() async throws {
        let (_, monitor, thread, rec, card) = try setUp(handsOff: true)
        await monitor.refresh(cardID: card.id)
        thread.snap.status = .cancelled
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, [], "Stopped by the user")

        thread.snap.status = .running
        thread.snap.lastAssistantMessage = "retrying"
        await monitor.refresh(cardID: card.id)
        thread.snap.status = .failed
        await monitor.refresh(cardID: card.id)
        XCTAssertEqual(rec.titles, ["Agent failed"])
    }

    func testOneNotificationPerFinish() {
        let merged = PullRequestRef(number: 7, url: "u7", state: "merged")
        let done = CardAgent(threadID: "t", status: .completed, pullRequests: [merged])
        let titles = { (events: [MasterEvent], agent: CardAgent) in
            MasterNotifications.userNotifications(for: events, agent: agent).map(\.title)
        }
        XCTAssertEqual(titles([.prMerged(merged), .completed(lastMessage: nil)], done), ["PR #7 merged"])
        XCTAssertEqual(titles([.completed(lastMessage: nil)], done), ["Agent finished"])
        let withPR = CardAgent(threadID: "t", status: .completed, pullRequests: [openPR])
        XCTAssertEqual(titles([.prOpened(openPR), .completed(lastMessage: nil)], withPR), ["Agent opened a PR"])
        XCTAssertEqual(titles([.prOpened(openPR)], withPR), [], "Mid-run: told when the run ends")
        XCTAssertEqual(titles([.completed(lastMessage: nil)], CardAgent(threadID: "t", status: .completed)), ["Your turn"])
        XCTAssertEqual(titles([.stopped(.interrupted)], CardAgent(threadID: "t", status: .interrupted)), [])
        XCTAssertEqual(titles([.stopped(.missing)], CardAgent(threadID: "t", status: .missing)), [])
        XCTAssertEqual(titles([], done), [])
    }
}
