import SwiftUI
import XCTest
@testable import Clawban

@MainActor
final class StatusColorTests: XCTestCase {
    private func tempStore() -> AppStore {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-status-colors-\(UUID().uuidString)")
        try! FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
        return AppStore(fileURL: dir.appendingPathComponent("store.json"))
    }

    private func tempThemeStore() -> (ThemeStore, UserDefaults, String) {
        let suite = "StatusColorTests-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        addTeardownBlock { defaults.removePersistentDomain(forName: suite) }
        return (ThemeStore(defaults: defaults, readInitial: false), defaults, suite)
    }

    func testHexNormalizationAndColorRoundTrip() {
        XCTAssertEqual(HexColor.normalize("#f2c94c"), "#F2C94C")
        XCTAssertEqual(HexColor.normalize("  5e6ad2 "), "#5E6AD2")
        XCTAssertEqual(HexColor.normalize("#0f8"), "#00FF88")
        XCTAssertEqual(HexColor.normalize("abc"), "#AABBCC")
        XCTAssertNil(HexColor.normalize(""))
        XCTAssertNil(HexColor.normalize("   "))
        XCTAssertNil(HexColor.normalize("#12345"))
        XCTAssertNil(HexColor.normalize("#ZZZZZZ"))
        XCTAssertNil(HexColor.normalize(nil))

        XCTAssertEqual(Color(hex: "#26b5ce")?.hexString, "#26B5CE")
        XCTAssertEqual(Color(hex: "#0f8")?.hexString, "#00FF88")
        XCTAssertNil(Color(hex: "not-a-color"))
    }

    func testAccentPrecedenceAndLinearSyncToggle() {
        let (themeStore, defaults, _) = tempThemeStore()

        // 1. Linear column with synced color uses Linear's color by default.
        var col = BoardColumn(name: "In Progress", role: .inProgress, linearStateID: "s-prog", colorHex: "#f2c94c")
        XCTAssertTrue(themeStore.syncLinearStatusColors)
        XCTAssertEqual(Theme.accent(for: col, store: themeStore), Color(hex: "#F2C94C"))

        // 2. Global custom role color does NOT override an active Linear-synced color,
        //    but DOES take over when Linear sync is off or when Linear sent no color.
        themeStore.setCustomRoleColor("#14b8a6", for: .inProgress)
        XCTAssertEqual(Theme.accent(for: col, store: themeStore), Color(hex: "#F2C94C"))

        themeStore.syncLinearStatusColors = false
        XCTAssertEqual(Theme.accent(for: col, store: themeStore), Color(hex: "#14B8A6"))

        // Persists across ThemeStore instances.
        let reloaded = ThemeStore(defaults: defaults, readInitial: false)
        XCTAssertFalse(reloaded.syncLinearStatusColors)
        XCTAssertEqual(reloaded.customRoleColorHex(for: .inProgress), "#14B8A6")

        themeStore.syncLinearStatusColors = true
        var noLinearColor = BoardColumn(name: "In Progress", role: .inProgress, linearStateID: "s-prog", colorHex: nil)
        XCTAssertEqual(Theme.accent(for: noLinearColor, store: themeStore), Color(hex: "#14B8A6"))

        // 3. Per-column custom color beats both Linear color and global role color.
        col.customColorHex = "#eb5757"
        XCTAssertEqual(Theme.accent(for: col, store: themeStore), Color(hex: "#EB5757"))
        XCTAssertEqual(Theme.defaultAccent(for: col, store: themeStore), Color(hex: "#F2C94C"))

        // 4. Clearing custom role colors falls back to theme default.
        noLinearColor.customColorHex = nil
        themeStore.resetCustomRoleColors()
        XCTAssertFalse(themeStore.hasCustomRoleColors)
        XCTAssertEqual(Theme.accent(for: noLinearColor, store: themeStore),
                       Theme.defaultRoleColor(.inProgress, palette: themeStore.palette))
    }

    func testLegacyPersonalBoardColorHexDoesNotOverrideRoleColor() {
        let (themeStore, _, _) = tempThemeStore()
        // Older store.json personal boards saved legacy unused hex strings with linearStateID == nil.
        let legacyPersonal = BoardColumn(name: "Doing", role: .inProgress, linearStateID: nil, colorHex: "#F2C94C")
        XCTAssertNil(legacyPersonal.syncedColorHex)
        XCTAssertEqual(Theme.accent(for: legacyPersonal, store: themeStore),
                       Theme.defaultRoleColor(.inProgress, palette: themeStore.palette))

        // Explicitly customizing a personal column DOES apply.
        var customized = legacyPersonal
        customized.customColorHex = "#22C55E"
        XCTAssertEqual(Theme.accent(for: customized, store: themeStore), Color(hex: "#22C55E"))
    }

