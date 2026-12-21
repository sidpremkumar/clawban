import AppKit
import XCTest
@testable import Clawban

/// `@` and ⌘-click on missions in the captain chat: the `clawban://mission/<id>` link, the picker's search, and the pill.
@MainActor
final class MissionMentionTests: XCTestCase {
    private func mission(_ title: String, goal: String = "", phase: MissionPhase = .planning) -> Mission {
        var m = Mission(title: title, goal: goal)
        m.phase = phase
        return m
    }

    func testMissionDeepLinkRoundTrips() {
        let id = UUID()
        let link = DeepLink.mission(id)
        XCTAssertEqual(link.string, "clawban://mission/\(id.uuidString)")
        XCTAssertEqual(DeepLink(url: link.url), link)
        XCTAssertEqual(link.label, "Open mission")
    }

    func testSearchListsOpenMissionsOnly() {
        let a = mission("Offline mode"), b = mission("Search"), done = mission("Old thing", phase: .done)
        let gone = mission("Dropped", phase: .cancelled)
        XCTAssertEqual(MissionMentions.search([a, done, b, gone], query: "").map(\.id), [a.id, b.id])
    }

    func testSearchRanksTitlePrefixThenWordsThenGoal() {
        let byGoal = mission("Alpha", goal: "make sync work offline")
        let byWords = mission("Work on offline sync")
        let byPrefix = mission("Offline mode")
        let hits = MissionMentions.search([byGoal, byWords, byPrefix], query: "offline")
        XCTAssertEqual(hits.map(\.id), [byPrefix.id, byWords.id, byGoal.id])
        XCTAssertTrue(MissionMentions.search([byGoal], query: "zzz").isEmpty)
    }

    func testTypingMissionListsThemAll() {
        let a = mission("Offline mode"), b = mission("Search")
        XCTAssertEqual(MissionMentions.search([a, b], query: "miss").count, 2)
    }

    func testSearchHonoursTheLimit() {
        let list = (0..<6).map { mission("M\($0)") }
        XCTAssertEqual(MissionMentions.search(list, query: "", limit: 3).count, 3)
    }

    func testReferenceIsAMarkdownLinkToTheMission() {
        let m = mission("Offline [beta] mode")
        let ref = MissionMentions.reference(for: m)
        XCTAssertEqual(ref, "[Mission: Offline (beta) mode](clawban://mission/\(m.id.uuidString))")
    }

    func testInsertAtCursorSpacesTheReference() {
        let m = mission("Offline mode")
        let ref = MissionMentions.reference(for: m)
        let r = CardMentions.insert(reference: ref, into: "see and more", at: 3)
        XCTAssertEqual(r.text, "see " + ref + " and more")
        XCTAssertEqual(r.cursor, ("see " + ref).count)
    }

    func testInsertReplacesTheAtToken() {
        let m = mission("Offline mode")
        let text = "check @off"
        let token = CardMentions.token(in: text, cursor: (text as NSString).length)!
        let r = CardMentions.insert(reference: MissionMentions.reference(for: m), into: text, replacing: token.range)
        XCTAssertEqual(r.text, "check " + MissionMentions.reference(for: m) + " ")
    }

    func testComposerShowsAMissionLinkAsOnePill() {
        let m = mission("Offline mode")
        let md = "ask about " + MissionMentions.reference(for: m) + " now"
        let attributed = ComposerPills.attributed(from: md, font: .systemFont(ofSize: 12), color: .white)
        var pills = 0
        attributed.enumerateAttribute(.attachment, in: NSRange(location: 0, length: attributed.length)) { v, _, _ in
            if v is ComposerPills.Attachment { pills += 1 }
        }
        XCTAssertEqual(pills, 1)
        XCTAssertEqual(ComposerPills.markdown(from: attributed), md, "The draft stays the plain markdown the captain reads")
    }

    func testMissionInfoCarriesItsLink() {
        let m = mission("Offline mode")
        XCTAssertEqual(ToolRouter.missionInfo(m)["link"] as? String, DeepLink.mission(m.id).string)
    }

    func testMateIsToldAboutMissionLinks() {
        XCTAssertGreaterThanOrEqual(MateUpdates.currentVersion, 18)
        XCTAssertTrue(MateSession.missionMentions.contains("clawban://mission/"))
        let board = Board(name: "B", columns: Board.personalColumns())
        XCTAssertEqual(MateUpdates.pending(since: 17, board: board, role: .mate).prefix(1).map(\.text), [MateSession.missionMentions])
        XCTAssertEqual(MateUpdates.pending(since: 17, board: board, role: .minion).map(\.version), [19, 21, 24, 25, 28], "Only the later entries that reach a minion")
    }
}
