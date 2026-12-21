import SQLite3
import XCTest
@testable import Clawban

/// The board Inbox: what the minion's `clawban_tell_mate` creates, the user's answers, the captain's tools, and the
/// lull digest. Every send and run read is a fake.
@MainActor
final class InboxTests: XCTestCase {
    private var dir: URL!

    override func setUp() {
        super.setUp()
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-inbox-\(UUID())")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    final class Box: @unchecked Sendable {
        private let lock = NSLock()
        private var _sent: [(thread: String, text: String)] = []
        var sent: [(thread: String, text: String)] { lock.withLock { _sent } }
        func add(_ thread: String, _ text: String) { lock.withLock { _sent.append((thread, text)) } }
        var notified: [(title: String, link: DeepLink?, urgent: Bool)] = []
        var fail = false
    }
    struct SendFailed: Error {}

    private func makeStore(minion: Bool = true) -> (AppStore, Board, Card) {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let b = store.addBoard(Board(name: "Plans", columns: Board.personalColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        if minion { store.setMinion(MateLink(threadID: "minion-1"), for: b.id) }
        let card = store.addCard(title: "Fix the export", boardID: b.id, columnID: b.columns[0].id)!
        return (store, store.board(b.id)!, card)
    }

    private func router(_ store: AppStore) -> (ToolRouter, Box) {
        let r = ToolRouter(store: store, linear: nil, agents: nil)
        r.opener = { _ in true }
        let box = Box()
        r.t3Send = { thread, text in
            if box.fail { throw SendFailed() }
            box.add(thread, text)
        }
        r.notifier = { title, _, _, link, urgent, _ in box.notified.append((title, link, urgent)) }
        return (r, box)
    }

    private let minion = ToolContext(t3ThreadID: "minion-1")
    private let mate = ToolContext(t3ThreadID: "mate-1")

    private func item(_ kind: InboxItem.Kind = .decision, _ summary: String = "Which DB?", created: Date = .now) -> InboxItem {
        InboxItem(kind: kind, summary: summary, detail: summary + " Details.", options: [.init(label: "Postgres"), .init(label: "SQLite")],
                  pick: 0, createdAt: created)
    }

    func testHoldMovesItemOutOfTheUsersCountWithoutResolving() async throws {
        let (store, b, _) = makeStore()
        let (r, box) = router(store)
        _ = await r.call(name: "clawban_tell_mate", arguments: ["message": "Post the notice", "summary": "Post it", "kind": "action"], context: minion)
        let it = try XCTUnwrap(store.board(b.id)?.openInbox.first)
        XCTAssertEqual(store.board(b.id)?.openInboxCount, 1)
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0, "Not counted as needing user until the captain reviews it")
        XCTAssertFalse(InboxActions.shouldNotify(it, now: it.createdAt.addingTimeInterval(3600)), "Unreviewed item does not notify")
        store.markInboxDigested([it.id], boardID: b.id)
        store.markInboxReviewed([it.id], boardID: b.id)
        let reviewed = try XCTUnwrap(store.board(b.id)?.openInbox.first)
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 1)
        XCTAssertTrue(InboxActions.shouldNotify(reviewed, now: reviewed.createdAt.addingTimeInterval(3600)))
        let res = await r.call(name: "clawban_inbox_resolve", arguments: ["item": it.id, "hold": true], context: mate)
        XCTAssertFalse(res.isError, res.text)
        let held = try XCTUnwrap(store.board(b.id)?.openInbox.first)
        XCTAssertTrue(held.isOpen && held.isHeld)
        XCTAssertEqual(store.board(b.id)?.openInboxCount, 0)
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0)
        XCTAssertFalse(InboxActions.shouldNotify(held, now: held.createdAt.addingTimeInterval(3600)))
        XCTAssertEqual(InboxTray.countsText([held]), "1 with captain")
        XCTAssertTrue(box.sent.isEmpty, "The minion isn't told anything")
    }

    // MARK: clawban_tell_mate

    func testTellMateStructured() async throws {
        let (store, b, card) = makeStore()
        let (r, box) = router(store)
        let res = await r.call(name: "clawban_tell_mate", arguments: [
            "message": "We need a database. **Postgres** scales; SQLite is simpler.",
            "summary": "Which database for the export?", "kind": "decision", "card": card.id.uuidString,
            "options": [["label": "Postgres", "detail": "Scales"], "SQLite"], "pick": "sqlite",
        ], context: minion)
        XCTAssertFalse(res.isError, res.text)
        let it = try XCTUnwrap(store.board(b.id)?.openInbox.first)
        XCTAssertEqual(it.kind, .decision)
        XCTAssertEqual(it.summary, "Which database for the export?")
        XCTAssertEqual(it.cardID, card.id)
        XCTAssertEqual(it.choices.map(\.label), ["Postgres", "SQLite"])
        XCTAssertEqual(it.choices.first?.detail, "Scales")
        XCTAssertEqual(it.pick, 1, "Picked by label, case-insensitively")
        XCTAssertTrue(it.id.hasPrefix("ib-"))
        XCTAssertTrue(box.sent.isEmpty, "Nothing is sent to the captain")
        XCTAssertTrue(box.notified.isEmpty, "The captain gets to triage first; the user is notified later if it's still open")
    }

    func testTellMatePlainDerivesSummaryAndDefaultsToDecision() async throws {
        let (store, b, _) = makeStore()
        let (r, _) = router(store)
        let res = await r.call(name: "clawban_tell_mate", arguments: [
            "message": "## **Blocked** on the prod login. I need it to run the migration.\n\nMore here.",
            "options": ["Get it", "Skip"], "pick": 1,
        ], context: minion)
        XCTAssertFalse(res.isError, res.text)
        let it = try XCTUnwrap(store.board(b.id)?.openInbox.first)
        XCTAssertEqual(it.kind, .decision)
        XCTAssertEqual(it.summary, "Blocked on the prod login")
        XCTAssertEqual(it.pick, 1, "Picked by index")
        XCTAssertTrue(it.detail.contains("More here."))
    }

    func testNotificationOnlyForDecisionsAndActionsStillOpenAfterMateReview() {
        let now = Date.now
        var d = item(.decision, "D"), a = item(.action, "A"), f = item(.fyi, "F")
        d.createdAt = now; a.createdAt = now; f.createdAt = now
        XCTAssertFalse(InboxActions.shouldNotify(d, now: now + 3600), "Never notifies before the captain has received it")
        d.digestedAt = now; a.digestedAt = now; f.digestedAt = now
        XCTAssertFalse(InboxActions.shouldNotify(d, now: now + 3600), "Never notifies while the captain hasn't finished reviewing it")
        d.reviewedAt = now + 60; a.reviewedAt = now + 60; f.reviewedAt = now + 60
        XCTAssertTrue(InboxActions.shouldNotify(d, now: now + 60))
        XCTAssertTrue(InboxActions.shouldNotify(a, now: now + 60))
        XCTAssertFalse(InboxActions.shouldNotify(f, now: now + 3600), "FYIs never notify")
        d.resolvedAt = now + 60
        XCTAssertFalse(InboxActions.shouldNotify(d, now: now + 3600), "Settled by the captain")
        var noMate = item(.decision, "U"); noMate.createdAt = now
        XCTAssertFalse(InboxActions.shouldNotify(noMate, now: now + InboxActions.notifyAnywayAfter - 1, hasMate: false))
        XCTAssertTrue(InboxActions.shouldNotify(noMate, now: now + InboxActions.notifyAnywayAfter, hasMate: false), "Board with no captain falls back")
        noMate.notifiedAt = now + InboxActions.notifyAnywayAfter
        XCTAssertFalse(InboxActions.shouldNotify(noMate, now: now + 3600, hasMate: false), "Only once")
    }

    func testMateAnsweringInAMessageSettlesTheItem() async {
        let (store, b, _) = makeStore()
        let (r, box) = router(store)
        let a = item(), other = item(.decision, "Other")
        store.addInboxItem(a, to: b.id)
        store.addInboxItem(other, to: b.id)
        let res = await r.call(name: "clawban_tell_minion", arguments: ["message": "Re: \(a.id) (cutover): yes, go."], context: mate)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertTrue(store.inboxItem(a.id)?.item.resolution?.hasPrefix("Captain: ") ?? false)
        XCTAssertTrue(store.inboxItem(other.id)?.item.isOpen ?? false)
        XCTAssertEqual(box.sent.count, 1)
    }

    func testUnsettledItemsNotifyTheUserOnceAfterMateFinishesReview() async {
        let (store, monitor, b, clock, run, _) = digestSetup()
        var posted: [String] = []
        monitor.inboxNotifier = { title, _, id, _ in posted.append(title + ":" + id) }
        let a = item(.decision, "Pick"), settled = item(.decision, "Done"), f = item(.fyi, "Fyi")
        for i in [a, settled, f] { store.addInboxItem(i, to: b.id) }
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0, "Hidden from user badge before captain review")
        await monitor.sendInboxDigests()
        XCTAssertTrue(posted.isEmpty, "Just handed to the captain")
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0)

        // Captain is still actively triaging for 15 minutes: must not notify or badge mid-review.
        run.run = InboxActions.LatestRun(active: true, endedAt: nil, completed: false)
        clock.now += 15 * 60
        await monitor.sendInboxDigests()
        XCTAssertTrue(posted.isEmpty, "Still running triage")
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0)

        // A failed captain run does not count as reviewed.
        let failedAt = clock.now
        run.run = InboxActions.LatestRun(active: false, endedAt: failedAt, completed: false)
        clock.now += InboxActions.lull + AgentMonitor.digestCheckInterval
        await monitor.sendInboxDigests()
        XCTAssertTrue(posted.isEmpty, "Failed run did not review the item")
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0)

        // Captain resolves `settled`, finishes cleanly, and stays quiet for `lull`.
        store.resolveInboxItem(settled.id, boardID: b.id, resolution: "Captain: yes")
        let endedAt = clock.now
        run.run = InboxActions.LatestRun(active: false, endedAt: endedAt, completed: true)
        clock.now += InboxActions.lull / 2 + AgentMonitor.digestCheckInterval
        // Ended only half a lull ago if we set endedAt closer to now:
        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now - InboxActions.lull / 2, completed: true)
        await monitor.sendInboxDigests()
        XCTAssertTrue(posted.isEmpty, "Waits out the lull after run end in case a queued turn starts")

        clock.now += InboxActions.lull + AgentMonitor.digestCheckInterval
        await monitor.sendInboxDigests()
        XCTAssertEqual(posted, ["Decision needed:inbox-\(a.id)"])
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 1)
        XCTAssertNotNil(store.inboxItem(a.id)?.item.reviewedAt)

        clock.now += 3600
        await monitor.sendInboxDigests()
        XCTAssertEqual(posted.count, 1, "Only once")
    }

    func testBusyMateAndSelfResolvedItemNeverNotifiesOrBadgesUser() async {
        let (store, monitor, b, clock, run, box) = digestSetup()
        var posted: [String] = []
        monitor.inboxNotifier = { title, _, id, _ in posted.append(title + ":" + id) }
        run.run = InboxActions.LatestRun(active: true, endedAt: nil, completed: false)
        let it = item(.decision, "Flaky CI — retry?")
        store.addInboxItem(it, to: b.id)

        // Even 2 hours later while the captain is still busy, never bypass the captain to notify or badge.
        clock.now += 2 * 3600
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty, "Captain was busy, no digest sent")
        XCTAssertTrue(posted.isEmpty, "Never notifies when captain hasn't seen it")
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0)

        // Item self-resolves (minion withdraws it): user was never interrupted.
        store.resolveInboxItem(it.id, boardID: b.id, resolution: "Withdrawn: CI passed on retry", withdrawnByMinion: true)
        clock.now += AgentMonitor.digestCheckInterval
        await monitor.sendInboxDigests()
        XCTAssertTrue(posted.isEmpty)
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0)
    }

    func testNotificationOnlyForDecisionsAndActions() async {
        let (store, b, _) = makeStore()
        let (r, box) = router(store)
        for kind in ["decision", "action", "fyi"] {
            let res = await r.call(name: "clawban_tell_mate", arguments: ["message": "A \(kind).", "kind": kind], context: minion)
            XCTAssertFalse(res.isError, res.text)
        }
        XCTAssertEqual(store.board(b.id)?.openInbox.map(\.kind), [.decision, .action, .fyi])
        XCTAssertTrue(box.notified.isEmpty)
    }

    func testTellMateRefusedForNonMinionAndBadArguments() async {
        let (store, b, _) = makeStore()
        let (r, _) = router(store)
        let fromMate = await r.call(name: "clawban_tell_mate", arguments: ["message": "x"], context: mate)
        XCTAssertTrue(fromMate.isError)
        let fromOutside = await r.call(name: "clawban_tell_mate", arguments: ["message": "x", "board": b.name])
        XCTAssertTrue(fromOutside.isError)
        let badKind = await r.call(name: "clawban_tell_mate", arguments: ["message": "x", "kind": "urgent"], context: minion)
        XCTAssertTrue(badKind.isError)
        let badPick = await r.call(name: "clawban_tell_mate", arguments: ["message": "x", "options": ["A"], "pick": 3], context: minion)
        XCTAssertTrue(badPick.isError)
        XCTAssertEqual(store.board(b.id)?.openInboxCount, 0)

        let (soloStore, solo, _) = makeStore(minion: false)
        let (soloRouter, _) = router(soloStore)
        let noMinion = await soloRouter.call(name: "clawban_tell_mate", arguments: ["message": "x", "board": solo.name], context: mate)
        XCTAssertTrue(noMinion.isError)
    }

    // MARK: Store

    func testStoreResolveAndResolvedCap() throws {
        let (store, b, _) = makeStore()
        let base = Date(timeIntervalSince1970: 1_000_000)
        let items = (0..<55).map { _ in item() }
        for it in items { store.addInboxItem(it, to: b.id) }
        XCTAssertEqual(store.board(b.id)?.openInboxCount, 55)
        XCTAssertEqual(store.inboxItem(items[3].id.uppercased())?.item.id, items[3].id, "Ids match case-insensitively")
        for (i, it) in items.enumerated() {
            store.resolveInboxItem(it.id, boardID: b.id, resolution: "A\(i)", at: base + Double(i))
        }
        let board = try XCTUnwrap(store.board(b.id))
        XCTAssertEqual(board.openInboxCount, 0)
        XCTAssertEqual(board.resolvedInbox.count, AppStore.resolvedInboxLimit)
        XCTAssertEqual(board.resolvedInbox.first?.resolution, "A54", "Newest first")
        XCTAssertEqual(board.resolvedInbox.last?.resolution, "A5", "The oldest five were dropped")
        XCTAssertNil(store.inboxItem(items[0].id))

        store.resolveInboxItem(items[54].id, boardID: b.id, resolution: "again")
        XCTAssertEqual(store.inboxItem(items[54].id)?.item.resolution, "A54", "A resolved item stays as it was")
    }

    func testSidebarBadgeCountsOnlyWhatNeedsTheUser() {
        var board = Board(name: "B", columns: Board.personalColumns())
        XCTAssertEqual(board.inboxNeedsUserCount, 0)
        board.inbox = [InboxItem(kind: .fyi, summary: "Shipped", detail: "")]
        XCTAssertEqual(board.inboxNeedsUserCount, 0, "An FYI asks nothing of the user")
        XCTAssertEqual(board.openInboxCount, 1)
        var held = InboxItem(kind: .decision, summary: "With the captain", detail: "")
        held.discussedAt = .now
        board.inbox? += [held, InboxItem(kind: .decision, summary: "Pick", detail: ""),
                         InboxItem(kind: .action, summary: "Do", detail: "")]
        XCTAssertEqual(board.inboxNeedsUserCount, 2, "Board without captain+minion counts open asks directly")

        // With captain + minion, only items the captain has reviewed (or legacy already-notified items) count.
        board.mate = MateLink(threadID: "m")
        board.minion = MateLink(threadID: "n")
        XCTAssertEqual(board.inboxNeedsUserCount, 0, "Unreviewed items wait for the captain")
        board.inbox?[2].reviewedAt = .now
        XCTAssertEqual(board.inboxNeedsUserCount, 1)
        board.inbox?[3].notifiedAt = .now
        XCTAssertEqual(board.inboxNeedsUserCount, 2, "Already-notified items from older builds still count")
    }

    func testOldBoardJSONWithoutInboxDecodes() throws {
        let board = Board(name: "B", columns: Board.personalColumns())
        var json = try XCTUnwrap(JSONSerialization.jsonObject(with: JSONEncoder().encode(board)) as? [String: Any])
        json["inbox"] = nil
        let decoded = try JSONDecoder().decode(Board.self, from: JSONSerialization.data(withJSONObject: json))
        XCTAssertNil(decoded.inbox)
        XCTAssertEqual(decoded.openInboxCount, 0)
        XCTAssertTrue(decoded.openInbox.isEmpty)
    }

    // MARK: InboxActions

    func testAnswerSendsToTheMinionAndResolves() async throws {
        let (store, b, _) = makeStore()
        let it = item()
        store.addInboxItem(it, to: b.id)
        let box = Box()
        try await InboxActions.answer(it, with: "  Postgres,\n please ", boardID: b.id, store: store) { box.add($0, $1) }
        XCTAssertEqual(box.sent.first?.thread, "minion-1")
        XCTAssertEqual(box.sent.first?.text, "[User] Re: Which DB? — Postgres, please")
        XCTAssertEqual(store.inboxItem(it.id)?.item.resolution, "Postgres, please")
        XCTAssertFalse(store.inboxItem(it.id)?.item.isOpen ?? true)
    }

    func testDismissTellsTheMinionExceptForFYI() async throws {
        let (store, b, _) = makeStore()
        let decision = item(), fyi = item(.fyi, "Merged PLA-1")
        store.addInboxItem(decision, to: b.id)
        store.addInboxItem(fyi, to: b.id)
        let box = Box()
        try await InboxActions.dismiss(decision, boardID: b.id, store: store) { box.add($0, $1) }
        try await InboxActions.dismiss(fyi, boardID: b.id, store: store) { box.add($0, $1) }
        XCTAssertEqual(box.sent.map(\.text), ["[User] Re: Which DB? — dismissed"])
        XCTAssertEqual(store.inboxItem(fyi.id)?.item.resolution, "Dismissed")
        XCTAssertEqual(store.inboxItem(decision.id)?.item.resolution, "Dismissed")
    }

    func testDiscussSendsAnInboxMessageToTheMateAndLeavesItOpen() async throws {
        let (store, b, card) = makeStore()
        var it = item()
        it.cardID = card.id
        store.addInboxItem(it, to: b.id)
        let box = Box()
        try await InboxActions.discuss(it, boardID: b.id, store: store) { box.add($0, $1) }
        XCTAssertEqual(box.sent.first?.thread, "mate-1")
        let text = try XCTUnwrap(box.sent.first?.text)
        XCTAssertTrue(text.hasPrefix("[Inbox] Which DB?"))
        XCTAssertTrue(text.contains(DeepLink.card(card.id).string))
        XCTAssertTrue(text.contains("1. Postgres (the minion's pick)"))
        XCTAssertTrue(text.contains("clawban_inbox_resolve {item: \"\(it.id)\""))
        XCTAssertTrue(store.inboxItem(it.id)?.item.isOpen ?? false)
    }

    func testFailedSendLeavesTheItemOpen() async {
        let (store, b, _) = makeStore()
        let it = item()
        store.addInboxItem(it, to: b.id)
        let failing: InboxActions.Send = { _, _ in throw SendFailed() }
        do {
            try await InboxActions.answer(it, with: "Postgres", boardID: b.id, store: store, send: failing)
            XCTFail("The failure is thrown")
        } catch {}
        do {
            try await InboxActions.dismiss(it, boardID: b.id, store: store, send: failing)
            XCTFail("The failure is thrown")
        } catch {}
        XCTAssertTrue(store.inboxItem(it.id)?.item.isOpen ?? false)
    }

    // MARK: Captain tools

    func testInboxToolListsOpenAndResolved() async throws {
        let (store, b, _) = makeStore()
        let (r, _) = router(store)
        let a = item(.decision, "Open one"), done = item(.action, "Done one")
        store.addInboxItem(a, to: b.id)
        store.addInboxItem(done, to: b.id)
        store.resolveInboxItem(done.id, boardID: b.id, resolution: "Did it")
        let res = await r.call(name: "clawban_inbox", arguments: [:], context: mate)
        XCTAssertFalse(res.isError, res.text)
        let data = try XCTUnwrap(res.data as? [String: Any])
        let open = try XCTUnwrap(data["open"] as? [[String: Any]])
        XCTAssertEqual(open.map { $0["id"] as? String }, [a.id])
        XCTAssertEqual(open.first?["pick"] as? Int, 0)
        XCTAssertNil(data["resolved"])

        let all = await r.call(name: "clawban_inbox", arguments: ["board": b.name, "include_resolved": true], context: mate)
        let resolved = try XCTUnwrap((all.data as? [String: Any])?["resolved"] as? [[String: Any]])
        XCTAssertEqual(resolved.map { $0["answer"] as? String }, ["Did it"])
    }

    func testInboxResolveForwardsToTheMinion() async throws {
        let (store, b, _) = makeStore()
        let (r, box) = router(store)
        let a = item(), c = item(.action, "Rotate the key"), w = item(.decision, "Stale")
        store.addInboxItem(a, to: b.id)
        store.addInboxItem(c, to: b.id)
        store.addInboxItem(w, to: b.id)

        let withdrawn = await r.call(name: "clawban_inbox_resolve", arguments: ["item": w.id, "answer": "settled"], context: minion)
        XCTAssertFalse(withdrawn.isError, "The minion can withdraw its own items")
        XCTAssertEqual(store.inboxItem(w.id)?.item.resolution, "Withdrawn: settled")
        XCTAssertTrue(box.sent.isEmpty, "Silently")

        let res = await r.call(name: "clawban_inbox_resolve", arguments: ["item": a.id, "answer": "SQLite"], context: mate)
        XCTAssertFalse(res.isError, res.text)
        XCTAssertEqual(box.sent.last?.thread, "minion-1")
        XCTAssertEqual(box.sent.last?.text, "[User] Re: Which DB? — SQLite")
        XCTAssertEqual(store.inboxItem(a.id)?.item.resolution, "SQLite")

        let again = await r.call(name: "clawban_inbox_resolve", arguments: ["item": a.id, "answer": "x"], context: mate)
        XCTAssertTrue(again.isError, "Already resolved")

        box.fail = true
        let failed = await r.call(name: "clawban_inbox_resolve", arguments: ["item": c.id, "answer": "Done"], context: mate)
        XCTAssertTrue(failed.isError)
        XCTAssertTrue(store.inboxItem(c.id)?.item.isOpen ?? false)
        box.fail = false

        let dismissed = await r.call(name: "clawban_inbox_resolve", arguments: ["item": c.id], context: mate)
        XCTAssertFalse(dismissed.isError, dismissed.text)
        XCTAssertEqual(box.sent.last?.text, "[User] Re: Rotate the key — dismissed")
        XCTAssertEqual(store.inboxItem(c.id)?.item.resolution, "Dismissed")

        let missing = await r.call(name: "clawban_inbox_resolve", arguments: ["item": "ib-nope"], context: mate)
        XCTAssertTrue(missing.isError)
    }

    func testBoardStatusAndGetBoardListOpenItems() async throws {
        let (store, b, card) = makeStore()
        let (r, _) = router(store)
        var open = item(.decision, "Pick a DB")
        open.cardID = card.id
        let done = item(.fyi, "Old news")
        store.addInboxItem(open, to: b.id)
        store.addInboxItem(done, to: b.id)
        store.resolveInboxItem(done.id, boardID: b.id, resolution: "Dismissed")

        let status = await r.call(name: "clawban_board_status", arguments: ["board": b.name], context: mate)
        XCTAssertTrue(status.text.contains("Inbox (waiting on the user)"))
        XCTAssertTrue(status.text.contains("\(open.id) [decision]"))
        XCTAssertTrue(status.text.contains("Pick a DB"))
        XCTAssertTrue(status.text.contains("(Fix the export)"))
        XCTAssertFalse(status.text.contains("Old news"))
        let statusInbox = try XCTUnwrap((status.data as? [String: Any])?["inbox"] as? [[String: Any]])
        XCTAssertEqual(statusInbox.map { $0["id"] as? String }, [open.id])
        XCTAssertNil(statusInbox.first?["detail"], "The status leaves out the detail")

        let get = await r.call(name: "clawban_get_board", arguments: ["board": b.name], context: mate)
        let getInbox = try XCTUnwrap((get.data as? [String: Any])?["inbox"] as? [[String: Any]])
        XCTAssertEqual(getInbox.map { $0["id"] as? String }, [open.id])
        XCTAssertEqual(getInbox.first?["detail"] as? String, open.detail)
    }

    // MARK: Links and chat notes

    func testInboxDeepLinkRoundTrip() throws {
        let id = UUID()
        let link = DeepLink.inbox(id)
        XCTAssertEqual(link.string, "clawban://board/\(id.uuidString)/inbox")
        XCTAssertEqual(DeepLink(url: link.url), .inbox(id))
        XCTAssertEqual(DeepLink(url: try XCTUnwrap(URL(string: "clawban://board/\(id.uuidString)/INBOX"))), .inbox(id))
        XCTAssertEqual(DeepLink(url: DeepLink.mate(id).url), .mate(id))
        XCTAssertEqual(DeepLink(url: DeepLink.board(id).url), .board(id))
    }

    func testInboxChatNote() throws {
        let it = item()
        let note = try XCTUnwrap(ChatNote.classify(InboxActions.discussMessage(it, card: nil), fromAgent: true))
        XCTAssertEqual(note.kind, .inbox)
        XCTAssertEqual(note.kind.label, "Inbox")
        XCTAssertTrue(note.body.hasPrefix("Which DB?"))
        XCTAssertFalse(note.body.contains("brought this from their inbox"), "Clawban's hint to the captain is cut")
        XCTAssertNil(ChatNote.classify("[Inbox] typed by hand", fromAgent: false))
        let digest = InboxActions.digestMessage([it], boardID: UUID(), cards: [])
        XCTAssertEqual(ChatNote.classify(digest, fromAgent: true)?.kind, .clawban)
    }

    // MARK: Lull digest

    final class Clock: @unchecked Sendable { var now = Date(timeIntervalSince1970: 2_000_000) }
    final class RunBox: @unchecked Sendable {
        private let lock = NSLock()
        private var _run: InboxActions.LatestRun?
        var run: InboxActions.LatestRun? { get { lock.withLock { _run } } set { lock.withLock { _run = newValue } } }
    }

    private func digestSetup(completed: Bool = false, minion: Bool = true)
        -> (AppStore, AgentMonitor, Board, Clock, RunBox, Box) {
        let (store, b, _) = makeStore(minion: minion)
        if completed { store.setCompleted(true, boardID: b.id) }
        let monitor = AgentMonitor(store: store)
        let clock = Clock(), run = RunBox(), box = Box()
        monitor.now = { clock.now }
        monitor.canMessageThreads = { true }
        monitor.restartThread = { _ in 0 }
        monitor.recentTranscript = { _ in [] }
        monitor.latestRun = { _ in run.run }
        monitor.sendToThread = { thread, text in
            if box.fail { throw SendFailed() }
            box.add(thread, text)
        }
        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now - 11 * 60)
        return (store, monitor, store.board(b.id)!, clock, run, box)
    }

    // MARK: Obligations instead of a pre-review notification (PR #123)

    func testStalledUntriagedItemShowsAsAnObligationAndNeverNotifiesBeforeCaptainReview() async {
        let (store, monitor, b, clock, run, box) = digestSetup()
        var posted: [String] = []
        monitor.inboxNotifier = { title, _, _, _ in posted.append(title) }
        let a = item(.decision, "Pick a DB", created: clock.now)
        store.addInboxItem(a, to: b.id)
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1, "Digested to the captain")
        XCTAssertTrue(monitor.obligations(for: store.board(b.id)!).isEmpty, "Just sent: not stalled yet")

        // The captain's run fails right after it got the item: Clawban sends the item to it again, once.
        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now + 5, completed: false)
        clock.now += 15 * 60
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 2, "One automatic re-send after the failed triage run")
        XCTAssertTrue(box.sent.last?.1.contains("Pick a DB") ?? false)
        XCTAssertEqual(store.inboxItem(a.id)?.item.autoResentAt, clock.now)
        XCTAssertEqual(store.inboxItem(a.id)?.item.digestedAt, clock.now, "The triage clock restarts")
        XCTAssertTrue(monitor.obligations(for: store.board(b.id)!).isEmpty, "Sent again just now: not owed yet")

        // The run after the re-send fails too, then the item sits for an hour: nothing more is sent on its own.
        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now + 5, completed: false)
        for _ in 0..<4 {
            clock.now += 15 * 60
            await monitor.sendInboxDigests()
        }
        XCTAssertEqual(box.sent.count, 2, "Never a second automatic re-send")
        XCTAssertTrue(posted.isEmpty, "No notification by the clock on a board with a captain")
        XCTAssertNil(store.inboxItem(a.id)?.item.notifiedAt)
        XCTAssertNil(store.inboxItem(a.id)?.item.reviewedAt)
        XCTAssertEqual(store.board(b.id)?.inboxNeedsUserCount, 0, "No badge either")
        let open = monitor.obligations(for: store.board(b.id)!)
        XCTAssertEqual(open.map(\.kind), [.untriagedInbox(itemID: a.id, runFailed: true)])
        XCTAssertEqual(open.first?.action, .resendDigest)
    }

    func testAnInboxItemFromBeforeAutoResendStillDecodes() throws {
        // What an older build saved: no `autoResentAt` key at all.
        var it = item(.decision, "Pick", created: Date(timeIntervalSince1970: 1_000))
        it.digestedAt = Date(timeIntervalSince1970: 1_010)
        var json = try XCTUnwrap(JSONSerialization.jsonObject(with: JSONEncoder().encode(it)) as? [String: Any])
        XCTAssertNil(json["autoResentAt"])
        let old = try JSONDecoder().decode(InboxItem.self, from: JSONSerialization.data(withJSONObject: json))
        XCTAssertNil(old.autoResentAt)
        XCTAssertEqual(old, it)

        json["autoResentAt"] = Date(timeIntervalSince1970: 1_020).timeIntervalSinceReferenceDate
        let marked = try JSONDecoder().decode(InboxItem.self, from: JSONSerialization.data(withJSONObject: json))
        XCTAssertEqual(marked.autoResentAt, Date(timeIntervalSince1970: 1_020))
        XCTAssertNotEqual(marked, it)
    }

    func testShouldNotifyAndInboxItemNeedsUserAgreeOnTheCaptainReviewGate() {
        let (store, b, _) = makeStore()
        let now = Date()
        var it = item(.decision, "Pick", created: now.addingTimeInterval(-86_400))
        it.digestedAt = now.addingTimeInterval(-86_000)
        store.addInboxItem(it, to: b.id)
        var board = store.board(b.id)!
        XCTAssertTrue(board.inboxAwaitsMateReview)
        XCTAssertFalse(InboxActions.shouldNotify(it, now: now, hasMate: board.inboxAwaitsMateReview),
                       "A day old and unreviewed: still no notification")
        XCTAssertFalse(board.inboxItemNeedsUser(it))
        XCTAssertTrue(board.isPendingMateReview(it))

        it.reviewedAt = now
        board.inbox = [it]
        XCTAssertTrue(InboxActions.shouldNotify(it, now: now, hasMate: board.inboxAwaitsMateReview))
        XCTAssertTrue(board.inboxItemNeedsUser(it))
        XCTAssertFalse(board.isPendingMateReview(it))
    }

    func testResendInboxDigestRestartsTheTriageClockAndStillWaitsForCaptainReview() async {
        let (store, monitor, b, clock, run, box) = digestSetup()
        var posted: [String] = []
        monitor.inboxNotifier = { title, _, _, _ in posted.append(title) }
        let a = item(.decision, "Pick a DB", created: clock.now), f = item(.fyi, "Merged", created: clock.now)
        for i in [a, f] { store.addInboxItem(i, to: b.id) }
        await monitor.sendInboxDigests()
        let firstDigest = store.inboxItem(a.id)?.item.digestedAt
        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now + 5, completed: false)
        clock.now += 20 * 60
        XCTAssertEqual(monitor.obligations(for: store.board(b.id)!).count, 2)

        box.fail = true
        let error = await monitor.resendInboxDigest(boardID: b.id)
        XCTAssertNotNil(error, "A failed re-send is reported")
        XCTAssertEqual(store.inboxItem(a.id)?.item.digestedAt, firstDigest, "and changes nothing")
        XCTAssertEqual(monitor.obligations(for: store.board(b.id)!).count, 2)

        box.fail = false
        let ok = await monitor.resendInboxDigest(boardID: b.id)
        XCTAssertNil(ok)
        XCTAssertEqual(box.sent.count, 2)
        XCTAssertEqual(box.sent.last?.thread, "mate-1")
        XCTAssertTrue(box.sent.last?.text.contains("2 items still wait for your triage") ?? false, box.sent.last?.text ?? "")
        XCTAssertTrue(box.sent.last?.text.contains(a.id) ?? false)
        XCTAssertEqual(store.inboxItem(a.id)?.item.digestedAt, clock.now)
        XCTAssertTrue(monitor.obligations(for: store.board(b.id)!).isEmpty, "The run that failed was before this send")
        XCTAssertTrue(posted.isEmpty, "Re-sending never notifies the user")

        // The captain reviews after the re-send: now, and only now, the user hears.
        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now + 30, completed: true)
        clock.now += 30 + InboxActions.lull + AgentMonitor.digestCheckInterval
        await monitor.sendInboxDigests()
        XCTAssertEqual(posted, ["Decision needed"])
    }

    func testDigestSentInALull() async throws {
        let (store, monitor, b, clock, _, box) = digestSetup()
        let a = item(.decision, "Pick a DB"), c = item(.fyi, "Merged PLA-1")
        store.addInboxItem(a, to: b.id)
        store.addInboxItem(c, to: b.id)
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)
        XCTAssertEqual(box.sent.first?.thread, "mate-1")
        let text = try XCTUnwrap(box.sent.first?.text)
        XCTAssertTrue(text.hasPrefix("[Clawban] Inbox triage: 2 new items from the minion."))
        XCTAssertTrue(text.contains("[Decision]"))
        XCTAssertTrue(text.contains("Pick a DB"))
        XCTAssertTrue(text.contains(a.id), "The captain needs the id to resolve it")
        XCTAssertTrue(text.contains(DeepLink.inbox(b.id).string))
        XCTAssertEqual(store.inboxItem(a.id)?.item.digestedAt, clock.now)
        XCTAssertEqual(store.inboxItem(c.id)?.item.digestedAt, clock.now)
    }

    func testMinionWithdrawingAnItemTheMateKnowsIsToldToTheMate() async throws {
        let (store, monitor, b, clock, _, box) = digestSetup()
        let a = item(.action, "Merge PR 1"), unseen = item(.action, "Merge PR 2")
        store.addInboxItem(a, to: b.id)
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)
        // The captain heard about `a`; `unseen` is added and withdrawn before any digest.
        store.addInboxItem(unseen, to: b.id)
        store.resolveInboxItem(unseen.id, boardID: b.id, resolution: "Withdrawn: merged", withdrawnByMinion: true)
        store.resolveInboxItem(a.id, boardID: b.id, resolution: "Withdrawn: Sid approved and queued it", withdrawnByMinion: true)
        XCTAssertNil(store.inboxItem(unseen.id)?.item.withdrawnUnheardAt, "The captain never heard of it, so nothing to correct")
        XCTAssertNotNil(store.inboxItem(a.id)?.item.withdrawnUnheardAt)
        clock.now += 61
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 2)
        let text = try XCTUnwrap(box.sent.last?.text)
        XCTAssertTrue(text.hasPrefix("[Clawban] Inbox update: the minion withdrew an item"))
        XCTAssertTrue(text.contains(a.id))
        XCTAssertTrue(text.contains("Sid approved and queued it"))
        XCTAssertFalse(text.contains("Triage them now"), "A withdrawal asks the captain to do nothing")
        XCTAssertFalse(text.contains(unseen.id))
        XCTAssertNil(store.inboxItem(a.id)?.item.withdrawnUnheardAt)
        clock.now += 61
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 2, "Told once")
    }

    func testWithdrawalAndNewItemsShareOneDigestAndMateResolutionsAreNotAnnounced() async throws {
        let (store, monitor, b, clock, _, box) = digestSetup()
        let a = item(.decision, "Old"), mateSettled = item(.fyi, "Settled by the captain")
        store.addInboxItem(a, to: b.id)
        store.addInboxItem(mateSettled, to: b.id)
        await monitor.sendInboxDigests()
        store.resolveInboxItem(mateSettled.id, boardID: b.id, resolution: "Captain dismissed it")
        store.resolveInboxItem(a.id, boardID: b.id, resolution: "Withdrawn: moot", withdrawnByMinion: true)
        let fresh = item(.fyi, "Fresh")
        store.addInboxItem(fresh, to: b.id)
        clock.now += 61
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 2)
        let text = try XCTUnwrap(box.sent.last?.text)
        XCTAssertTrue(text.contains("Inbox triage: 1 new item"))
        XCTAssertTrue(text.contains("Inbox update: the minion withdrew an item"))
        XCTAssertTrue(text.contains(fresh.id) && text.contains(a.id))
        XCTAssertFalse(text.contains(mateSettled.id))
    }

    func testNoDigestWhileTheMateIsActiveOrWaiting() async {
        let (store, monitor, b, clock, run, box) = digestSetup()
        store.addInboxItem(item(), to: b.id)
        run.run = InboxActions.LatestRun(active: true, endedAt: nil)
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty)
        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now - 11 * 60)
        clock.now += 61
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1, "An attempt isn't recorded while the captain is busy")
    }

    final class Flag: @unchecked Sendable { var on = false }

    /// An item the captain already triaged and left for the user (digested, reviewed, notified).
    private func leftForUser(_ kind: InboxItem.Kind, _ summary: String, at: Date) -> InboxItem {
        var i = item(kind, summary, created: at - 600)
        i.digestedAt = at - 600
        i.reviewedAt = at - 580
        i.notifiedAt = at - 580
        return i
    }

    func testCaptainRaisesWaitingItemsOnceWhileTheUserWatchesItsChat() async throws {
        let (store, monitor, b, clock, _, box) = digestSetup()
        let view = Flag()
        monitor.captainChatInView = { _ in view.on }
        let decision = leftForUser(.decision, "Pick a DB", at: clock.now)
        let action = leftForUser(.action, "Merge PR 7", at: clock.now)
        let fyi = leftForUser(.fyi, "Merged PLA-1", at: clock.now)
        var held = leftForUser(.decision, "Already talking it through", at: clock.now)
        held.discussedAt = clock.now - 60
        let card = store.addCard(title: "Open ticket", boardID: b.id, columnID: b.columns[0].id)!
        store.selectedCardID = card.id
        for var i in [decision, action, fyi, held] { i.cardID = card.id; store.addInboxItem(i, to: b.id) }

        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty, "Chat not in view")
        view.on = true
        clock.now += 16
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty, "Only just opened")
        clock.now += 21
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)
        XCTAssertEqual(box.sent.first?.thread, "mate-1")
        let text = try XCTUnwrap(box.sent.first?.text)
        XCTAssertTrue(text.hasPrefix(InboxActions.watchingMarker))
        XCTAssertTrue(text.contains("2 Inbox items are still waiting"))
        XCTAssertTrue(text.contains(decision.id) && text.contains(action.id))
        XCTAssertFalse(text.contains(fyi.id), "FYIs need nothing from the user")
        XCTAssertFalse(text.contains(held.id), "The captain already has it")
        XCTAssertTrue(text.contains("AskUserQuestion") && text.contains("hold: true"))
        XCTAssertEqual(store.inboxItem(decision.id)?.item.presentedAt, clock.now)
        XCTAssertNil(store.inboxItem(fyi.id)?.item.presentedAt)

        clock.now += 61
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1, "Raised once per item")
    }

    func testWatchingNudgeWaitsForASteadyLookAndAQuietCaptain() async throws {
        let (store, monitor, b, clock, run, box) = digestSetup()
        let view = Flag()
        monitor.captainChatInView = { _ in view.on }
        let decision = leftForUser(.decision, "Pick a DB", at: clock.now)
        let card = store.addCard(title: "Open ticket", boardID: b.id, columnID: b.columns[0].id)!
        store.selectedCardID = card.id
        var onCard = decision
        onCard.cardID = card.id
        store.addInboxItem(onCard, to: b.id)

        view.on = true
        await monitor.sendInboxDigests()
        clock.now += 16
        view.on = false
        await monitor.sendInboxDigests()
        clock.now += 16
        view.on = true
        await monitor.sendInboxDigests()
        clock.now += 16
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty, "Looking away starts the wait over")

        run.run = InboxActions.LatestRun(active: true, endedAt: nil)
        clock.now += 16
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty, "Never while the captain is working")
        XCTAssertNil(store.inboxItem(decision.id)?.item.presentedAt)

        run.run = InboxActions.LatestRun(active: false, endedAt: clock.now - 11 * 60)
        clock.now += 16
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)
        XCTAssertTrue(try XCTUnwrap(box.sent.first?.text).contains(decision.id))
    }

    func testWatchingNudgeRidesAlongWithANewDigest() async throws {
        let (store, monitor, b, clock, _, box) = digestSetup()
        let view = Flag()
        view.on = true
        monitor.captainChatInView = { _ in view.on }
        let card = store.addCard(title: "Open ticket", boardID: b.id, columnID: b.columns[0].id)!
        store.selectedCardID = card.id
        var old = leftForUser(.action, "Merge PR 7", at: clock.now)
        old.cardID = card.id
        store.addInboxItem(old, to: b.id)
        await monitor.sendInboxDigests()
        clock.now += 21
        var fresh = item(.decision, "Pick a DB")
        fresh.cardID = card.id
        store.addInboxItem(fresh, to: b.id)
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1, "One message, not two")
        let text = try XCTUnwrap(box.sent.first?.text)
        XCTAssertTrue(text.hasPrefix("[Clawban] Inbox triage: 1 new item"))
        XCTAssertTrue(text.contains(InboxActions.watchingMarker))
        XCTAssertEqual(store.inboxItem(fresh.id)?.item.digestedAt, clock.now)
        XCTAssertNil(store.inboxItem(fresh.id)?.item.presentedAt, "Not reviewed yet, so not raised yet")
        XCTAssertEqual(store.inboxItem(old.id)?.item.presentedAt, clock.now)
    }

    func testWatchingNudgeOnlyRaisesTheOpenCardsItems() {
        let open = UUID(), other = UUID()
        var here = leftForUser(.decision, "Pick a DB", at: .now)
        here.cardID = open
        var elsewhere = leftForUser(.decision, "Other ticket", at: .now)
        elsewhere.cardID = other
        var boardLevel = leftForUser(.decision, "Board wide", at: .now)
        boardLevel.cardID = nil
        let items = [here, elsewhere, boardLevel]

        XCTAssertEqual(InboxActions.presentable(items, onCard: open, now: .now).map(\.id), [here.id])
        XCTAssertEqual(InboxActions.presentable(items, onCard: other, now: .now).map(\.id), [elsewhere.id])
        XCTAssertTrue(InboxActions.presentable(items, onCard: nil, now: .now).isEmpty, "No card open, nothing raised")
    }

    func testNoWatchingNudgeRightAfterTheUserAnsweredElsewhere() {
        var i = leftForUser(.decision, "Pick a DB", at: .now)
        XCTAssertTrue(InboxActions.shouldPresent(i, now: .now))
        i.userSpokeAt = .now - 60
        XCTAssertFalse(InboxActions.shouldPresent(i, now: .now))
        i.userSpokeAt = nil
        i.presentedAt = .now
        XCTAssertFalse(InboxActions.shouldPresent(i, now: .now))
    }

    func testCaptainChatShowingOnlyForTheBoardChat() {
        let (store, b, card) = makeStore()
        XCTAssertFalse(store.captainChatShowing(b.id))
        store.updateMatePanel(for: b.id) { $0.isOpen = true; $0.tab = .chat }
        XCTAssertTrue(store.captainChatShowing(b.id))
        store.updateMatePanel(for: b.id) { $0.tab = .inbox }
        XCTAssertFalse(store.captainChatShowing(b.id))
        store.updateMatePanel(for: b.id) { $0.tab = .chat; $0.agentCardID = card.id }
        XCTAssertFalse(store.captainChatShowing(b.id), "An agent's chat is on show")
        store.updateMatePanel(for: b.id) { $0.agentCardID = nil; $0.matesOpen = true }
        XCTAssertFalse(store.captainChatShowing(b.id), "The Crew is on show")
        store.updateMatePanel(for: b.id) { $0.matesOpen = false; $0.missionID = UUID() }
        XCTAssertFalse(store.captainChatShowing(b.id), "A mission's chat is on show")
        store.updateMatePanel(for: b.id) { $0.missionID = nil; $0.isOpen = false; $0.fullView = true }
        XCTAssertTrue(store.captainChatShowing(b.id), "The Shipping Yard shows the board chat")
    }

    func testLatestRunCountsAWaitingRunAsActive() throws {
        let path = dir.appendingPathComponent("state.sqlite").path
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(path, &db), SQLITE_OK)
        sqlite3_exec(db, """
            CREATE TABLE orchestration_v2_projection_runs (thread_id TEXT, ordinal INTEGER, status TEXT, completed_at TEXT);
            INSERT INTO orchestration_v2_projection_runs VALUES ('m', 1, 'completed', '2026-01-01T10:00:00Z');
            INSERT INTO orchestration_v2_projection_runs VALUES ('m', 2, 'waiting', NULL);
            INSERT INTO orchestration_v2_projection_runs VALUES ('d', 1, 'completed', '2026-01-01T10:00:00.000Z');
            INSERT INTO orchestration_v2_projection_runs VALUES ('f', 1, 'failed', '2026-01-01T10:00:00Z');
            INSERT INTO orchestration_v2_projection_runs VALUES ('q', 1, 'running', NULL);
            INSERT INTO orchestration_v2_projection_runs VALUES ('q', 2, 'cancelled', '2026-01-01T10:01:00Z');
            """, nil, nil, nil)
        sqlite3_close(db)
        let waiting = try XCTUnwrap(InboxActions.latestRun(threadID: "m", dbPath: path))
        XCTAssertTrue(waiting.active)
        XCTAssertFalse(waiting.completed)
        XCTAssertFalse(InboxActions.isLull(waiting, now: .now))
        let done = try XCTUnwrap(InboxActions.latestRun(threadID: "d", dbPath: path))
        XCTAssertFalse(done.active)
        XCTAssertTrue(done.completed)
        XCTAssertNotNil(done.endedAt)
        let failed = try XCTUnwrap(InboxActions.latestRun(threadID: "f", dbPath: path))
        XCTAssertFalse(failed.active)
        XCTAssertFalse(failed.completed, "Failed runs do not count as a clean review")
        let runningWithCancelledQueued = try XCTUnwrap(InboxActions.latestRun(threadID: "q", dbPath: path))
        XCTAssertTrue(runningWithCancelledQueued.active, "An earlier still-running turn keeps the thread active")
        XCTAssertEqual(InboxActions.latestRun(threadID: "none", dbPath: path), InboxActions.LatestRun(active: false, endedAt: nil))
        XCTAssertNil(InboxActions.latestRun(threadID: "m", dbPath: dir.appendingPathComponent("missing.sqlite").path))
    }

    func testNoDigestBeforeTheMateIsQuiet() async {
        let (store, monitor, b, clock, run, box) = digestSetup()
        store.addInboxItem(item(), to: b.id)
        let ended = clock.now - InboxActions.lull / 2
        run.run = InboxActions.LatestRun(active: false, endedAt: ended)
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty)
        clock.now = ended + InboxActions.lull + AgentMonitor.digestCheckInterval + 1
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)
    }

    func testNotTwiceWithinTheSpacingAndOnlyUndigestedItems() async throws {
        let (store, monitor, b, clock, _, box) = digestSetup()
        let first = item(.decision, "First")
        store.addInboxItem(first, to: b.id)
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)

        let second = item(.action, "Second")
        store.addInboxItem(second, to: b.id)
        clock.now += InboxActions.digestSpacing / 2
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1, "Within the spacing")

        clock.now += InboxActions.digestSpacing
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 2)
        let text = try XCTUnwrap(box.sent.last?.text)
        XCTAssertTrue(text.contains("1 new item"))
        XCTAssertTrue(text.contains("Second"))
        XCTAssertFalse(text.contains("First"), "Already digested")

        clock.now += InboxActions.digestSpacing
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 2, "Nothing new")
    }

    func testFailedDigestStaysUndigestedButWaitsOutTheSpacing() async {
        let (store, monitor, b, clock, _, box) = digestSetup()
        let it = item()
        store.addInboxItem(it, to: b.id)
        box.fail = true
        await monitor.sendInboxDigests()
        XCTAssertNil(store.inboxItem(it.id)?.item.digestedAt)
        box.fail = false
        clock.now += InboxActions.digestSpacing / 2
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty, "The failed attempt counts for the spacing")
        clock.now += InboxActions.digestSpacing
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)
        XCTAssertNotNil(store.inboxItem(it.id)?.item.digestedAt)
    }

    func testNoDigestForCompletedBoardsBoardsWithoutAMinionOrResolvedItems() async {
        let (store, monitor, b, _, _, box) = digestSetup(completed: true)
        store.addInboxItem(item(), to: b.id)
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty, "Completed")

        let (soloStore, soloMonitor, solo, _, _, soloBox) = digestSetup(minion: false)
        soloStore.addInboxItem(item(), to: solo.id)
        await soloMonitor.sendInboxDigests()
        XCTAssertTrue(soloBox.sent.isEmpty, "No minion")

        let (rStore, rMonitor, rBoard, _, _, rBox) = digestSetup()
        let done = item()
        rStore.addInboxItem(done, to: rBoard.id)
        rStore.resolveInboxItem(done.id, boardID: rBoard.id, resolution: "Dismissed")
        await rMonitor.sendInboxDigests()
        XCTAssertTrue(rBox.sent.isEmpty, "Only open items")
    }

    func testNoDigestWhenTheRunCantBeRead() async {
        let (store, monitor, b, clock, run, box) = digestSetup()
        store.addInboxItem(item(), to: b.id)
        let lull = run.run
        run.run = nil
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty)
        run.run = lull
        clock.now += 61
        await monitor.sendInboxDigests()
        XCTAssertEqual(box.sent.count, 1)
    }

    func testNoDigestWhenThreadsCantBeMessaged() async {
        let (store, monitor, b, _, _, box) = digestSetup()
        store.addInboxItem(item(), to: b.id)
        monitor.canMessageThreads = { false }
        await monitor.sendInboxDigests()
        XCTAssertTrue(box.sent.isEmpty)
    }

    // MARK: Instructions

    func testPromptsDescribeTheInbox() {
        var board = Board(name: "B", columns: Board.personalColumns())
        board.mate = MateLink(threadID: "m")
        board.minion = MateLink(threadID: "n")
        let mate = MateSession.prompt(for: board)
        XCTAssertTrue(mate.contains("Inbox triage"))
        XCTAssertTrue(mate.contains("`clawban_inbox_resolve`"))
        XCTAssertFalse(mate.contains("[Minion]` messages"), "The minion no longer messages the captain")
        let minion = MateSession.prompt(for: board, role: .minion)
        XCTAssertTrue(minion.contains("You and the captain"))
        XCTAssertTrue(minion.contains("`[User] Re: …`"))
        XCTAssertTrue(minion.contains("`fyi`"))
        XCTAssertTrue(minion.contains("`clawban_notify_user` is refused for you"))
        XCTAssertFalse(MateSession.handover.contains("[Minion] messages"))
        XCTAssertTrue(MateSession.handover.contains("clawban_inbox_resolve"))
        XCTAssertTrue(MateNotifications.minionReminder.contains("[User] Re:"))
        XCTAssertTrue(MateNotifications.mateWithMinionReminder.contains("clawban_inbox_resolve"))
        XCTAssertFalse(MateNotifications.mateWithMinionReminder.contains("[Minion]"))
    }

    func testMatesDrawWhatTheyTellTheUserAndTheMinionDoesNot() {
        var board = Board(name: "B", columns: Board.personalColumns())
        let rule = "**Sketch it; don't write it.**"
        XCTAssertTrue(MateSession.prompt(for: board).contains(rule))
        XCTAssertTrue(MateSession.prompt(for: board).contains("`compare`"))
        board.minion = MateLink(threadID: "n")
        XCTAssertTrue(MateSession.prompt(for: board).contains(rule))
        let minion = MateSession.prompt(for: board, role: .minion)
        XCTAssertFalse(minion.contains(rule))
        XCTAssertFalse(minion.contains("html_render"))
        XCTAssertTrue(MateNotifications.operatingReminder.contains("clawban_sketch"))
        XCTAssertTrue(MateNotifications.mateWithMinionReminder.contains("clawban_sketch"))
        XCTAssertFalse(MateNotifications.minionReminder.contains("html_render"))
    }

    func testV4Entries() throws {
        XCTAssertGreaterThanOrEqual(MateUpdates.currentVersion, 8)
        var board = Board(name: "B", columns: Board.personalColumns())
        board.mate = MateLink(threadID: "m")
        let solo = MateUpdates.pending(since: 3, board: board, role: .mate).filter { $0.version == 4 }
        XCTAssertEqual(solo.count, 1)
        XCTAssertEqual(solo.first?.text, MateSession.drawInChat)

        board.minion = MateLink(threadID: "n")
        let mate = MateUpdates.pending(since: 3, board: board, role: .mateWithMinion).filter { $0.version == 4 }
        XCTAssertEqual(mate.count, 1)
        let mateText = try XCTUnwrap(mate.first?.text)
        XCTAssertTrue(mateText.contains("Inbox triage"))
        XCTAssertTrue(mateText.contains("clawban_inbox_resolve"))
        XCTAssertTrue(mateText.contains("**Sketch it; don't write it.**"))

        let minion = MateUpdates.pending(since: 3, board: board, role: .minion).filter { $0.version == 4 }
        XCTAssertEqual(minion.count, 1)
        let minionText = try XCTUnwrap(minion.first?.text)
        XCTAssertTrue(minionText.contains("You and the captain"))
        XCTAssertTrue(minionText.contains("clawban_tell_mate"))
        XCTAssertFalse(minionText.contains("html_render"))
        XCTAssertFalse(minionText.contains("You and your minion"))

        // An adopted captain gets the drawing rule once, in its v4 place.
        let message = try XCTUnwrap(MateUpdates.message(since: nil, board: board, role: .mateWithMinion))
        XCTAssertEqual(message.components(separatedBy: "**Sketch it; don't write it.**").count, 2)
        let soloBoard = Board(name: "S", columns: Board.personalColumns())
        let soloMessage = try XCTUnwrap(MateUpdates.message(since: nil, board: soloBoard, role: .mate))
        XCTAssertEqual(soloMessage.components(separatedBy: "**Sketch it; don't write it.**").count, 2)
    }

    func testCardIsReadFromALinkInTheMessage() {
        let id = UUID()
        var item = InboxItem(kind: .action, summary: "s", detail: "Merge it. Card: clawban://card/\(id.uuidString)")
        XCTAssertEqual(item.linkedCardID, id)
        let other = UUID()
        item.cardID = other
        XCTAssertEqual(item.linkedCardID, other, "An explicit card wins")
        XCTAssertNil(InboxItem(kind: .fyi, summary: "s", detail: "no link").linkedCardID)
    }

    func testDigestsReachTheMateWithinAboutHalfAMinute() {
        XCTAssertLessThanOrEqual(InboxActions.lull + AgentMonitor.digestCheckInterval, 30)
        XCTAssertLessThanOrEqual(InboxActions.digestSpacing, 60)
    }

    func testBusyNoteRidesOnTheUsersMessageAndStaysOutOfTheirBubble() {
        let boardID = UUID()
        let a = item(.decision, "Skip session 3?"), f = item(.fyi, "Checks are green")
        let note = InboxActions.busyNote([a, f], boardID: boardID, cards: [])
        XCTAssertTrue(note.hasPrefix("\n\n" + InboxActions.busyNoteMarker))
        XCTAssertTrue(note.contains("- \(a.id) [\(a.kind.label)] Skip session 3?"))
        XCTAssertTrue(note.contains("- \(f.id) [\(f.kind.label)] Checks are green"))
        XCTAssertEqual(InboxActions.busyNote([], boardID: boardID, cards: []), "")

        let image = MateTranscript.pathMarker(for: URL(fileURLWithPath: "/tmp/shot.png"))
        let sent = "can we retry it?\n\n" + image + note
        let shown = MateTranscript.extractPathImages(sent)
        XCTAssertEqual(shown.text, "can we retry it?")
        XCTAssertEqual(shown.images.map(\.name), ["shot.png"])
        XCTAssertEqual(MateTranscript.extractPathImages("plain").text, "plain")
    }
}
