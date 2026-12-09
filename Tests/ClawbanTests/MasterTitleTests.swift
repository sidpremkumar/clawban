import XCTest
@testable import Clawban

@MainActor
final class MasterTitleTests: XCTestCase {
    private func board(_ name: String = "Eng") -> Board { Board(name: name, columns: Board.personalColumns()) }

    func testMarkedTitlesAreLeftAlone() {
        XCTAssertNil(MasterTitle.reconciled(current: "[👑 master]: Eng", board: board()))
        XCTAssertNil(MasterTitle.reconciled(current: "  [👑 master] anything", board: board()))
    }

    func testUnmarkedTitleKeepsItsNameUnderTheMark() {
        XCTAssertEqual(MasterTitle.reconciled(current: "Platform coordinator", board: board()), "[👑 master]: Platform coordinator")
        XCTAssertEqual(MasterTitle.reconciled(current: "[🦞 Eng] Platform coordinator", board: board()),
                       "[👑 master]: Platform coordinator", "A card mark is dropped")
    }

    func testOlderMasterStylesAreCleanedUpNotStacked() {
        XCTAssertEqual(MasterTitle.reconciled(current: "👑 Secutiry Audit Master", board: board()),
                       "[👑 master]: Secutiry Audit Master")
        XCTAssertEqual(MasterTitle.reconciled(current: "Clawban master: Axe Vitalize-perview.com", board: board()),
                       "[👑 master]: Axe Vitalize-perview.com")
        XCTAssertEqual(MasterTitle.reconciled(current: "master - Eng", board: board()), "[👑 master]: Eng")
        XCTAssertEqual(MasterTitle.reconciled(current: "👑 master:", board: board("Eng")), "[👑 master]: Eng")
        XCTAssertEqual(MasterTitle.reconciled(current: "Mastering the build", board: board()),
                       "[👑 master]: Mastering the build", "Only a real prefix is stripped")
    }

    func testEmptyTitleUsesTheBoardName() {
        XCTAssertEqual(MasterTitle.reconciled(current: nil, board: board("Eng")), "[👑 master]: Eng")
        XCTAssertEqual(MasterTitle.reconciled(current: "  ", board: board("Eng")), "[👑 master]: Eng")
        XCTAssertEqual(MasterTitle.title(board: board("Eng")), "[👑 master]: Eng")
    }

    // MARK: Monitor

    private func setUp(title: String?, canRename: Bool = true) throws -> (AppStore, AgentMonitor, Clock, [String]) {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("mt-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let b = store.addBoard(board())
        store.setMaster(MasterLink(threadID: "m-1", link: nil, startedAt: .now), for: b.id)
        let monitor = AgentMonitor(store: store)
        let clock = Clock()
        monitor.now = { clock.now }
        monitor.canRetitle = { canRename }
        monitor.threadTitle = { _ in title }
        return (store, monitor, clock, [])
    }

    final class Clock: @unchecked Sendable { var now = Date(timeIntervalSince1970: 2_000_000) }
    final class Sink: @unchecked Sendable { var sets: [String] = [] }

    func testUnmarkedMasterIsRenamedOnceAndRetriedOnlyAfterTheCooldown() async throws {
        let (_, monitor, clock, _) = try setUp(title: "Platform coordinator")
        let sink = Sink()
        monitor.retitleThread = { _, u in if case .set(let t) = u { sink.sets.append(t) } }
        await monitor.reconcileMasterTitles()
        XCTAssertEqual(sink.sets, ["[👑 master]: Platform coordinator"])
        clock.now += 61
        await monitor.reconcileMasterTitles()
        XCTAssertEqual(sink.sets.count, 1, "T3 may have undone it; not fought over every minute")
        clock.now += AgentMonitor.masterTitleRetry
        await monitor.reconcileMasterTitles()
        XCTAssertEqual(sink.sets.count, 2)
    }

    func testMarkedMasterAndMissingTitleAndNoTokenDoNothing() async throws {
        for (title, can) in [("[👑 master]: Eng", true), (nil, true), ("Platform coordinator", false)] as [(String?, Bool)] {
            let (_, monitor, _, _) = try setUp(title: title, canRename: can)
            let sink = Sink()
            monitor.retitleThread = { _, u in if case .set(let t) = u { sink.sets.append(t) } }
            await monitor.reconcileMasterTitles()
            XCTAssertTrue(sink.sets.isEmpty, "\(String(describing: title)) \(can)")
        }
    }
}