    func testReconcileColumnsSyncsLinearColorAndPreservesCustomColor() {
        let store = tempStore()
        let sync = LinearSync(store: store)
        let board = store.addBoard(Board(name: "Eng", columns: [],
                                         linear: LinearLink(teamID: "t1", teamKey: "ENG", teamName: "Engineering")))
        let initialStates = [
            LinearState(id: "s-todo", name: "Todo", type: "unstarted", position: 1, color: "#e2e2e2"),
            LinearState(id: "s-prog", name: "In Progress", type: "started", position: 2, color: "#f2c94c"),
        ]
        sync.reconcileColumns(boardID: board.id, states: initialStates)

        let todoID = store.board(board.id)!.columns[0].id
        let progID = store.board(board.id)!.columns[1].id
        XCTAssertEqual(store.board(board.id)!.columns[0].colorHex, "#E2E2E2")
        XCTAssertEqual(store.board(board.id)!.columns[1].colorHex, "#F2C94C")

        // Customize In Progress locally; must not trigger a Linear push.
        var triggeredSync = false
        store.onLocalLinearChange = { triggeredSync = true }
        store.setColumnColor(progID, boardID: board.id, hex: "#a855f7")
        XCTAssertFalse(triggeredSync)
        XCTAssertEqual(store.board(board.id)!.columns[1].customColorHex, "#A855F7")

        // Next sync updates Linear's colorHex for both states, leaves customColorHex intact,
        // and keeps last known colorHex when Linear sends nil/empty.
        let updatedStates = [
            LinearState(id: "s-todo", name: "Todo", type: "unstarted", position: 1, color: nil),
            LinearState(id: "s-prog", name: "In Progress", type: "started", position: 2, color: "#26b5ce"),
        ]
        sync.reconcileColumns(boardID: board.id, states: updatedStates)

        let cols = store.board(board.id)!.columns
        XCTAssertEqual(cols.first { $0.id == todoID }?.colorHex, "#E2E2E2")
        XCTAssertEqual(cols.first { $0.id == progID }?.colorHex, "#26B5CE")
        XCTAssertEqual(cols.first { $0.id == progID }?.customColorHex, "#A855F7")

        // Resetting custom color immediately reveals the latest synced Linear color.
        store.setColumnColor(progID, boardID: board.id, hex: nil)
        let resetCol = store.board(board.id)!.columns.first { $0.id == progID }!
        XCTAssertNil(resetCol.customColorHex)
        XCTAssertEqual(resetCol.syncedColorHex, "#26B5CE")
    }

    func testDueTodayColumnsUseLinearColorsWhenAvailable() {
        let (themeStore, _, _) = tempThemeStore()
        let teamA = [
            LinearState(id: "a1", name: "In Progress", type: "started", position: 1, color: nil),
            LinearState(id: "a2", name: "Done", type: "completed", position: 2, color: "#5e6ad2"),
        ]
        let teamB = [
            LinearState(id: "b1", name: "In Progress", type: "started", position: 1, color: "#f2c94c"),
        ]
        let cols = DueToday.columns(from: [teamA, teamB])
        XCTAssertEqual(cols.count, 2)
        XCTAssertEqual(cols[0].name, "In Progress")
        XCTAssertEqual(cols[0].syncedColorHex, "#F2C94C")
        XCTAssertEqual(Theme.accent(for: cols[0], store: themeStore), Color(hex: "#F2C94C"))
        XCTAssertEqual(cols[1].syncedColorHex, "#5E6AD2")
        XCTAssertEqual(Theme.accent(for: cols[1], store: themeStore), Color(hex: "#5E6AD2"))
    }

    func testOlderBoardColumnJSONDecodesCleanly() throws {
        let json = """
        {"id":"11111111-1111-1111-1111-111111111111","name":"In Progress","role":"inProgress","linearStateID":"s1","colorHex":"#f2c94c","hidden":false}
        """
        let col = try JSONDecoder().decode(BoardColumn.self, from: Data(json.utf8))
        XCTAssertNil(col.customColorHex)
        XCTAssertNil(col.colorFromLinear)
        XCTAssertEqual(col.syncedColorHex, "#F2C94C")
    }
}
