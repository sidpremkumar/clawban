import AppKit
import SwiftUI
import XCTest
@testable import Clawban

final class ColumnCardWindowTests: XCTestCase {
    private func ids(_ count: Int) -> [UUID] { (0..<count).map { _ in UUID() } }

    func testShortColumnShowsAllCards() {
        let window = ColumnCardWindow()
        let empty: [UUID] = []
        XCTAssertEqual(window.visibleCount(in: empty), 0)
        XCTAssertEqual(window.hiddenCount(in: empty), 0)
        XCTAssertEqual(window.nextBatchCount(in: empty), 0)

        let short = ids(ColumnCardWindow.step)
        XCTAssertEqual(window.visibleCount(in: short), ColumnCardWindow.step)
        XCTAssertEqual(window.hiddenCount(in: short), 0)
        XCTAssertEqual(window.nextBatchCount(in: short), 0)
    }

    func testTallColumnCapsAndExpandsInBatchesOrAllAtOnce() {
        var window = ColumnCardWindow()
        let cards = ids(65)

        XCTAssertEqual(window.visibleCount(in: cards), 30)
        XCTAssertEqual(window.hiddenCount(in: cards), 35)
        XCTAssertEqual(window.nextBatchCount(in: cards), 30)

        window.showMore(in: cards)
        XCTAssertEqual(window.visibleCount(in: cards), 60)
        XCTAssertEqual(window.hiddenCount(in: cards), 5)
        XCTAssertEqual(window.nextBatchCount(in: cards), 5)

        window.showMore(in: cards)
        XCTAssertEqual(window.visibleCount(in: cards), 65)
        XCTAssertEqual(window.hiddenCount(in: cards), 0)
        XCTAssertEqual(window.nextBatchCount(in: cards), 0)

        var allWindow = ColumnCardWindow()
        allWindow.showAll(in: cards)
        XCTAssertEqual(allWindow.visibleCount(in: cards), 65)
        XCTAssertEqual(allWindow.hiddenCount(in: cards), 0)
    }

    func testShowMoreDoesNotShrinkLimitOnShortColumn() {
        var window = ColumnCardWindow()
        let short = ids(10)
        window.showMore(in: short)
        XCTAssertEqual(window.limit, ColumnCardWindow.step)
    }

    func testLandingCardBeyondCapExpandsImmediatelyAndPersistentlyOnReveal() {
        var window = ColumnCardWindow()
        let cards = ids(70)
        let early = cards[5]
        let deep = cards[54]
        let unrelated = UUID()

        // Card already inside initial cap or outside column does not expand.
        XCTAssertEqual(window.visibleCount(in: cards, including: early), 30)
        XCTAssertEqual(window.visibleCount(in: cards, including: unrelated), 30)
        XCTAssertFalse(window.reveal(early, in: cards))
        XCTAssertFalse(window.reveal(unrelated, in: cards))

        // Synchronously visible on the very first body evaluation when pointed past the cap.
        XCTAssertEqual(window.visibleCount(in: cards, including: deep), 55)
        XCTAssertTrue(window.visibleIDs(in: cards, including: deep).contains(deep))
        XCTAssertEqual(window.hiddenCount(in: cards, including: deep), 15)

        // Persisting the reveal keeps the card visible even once `requiredCardID` is cleared.
        XCTAssertTrue(window.reveal(deep, in: cards))
        XCTAssertEqual(window.visibleCount(in: cards), 55)
        XCTAssertFalse(window.reveal(deep, in: cards), "revealing an already-visible card is a no-op")
    }

