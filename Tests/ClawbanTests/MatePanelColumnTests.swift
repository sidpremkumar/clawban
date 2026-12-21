import AppKit
import SwiftUI
import XCTest
@testable import Clawban

/// The captain panel beside the board: the board makes room at once on open and takes it back only after the panel
/// has slid out, and the panel fills the height at the board's saved width.
@MainActor
final class MatePanelColumnTests: XCTestCase {
    private var dir: URL!
    private var window: NSWindow!

    override func setUpWithError() throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("column-\(UUID())")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        window?.orderOut(nil)
        window?.contentView = nil
        window = nil
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    private func spin(_ seconds: TimeInterval) {
        let end = Date().addingTimeInterval(seconds)
        while Date() < end { RunLoop.main.run(mode: .default, before: end) }
    }

    private func mount(_ view: some View) {
        window = NSWindow.forTest(NSRect(x: 40, y: 40, width: 1200, height: 700))
        window.contentView = NSHostingView(rootView: view.frame(width: 1200, height: 700))
        window.orderFrontRegardless()
        spin(0.6)
    }

    /// The board canvas runs in its own hosting view, nested in the window's.
    private func canvasWidth() throws -> CGFloat {
        func nested(_ v: NSView) -> [NSView] {
            v.subviews.flatMap { [$0] + nested($0) }.filter { String(describing: type(of: $0)).contains("HostingView<") }
        }
        return try XCTUnwrap(nested(try XCTUnwrap(window.contentView)).map(\.frame.width).max())
    }

    func testBoardNarrowsAfterTheSlideInAndWidensAfterTheSlideOut() throws {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let board = store.addBoard(Board(name: "Room", columns: Board.projectColumns()))
        store.selectedBoardID = board.id
        store.setMatePanelWidth(400, for: board.id)
        let agents = AgentMonitor(store: store)
        mount(BoardView(board: board, editingBoard: .constant(nil))
            .environment(store).environment(agents).environment(LinearSync(store: store)).environment(ThemeStore.shared))
        XCTAssertEqual(try canvasWidth(), 1200, accuracy: 1)

        withAnimation(Theme.springy) { store.matePanelOpen = true }
        spin(0.1)
        XCTAssertEqual(try canvasWidth(), 1200, accuracy: 1, "keeps its width while the panel slides in over it")
        spin(1)
        XCTAssertEqual(try canvasWidth(), 799, accuracy: 1, "narrows once the panel has landed, by it and its divider")
        withAnimation(Theme.springy) { store.matePanelOpen = false }
        spin(0.15)
        XCTAssertEqual(try canvasWidth(), 799, accuracy: 1, "keeps the room while the panel slides out")
        spin(1)
        XCTAssertEqual(try canvasWidth(), 1200, accuracy: 1)
    }

    func testColumnFillsTheHeightAtItsSavedWidth() {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let board = store.addBoard(Board(name: "Room", columns: Board.projectColumns()))
        store.setMatePanelWidth(400, for: board.id)
        let layout = CardPanelLayout()
        layout.safe = CGRect(x: 0, y: 0, width: 1200, height: 700)
        var size = CGSize.zero
        mount(Color.clear.overlay(alignment: .trailing) {
            MatePanelColumn(board: board, editingBoard: .constant(nil), layout: layout)
                .onGeometryChange(for: CGSize.self) { $0.size } action: { size = $0 }
        }
        .environment(store).environment(AgentMonitor(store: store)).environment(ThemeStore.shared))
        XCTAssertEqual(size.width, 401, accuracy: 1)
        XCTAssertEqual(size.height, 700, accuracy: 1)
    }

    func testMatePanelShowsStatusSublineOnlyWithMinionOrWarningTelemetry() {
        XCTAssertFalse(MatePanel.showsStatusSubline(hasMinion: false, hasObligations: false, hasContextWarning: false))
        XCTAssertTrue(MatePanel.showsStatusSubline(hasMinion: true, hasObligations: false, hasContextWarning: false))
        XCTAssertTrue(MatePanel.showsStatusSubline(hasMinion: false, hasObligations: true, hasContextWarning: false))
        XCTAssertTrue(MatePanel.showsStatusSubline(hasMinion: false, hasObligations: false, hasContextWarning: true))
        XCTAssertEqual(MatePanel.statusSublineHeight(scale: 1.0), 24, accuracy: 0.001)
        XCTAssertEqual(MatePanel.statusSublineHeight(scale: 1.5), 36, accuracy: 0.001)
    }

    func testMatePanelRetainsDraftAcrossTabAndLightDarkSwitches() {
        let themes = ThemeStore.shared
        let savedSelection = themes.selection
        let savedAppearance = themes.appearanceMode
        let savedSelectionDefault = UserDefaults.standard.object(forKey: ThemeStore.selectionDefaultsKey)
        let savedAppearanceDefault = UserDefaults.standard.object(forKey: ThemeStore.appearanceDefaultsKey)
        defer {
            themes.selection = savedSelection
            themes.appearanceMode = savedAppearance
            if let savedSelectionDefault {
                UserDefaults.standard.set(savedSelectionDefault, forKey: ThemeStore.selectionDefaultsKey)
            } else {
                UserDefaults.standard.removeObject(forKey: ThemeStore.selectionDefaultsKey)
            }
            if let savedAppearanceDefault {
                UserDefaults.standard.set(savedAppearanceDefault, forKey: ThemeStore.appearanceDefaultsKey)
            } else {
                UserDefaults.standard.removeObject(forKey: ThemeStore.appearanceDefaultsKey)
            }
        }

        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        var board = Board(name: "DraftTest", columns: Board.projectColumns())
        let threadID = "draft-tab-theme-\(UUID().uuidString)"
        board.mate = MateLink(threadID: threadID, link: nil, startedAt: .now)
        board.minion = MateLink(threadID: "minion-\(UUID().uuidString)", link: nil, startedAt: .now)
        board = store.addBoard(board)

        let chat = MateChat.forThread(threadID)
        chat.load([
            TranscriptItem(id: "m1", ordinal: 1, status: .completed, streaming: false, updatedAt: "",
                           kind: .message(isUser: false, text: "Ready to review the inbox.", images: [], fromAgent: false))
        ])
        chat.draft = "Keep this half-typed reply across tabs and themes"

        let agents = AgentMonitor(store: store)
        mount(
            MatePanel(board: board, editingBoard: .constant(nil))
                .frame(width: 420, height: 700)
                .environment(store)
                .environment(agents)
                .environment(themes)
        )

        store.updateMatePanel(for: board.id) { $0.tab = .inbox }
        spin(0.15)
        store.updateMatePanel(for: board.id) { $0.tab = .canvas }
        spin(0.15)
        themes.selection = "iris"
        themes.appearanceMode = .light
        spin(0.15)
        store.updateMatePanel(for: board.id) { $0.tab = .chat }
        spin(0.15)

        XCTAssertEqual(MateChat.forThread(threadID).draft, "Keep this half-typed reply across tabs and themes")
        XCTAssertEqual(themes.palette.appearance, .light)
    }
}
