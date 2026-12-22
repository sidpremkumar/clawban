import Foundation
import XCTest
@testable import Clawban

/// Dock icon badge: mirrors The Bridge item count (`Bridge.items(in:)`) on `NSApp.dockTile.badgeLabel`, stays in sync
/// across store mutations even without any view mounted, and respects the Settings toggle.
@MainActor
final class DockBadgeTests: XCTestCase {
    private var suiteNames: [String] = []
    private var tempDirs: [URL] = []

    override func tearDown() {
        for name in suiteNames {
            UserDefaults(suiteName: name)?.removePersistentDomain(forName: name)
        }
        suiteNames.removeAll()
        for dir in tempDirs {
            try? FileManager.default.removeItem(at: dir)
        }
        tempDirs.removeAll()
        super.tearDown()
    }

    private func makeStore() -> AppStore {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("dock-badge-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        tempDirs.append(dir)
        let panelSuite = "dock-badge-panel-\(UUID().uuidString)"
        suiteNames.append(panelSuite)
        return AppStore(fileURL: dir.appendingPathComponent("store.json"),
                        panelDefaults: UserDefaults(suiteName: panelSuite))
    }

    private func makeDefaults() -> UserDefaults {
        let suite = "dock-badge-prefs-\(UUID().uuidString)"
        suiteNames.append(suite)
        return UserDefaults(suiteName: suite)!
    }

    /// Lets any scheduled MainActor observation refresh task run.
    private func settle() async {
        await Task.yield()
        await Task.yield()
        try? await Task.sleep(for: .milliseconds(20))
    }

    func testBadgeLabelFormatting() {
        XCTAssertNil(DockBadge.badgeLabel(for: 0))
        XCTAssertNil(DockBadge.badgeLabel(for: -3))
        XCTAssertEqual(DockBadge.badgeLabel(for: 1), "1")
        XCTAssertEqual(DockBadge.badgeLabel(for: 14), "14")
        XCTAssertNil(DockBadge.badgeLabel(for: 5, enabled: false))
    }

    func testInitialSyncReflectsExistingBridgeItems() throws {
        let store = makeStore()
        let defaults = makeDefaults()
        let board = store.addBoard(Board(name: "Alpha", columns: Board.projectColumns()))
        let col = try XCTUnwrap(board.column(for: .inProgress)).id
        let card = try XCTUnwrap(store.addCard(title: "Fix build", boardID: board.id, columnID: col))
        store.setAgent(CardAgent(threadID: "t-1", status: .failed), for: card.id)
        store.addInboxItem(InboxItem(kind: .decision, summary: "Ship now?", detail: ""), to: board.id)

        var applied: [String?] = []
        let badge = DockBadge(store: store, defaults: defaults) { applied.append($0) }
        badge.start()
        defer { badge.stop() }

        XCTAssertEqual(applied, ["2"])
        // Calling start() a second time is a no-op.
        badge.start()
        XCTAssertEqual(applied, ["2"])
    }

    func testUpdatesAutomaticallyAsBridgeItemsAppearAndResolve() async throws {
        let store = makeStore()
        let defaults = makeDefaults()
        var b1 = Board(name: "One", columns: Board.projectColumns())
        b1.mate = MateLink(threadID: "mate-1")
        b1.notifyMate = false
        let one = store.addBoard(b1)
        let inProgress = try XCTUnwrap(one.column(for: .inProgress)).id

        var applied: [String?] = []
        let badge = DockBadge(store: store, defaults: defaults) { applied.append($0) }
        badge.start()
        defer { badge.stop() }

        XCTAssertEqual(applied, [nil])

        // 1) Agent stops on a question -> badge becomes "1".
        let card = try XCTUnwrap(store.addCard(title: "Migrate DB", boardID: one.id, columnID: inProgress))
        var asking = CardAgent(threadID: "t-ask", status: .waiting)
        asking.waitingRequest = "Use Postgres 16?"
        asking.waitingKind = .question
        store.setAgent(asking, for: card.id)
        await settle()
        XCTAssertEqual(applied, [nil, "1"])

        // 2) An unrelated plain card does not alter the badge.
        _ = store.addCard(title: "Write docs", boardID: one.id, columnID: inProgress)
        await settle()
        XCTAssertEqual(applied, [nil, "1"])

        // 3) An FYI inbox item stays off the Bridge and does not alter the badge.
        store.addInboxItem(InboxItem(kind: .fyi, summary: "Deployed to staging", detail: ""), to: one.id)
        await settle()
        XCTAssertEqual(applied, [nil, "1"])

        // 4) A decision inbox item shows in the Bridge -> badge becomes "2".
        let decision = InboxItem(kind: .decision, summary: "Pick region", detail: "")
        store.addInboxItem(decision, to: one.id)
        await settle()
        XCTAssertEqual(applied, [nil, "1", "2"])

        // 5) A mission waiting question on a second board -> badge becomes "3".
        var b2 = Board(name: "Two", columns: Board.projectColumns())
        var mission = Mission(title: "Rollout", goal: "Ship")
        mission.phase = .planning
        mission.questions = [MissionQuestion(question: "Canary 10%?", askedAt: .now)]
        b2.missions = [mission]
        let two = store.addBoard(b2)
        await settle()
        XCTAssertEqual(applied, [nil, "1", "2", "3"])

        // 6) Completing board Two drops its mission question -> badge becomes "2".
        store.syncMutate { data in
            if let i = data.boards.firstIndex(where: { $0.id == two.id }) {
                data.boards[i].completedAt = .now
            }
        }
        await settle()
        XCTAssertEqual(applied, [nil, "1", "2", "3", "2"])

        // 7) Resolving the inbox decision and clearing the agent's wait -> badge clears back to nil.
        store.resolveInboxItem(decision.id, boardID: one.id, resolution: "us-east-1")
        var running = asking
        running.status = .running
        running.waitingRequest = nil
        running.waitingKind = nil
        store.setAgent(running, for: card.id)
        await settle()
        XCTAssertEqual(applied, [nil, "1", "2", "3", "2", nil])
    }

    func testUnreviewedMinionItemWaitsForCaptainReview() async {
        let store = makeStore()
        let defaults = makeDefaults()
        var board = Board(name: "Triaged", columns: Board.projectColumns())
        board.mate = MateLink(threadID: "captain-1")
        board.minion = MateLink(threadID: "minion-1")
        let added = store.addBoard(board)

        var applied: [String?] = []
        let badge = DockBadge(store: store, defaults: defaults) { applied.append($0) }
        badge.start()
        defer { badge.stop() }
        XCTAssertEqual(applied, [nil])

        let item = InboxItem(kind: .decision, summary: "Approve rollout?", detail: "")
        store.addInboxItem(item, to: added.id)
        await settle()
        XCTAssertEqual(applied, [nil], "Unreviewed minion item is not in the Bridge yet")

        store.syncMutate { data in
            if let bi = data.boards.firstIndex(where: { $0.id == added.id }),
               let ii = data.boards[bi].inbox?.firstIndex(where: { $0.id == item.id }) {
                data.boards[bi].inbox?[ii].reviewedAt = .now
            }
        }
        await settle()
        XCTAssertEqual(applied, [nil, "1"])
    }

    func testDisablingAndReenablingPreferenceTogglesBadge() async throws {
        let store = makeStore()
        let defaults = makeDefaults()
        let board = store.addBoard(Board(name: "Alpha", columns: Board.projectColumns()))
        store.addInboxItem(InboxItem(kind: .decision, summary: "Decision 1", detail: ""), to: board.id)

        var applied: [String?] = []
        let badge = DockBadge(store: store, defaults: defaults) { applied.append($0) }
        badge.start()
        defer { badge.stop() }
        XCTAssertEqual(applied, ["1"])

        // Disabling clears the badge immediately.
        defaults.set(false, forKey: DockBadge.enabledKey)
        await settle()
        XCTAssertEqual(applied, ["1", nil])

        // New Bridge items while disabled don't re-show the badge.
        store.addInboxItem(InboxItem(kind: .decision, summary: "Decision 2", detail: ""), to: board.id)
        await settle()
        XCTAssertEqual(applied, ["1", nil])

        // Unrelated UserDefaults writes are ignored.
        defaults.set("unrelated", forKey: "some.other.key")
        await settle()
        XCTAssertEqual(applied, ["1", nil])

        // Re-enabling restores the live count and resumes tracking.
        defaults.set(true, forKey: DockBadge.enabledKey)
        await settle()
        XCTAssertEqual(applied, ["1", nil, "2"])

        store.addInboxItem(InboxItem(kind: .decision, summary: "Decision 3", detail: ""), to: board.id)
        await settle()
        XCTAssertEqual(applied, ["1", nil, "2", "3"])
    }

    func testStopClearsBadgeAndStopsObserving() async {
        let store = makeStore()
        let defaults = makeDefaults()
        let board = store.addBoard(Board(name: "Alpha", columns: Board.projectColumns()))
        store.addInboxItem(InboxItem(kind: .decision, summary: "Decision 1", detail: ""), to: board.id)

        var applied: [String?] = []
        let badge = DockBadge(store: store, defaults: defaults) { applied.append($0) }
        badge.start()
        XCTAssertEqual(applied, ["1"])

        badge.stop(clearBadge: true)
        XCTAssertEqual(applied, ["1", nil])

        store.addInboxItem(InboxItem(kind: .decision, summary: "Decision 2", detail: ""), to: board.id)
        await settle()
        XCTAssertEqual(applied, ["1", nil])
    }

    func testSettingsSearchFindsDockBadgeInNotifications() {
        XCTAssertEqual(SettingsSection.search("dock badge").first, .notifications)
        XCTAssertTrue(SettingsSection.search("bridge dock").contains(.notifications))
    }
}