    func testDropGapPlacementOnCappedAndSameColumnDrags() {
        let cards = ids(65)
        let visible = cards.prefix(30)
        let foreignDrag = UUID()

        // Untargeted column never shows a gap.
        XCTAssertNil(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: nil))
        XCTAssertFalse(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: nil))

        // Dragging a card from another column into a capped column.
        XCTAssertEqual(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: 0), cards[0])
        XCTAssertEqual(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: 15), cards[15])
        XCTAssertEqual(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: 29), cards[29])
        XCTAssertFalse(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: 29))
        // Target 30 (dropped below the last visible card) opens the trailing gap above "Show N more".
        XCTAssertNil(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: 30))
        XCTAssertTrue(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: visible, draggedCardID: foreignDrag, targetIndex: 30))

        // Dragging card[5] within the same capped column (29 other visible cards: 0...4, 6...29).
        let localDrag = cards[5]
        XCTAssertEqual(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: localDrag, targetIndex: 4), cards[4])
        XCTAssertEqual(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: localDrag, targetIndex: 5), cards[6])
        XCTAssertEqual(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: localDrag, targetIndex: 28), cards[29])
        XCTAssertFalse(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: visible, draggedCardID: localDrag, targetIndex: 28))
        XCTAssertNil(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visible, draggedCardID: localDrag, targetIndex: 29))
        XCTAssertTrue(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: visible, draggedCardID: localDrag, targetIndex: 29))

        // Empty column always uses trailing gap at target 0.
        let empty = ArraySlice<UUID>()
        XCTAssertNil(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: empty, draggedCardID: foreignDrag, targetIndex: 0))
        XCTAssertTrue(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: empty, draggedCardID: foreignDrag, targetIndex: 0))
    }

    func testMateMessageWindowShowsTailAndRevealsEarlier() {
        var window = MateMessageWindow()
        let messages = (0..<200).map { i in
            MateMessage(from: "mate", to: "board", text: "Message \(i)")
        }

        XCTAssertEqual(window.start(in: Array(messages.prefix(50))), 0)
        XCTAssertEqual(window.start(in: messages), 120)

        let firstAnchor = window.showEarlier(in: messages)
        XCTAssertEqual(firstAnchor, messages[120].id)
        XCTAssertEqual(window.start(in: messages), 40)

        let secondAnchor = window.showEarlier(in: messages)
        XCTAssertEqual(secondAnchor, messages[40].id)
        XCTAssertEqual(window.start(in: messages), 0)

        XCTAssertNil(window.showEarlier(in: messages))
    }

    /// Regression guard: `LazyVStack` on macOS 26 triggers an infinite `AllItemsPhaseMutation` /
    /// `signalPrefetch` layout loop that pegs the main thread at 100% CPU (first seen in MatePanel
    /// PR #34, then in BoardView.ColumnView.expanded). Use a plain `VStack` (windowed if long) instead.
    func testNoLazyVStackInAppSources() throws {
        let testFile = URL(fileURLWithPath: #filePath)
        let repoRoot = testFile
            .deletingLastPathComponent() // ClawbanTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // repo root
        let sourcesDir = repoRoot.appendingPathComponent("Sources/Clawban")
        XCTAssertTrue(FileManager.default.fileExists(atPath: sourcesDir.path),
                      "Expected Sources/Clawban at \(sourcesDir.path)")

        let enumerator = try XCTUnwrap(FileManager.default.enumerator(
            at: sourcesDir,
            includingPropertiesForKeys: [.isRegularFileKey],
            options: [.skipsHiddenFiles]
        ))

        let pattern = try NSRegularExpression(pattern: #"\bLazyVStack\b"#)
        var violations: [String] = []
        var scannedCount = 0

        for case let url as URL in enumerator where url.pathExtension == "swift" {
            scannedCount += 1
            let raw = try String(contentsOf: url, encoding: .utf8)
            let codeOnly = Self.stripSwiftComments(raw)
            let lines = codeOnly.components(separatedBy: "\n")
            for (idx, line) in lines.enumerated() {
                let range = NSRange(line.startIndex..<line.endIndex, in: line)
                if pattern.firstMatch(in: line, range: range) != nil {
                    let relative = url.path.replacingOccurrences(of: repoRoot.path + "/", with: "")
                    violations.append("\(relative):\(idx + 1): \(line.trimmingCharacters(in: .whitespaces))")
                }
            }
        }

        XCTAssertGreaterThan(scannedCount, 20, "sanity check: expected to scan Swift files under Sources/Clawban")
        XCTAssertTrue(
            violations.isEmpty,
            """
            Do not use LazyVStack under Sources/Clawban/: on macOS 26 SwiftUI hits an \
            AllItemsPhaseMutation / signalPrefetch loop that freezes the main thread at 100% CPU. \
            Use a plain VStack (with a bounded window like ColumnCardWindow / TranscriptWindow for long lists).
            Found:
            \(violations.joined(separator: "\n"))
            """
        )
    }

    /// Strips `//` line comments and nested `/* ... */` block comments while preserving line numbers.
    private static func stripSwiftComments(_ source: String) -> String {
        let chars = Array(source)
        var out = String()
        out.reserveCapacity(source.count)
        var i = 0
        var blockDepth = 0
        var inLineComment = false
        var inString = false

        while i < chars.count {
            let c = chars[i]
            let next: Character? = (i + 1 < chars.count) ? chars[i + 1] : nil

            if inLineComment {
                if c == "\n" {
                    inLineComment = false
                    out.append(c)
                }
                i += 1
                continue
            }

            if blockDepth > 0 {
                if c == "/" && next == "*" {
                    blockDepth += 1
                    i += 2
                    continue
                } else if c == "*" && next == "/" {
                    blockDepth -= 1
                    i += 2
                    continue
                } else if c == "\n" {
                    out.append("\n")
                }
                i += 1
                continue
            }

            if inString {
                out.append(c)
                if c == "\\" && next != nil {
                    out.append(next!)
                    i += 2
                    continue
                }
                if c == "\"" { inString = false }
                i += 1
                continue
            }

            if c == "/" && next == "/" {
                inLineComment = true
                i += 2
                continue
            }
            if c == "/" && next == "*" {
                blockDepth = 1
                i += 2
                continue
            }
            if c == "\"" {
                inString = true
                out.append(c)
                i += 1
                continue
            }

            out.append(c)
            i += 1
        }
        return out
    }
}

/// Real `BoardCanvas` + `ColumnView` layout test on a 70-card column: verifies initial windowing,
/// no 100% CPU layout loop, and automatic window expansion when `store.spotlight` lands past the cap.
@MainActor
final class BoardColumnWindowLayoutTests: XCTestCase {
    private var dir: URL!
    private var window: NSWindow!

    override func setUpWithError() throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("board-window-\(UUID())")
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

    func testSeventyCardColumnStartsWindowedAndAutoExpandsForLandingCard() throws {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let board = store.addBoard(Board(name: "PR Review", columns: Board.projectColumns()))
        let doneColumn = try XCTUnwrap(board.columns.first { $0.role == .done })

        var cardIDs: [UUID] = []
        store.syncMutate { data in
            for i in 0..<70 {
                let card = Card(boardID: board.id, columnID: doneColumn.id, title: "Done card \(i)", sortOrder: Double(i))
                data.cards.append(card)
                cardIDs.append(card.id)
            }
        }
        let updatedBoard = try XCTUnwrap(store.board(board.id))
        let drag = BoardDragController()
        let agents = AgentMonitor(store: store)

        let canvas = BoardCanvas(
            board: updatedBoard,
            drag: drag,
            search: "",
            showDone: true,
            isActive: true,
            addRequest: .constant(nil),
            onImport: { _ in },
            onNewSession: { _ in },
            onImportSession: { _ in }
        )
        .environment(store)
        .environment(agents)
        .environment(ThemeStore.shared)

        window = NSWindow.forTest(NSRect(x: 40, y: 40, width: 1200, height: 760))
        window.contentView = NSHostingView(rootView: canvas)
        window.orderFrontRegardless()

        // Wait for initial probes to register.
        let deadline = Date().addingTimeInterval(5)
        while Date() < deadline && drag.frames.frame(card: cardIDs[0]) == nil {
            spin(0.05)
        }

        // First 30 cards are mounted; cards beyond the cap are not built yet.
        XCTAssertNotNil(drag.frames.frame(card: cardIDs[0]), "first card in windowed column should have a frame")
        XCTAssertNotNil(drag.frames.frame(card: cardIDs[ColumnCardWindow.step - 1]), "last card in initial window should have a frame")
        XCTAssertNil(drag.frames.frame(card: cardIDs[ColumnCardWindow.step]), "card right past cap should not be mounted yet")
        XCTAssertNil(drag.frames.frame(card: cardIDs[55]), "deep card should not be mounted yet")

        // Pointing at card 55 (past the initial 30 cap) must auto-expand the window before scrolling.
        store.spotlight = CardSpotlight(cardID: cardIDs[55], boardID: board.id)
        let expandDeadline = Date().addingTimeInterval(5)
        while Date() < expandDeadline && drag.frames.frame(card: cardIDs[55]) == nil {
            spin(0.05)
        }
        XCTAssertNotNil(drag.frames.frame(card: cardIDs[55]), "pointed card past initial cap must auto-expand and mount")

        // Wait past LandingScroll.settle so the task persists the reveal, then clear spotlight: card stays mounted.
        spin(0.5)
        store.spotlight = nil
        spin(0.15)
        XCTAssertNotNil(drag.frames.frame(card: cardIDs[55]), "revealed card should stay mounted after spotlight clears")

        // Mutate a card (as AgentMonitor.refresh does) and confirm main-thread CPU stays idle instead of pegging 100%.
        store.setAgent(
            CardAgent(threadID: "t-done-0", status: .completed, lastMessage: "Finished", updatedAt: .now),
            for: cardIDs[0]
        )
        spin(0.4)
        func threadCPU() -> Double {
            var t = timespec()
            clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t)
            return Double(t.tv_sec) + Double(t.tv_nsec) / 1e9
        }
        let cpuBefore = threadCPU()
        spin(0.8)
        let cpuUsed = threadCPU() - cpuBefore
        XCTAssertLessThan(cpuUsed, 0.4, "70-card column should not spin the main thread after an agent update")
    }
}
