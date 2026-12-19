import XCTest
@testable import Clawban

@MainActor
final class MateTitleTests: XCTestCase {
    private func board(_ name: String = "Eng") -> Board { Board(name: name, columns: Board.personalColumns()) }

    func testMarkedTitlesAreLeftAlone() {
        XCTAssertNil(MateTitle.reconciled(current: "[⚓ captain]: Eng", board: board()))
        XCTAssertNil(MateTitle.reconciled(current: "  [⚓ captain] anything", board: board()))
    }

    func testUnmarkedTitleKeepsItsNameUnderTheMark() {
        XCTAssertEqual(MateTitle.reconciled(current: "Platform coordinator", board: board()), "[⚓ captain]: Platform coordinator")
        XCTAssertEqual(MateTitle.reconciled(current: "[🦞 Eng] Platform coordinator", board: board()),
                       "[⚓ captain]: Platform coordinator", "A card mark is dropped")
    }

    func testOlderMasterStylesAreCleanedUpNotStacked() {
        XCTAssertEqual(MateTitle.reconciled(current: "[👑 master]: Eng", board: board()), "[⚓ captain]: Eng",
                       "Titles from before the rename get the new mark")
        XCTAssertEqual(MateTitle.reconciled(current: "[👑 master]:", board: board("Eng")), "[⚓ captain]: Eng")
        XCTAssertEqual(MateTitle.reconciled(current: "👑 Secutiry Audit Master", board: board()),
                       "[⚓ captain]: Secutiry Audit Master")
        XCTAssertEqual(MateTitle.reconciled(current: "Clawban master: Axe Vitalize-perview.com", board: board()),
                       "[⚓ captain]: Axe Vitalize-perview.com")
        XCTAssertEqual(MateTitle.reconciled(current: "master - Eng", board: board()), "[⚓ captain]: Eng")
        XCTAssertEqual(MateTitle.reconciled(current: "👑 master:", board: board("Eng")), "[⚓ captain]: Eng")
        XCTAssertEqual(MateTitle.reconciled(current: "Mastering the build", board: board()),
                       "[⚓ captain]: Mastering the build", "Only a real prefix is stripped")
    }

    func testEmptyTitleUsesTheBoardName() {
        XCTAssertEqual(MateTitle.reconciled(current: nil, board: board("Eng")), "[⚓ captain]: Eng")
        XCTAssertEqual(MateTitle.reconciled(current: "  ", board: board("Eng")), "[⚓ captain]: Eng")
        XCTAssertEqual(MateTitle.title(board: board("Eng")), "[⚓ captain]: Eng")
    }

    // MARK: Monitor

    private func setUp(title: String?, canRename: Bool = true) throws -> (AppStore, AgentMonitor, Clock, [String]) {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("mt-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let b = store.addBoard(board())
        store.setMate(MateLink(threadID: "m-1", link: nil, startedAt: .now), for: b.id)
        let monitor = AgentMonitor(store: store)
        let clock = Clock()
        monitor.now = { clock.now }
        monitor.canRetitle = { canRename }
        monitor.threadTitle = { _ in title }
        return (store, monitor, clock, [])
    }

    final class Clock: @unchecked Sendable { var now = Date(timeIntervalSince1970: 2_000_000) }
    final class Sink: @unchecked Sendable { var sets: [String] = [] }

    func testUnmarkedMateIsRenamedOnceAndRetriedOnlyAfterTheCooldown() async throws {
        let (_, monitor, clock, _) = try setUp(title: "Platform coordinator")
        let sink = Sink()
        monitor.retitleThread = { _, u in if case .set(let t) = u { sink.sets.append(t) } }
        await monitor.reconcileMateTitles()
        XCTAssertEqual(sink.sets, ["[⚓ captain]: Platform coordinator"])
        clock.now += 61
        await monitor.reconcileMateTitles()
        XCTAssertEqual(sink.sets.count, 1, "T3 may have undone it; not fought over every minute")
        clock.now += AgentMonitor.mateTitleRetry
        await monitor.reconcileMateTitles()
        XCTAssertEqual(sink.sets.count, 2)
    }

    func testMarkedMateAndMissingTitleAndNoTokenDoNothing() async throws {
        for (title, can) in [("[⚓ captain]: Eng", true), (nil, true), ("Platform coordinator", false)] as [(String?, Bool)] {
            let (_, monitor, _, _) = try setUp(title: title, canRename: can)
            let sink = Sink()
            monitor.retitleThread = { _, u in if case .set(let t) = u { sink.sets.append(t) } }
            await monitor.reconcileMateTitles()
            XCTAssertTrue(sink.sets.isEmpty, "\(String(describing: title)) \(can)")
        }
    }
}
