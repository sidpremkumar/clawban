import AppKit
import XCTest
@testable import Clawban

@MainActor
final class BoardFrameRegistryTests: XCTestCase {
    private final class Flipped: NSView { override var isFlipped: Bool { true } }

    func testRectIsTopLeftInUnflippedBoard() {
        let board = NSView(frame: CGRect(x: 0, y: 0, width: 500, height: 400))
        let probe = NSView(frame: CGRect(x: 10, y: 300, width: 100, height: 50))
        board.addSubview(probe)
        XCTAssertEqual(BoardFrameRegistry.rect(of: probe, in: board), CGRect(x: 10, y: 50, width: 100, height: 50))
    }

    func testRectIsTopLeftInFlippedBoard() {
        let board = Flipped(frame: CGRect(x: 0, y: 0, width: 500, height: 400))
        let probe = NSView(frame: CGRect(x: 10, y: 50, width: 100, height: 50))
        board.addSubview(probe)
        XCTAssertEqual(BoardFrameRegistry.rect(of: probe, in: board), CGRect(x: 10, y: 50, width: 100, height: 50))
    }

    /// A card in a scrolled column: the lookup at drag time sees the scroll, with nothing reported while scrolling.
    func testFrameFollowsScrollWithoutReregistering() {
        let board = Flipped(frame: CGRect(x: 0, y: 0, width: 500, height: 400))
        let sv = NSScrollView(frame: CGRect(x: 20, y: 0, width: 200, height: 400))
        let doc = Flipped(frame: CGRect(x: 0, y: 0, width: 200, height: 2000))
        sv.documentView = doc
        board.addSubview(sv)
        let card = NSView(frame: CGRect(x: 8, y: 600, width: 184, height: 90))
        doc.addSubview(card)
        let reg = BoardFrameRegistry()
        reg.register(board, role: .board)
        let id = UUID()
        reg.register(card, role: .card(id))
        XCTAssertEqual(reg.frame(card: id), CGRect(x: 28, y: 600, width: 184, height: 90))
        sv.contentView.scroll(to: NSPoint(x: 0, y: 500))
        XCTAssertEqual(reg.frame(card: id), CGRect(x: 28, y: 100, width: 184, height: 90))
    }

    func testUnknownOrDetachedProbesHaveNoFrame() {
        let reg = BoardFrameRegistry()
        let id = UUID()
        XCTAssertNil(reg.frame(card: id))
        let board = NSView(frame: CGRect(x: 0, y: 0, width: 100, height: 100))
        reg.register(board, role: .board)
        reg.register(NSView(frame: .zero), role: .column(id))  // not in the board's tree
        XCTAssertNil(reg.frame(column: id))
        XCTAssertTrue(reg.columnFrames().isEmpty)
    }

    /// Hidden probes (e.g. inside a hidden ancestor or inactive canvas) must read as "no frame".
    func testHiddenProbesHaveNoFrame() {
        let reg = BoardFrameRegistry()
        let board = NSView(frame: CGRect(x: 0, y: 0, width: 300, height: 300))
        reg.register(board, role: .board)
        let row = NSView(frame: CGRect(x: 0, y: 0, width: 100, height: 100))
        let probe = NSView(frame: row.bounds)
        row.addSubview(probe)
        board.addSubview(row)
        let id = UUID()
        reg.register(probe, role: .card(id))
        XCTAssertNotNil(reg.frame(card: id))
        row.isHidden = true
        XCTAssertNil(reg.frame(card: id))
    }

    func testDismantlingAnOldProbeKeepsTheNewerOne() {
        let reg = BoardFrameRegistry()
        let board = NSView(frame: CGRect(x: 0, y: 0, width: 300, height: 300))
        reg.register(board, role: .board)
        let id = UUID()
        let old = NSView(frame: CGRect(x: 0, y: 0, width: 10, height: 10))
        let new = NSView(frame: CGRect(x: 50, y: 0, width: 10, height: 10))
        board.addSubview(old); board.addSubview(new)
        reg.register(old, role: .card(id))
        reg.register(new, role: .card(id))
        reg.unregister(old, role: .card(id))
        XCTAssertEqual(reg.frame(card: id)?.minX, 50)
        reg.unregister(new, role: .card(id))
        XCTAssertNil(reg.frame(card: id))
    }

    func testDragStartAndColumnTargetUseProbedFrames() {
        let drag = BoardDragController()
        let board = Flipped(frame: CGRect(x: 0, y: 0, width: 800, height: 600))
        drag.frames.register(board, role: .board)
        let colA = UUID(), colB = UUID()
        let a = NSView(frame: CGRect(x: 14, y: 12, width: 292, height: 560))
        let b = NSView(frame: CGRect(x: 316, y: 12, width: 292, height: 560))
        board.addSubview(a); board.addSubview(b)
        drag.frames.register(a, role: .column(colA))
        drag.frames.register(b, role: .column(colB))
        let card = Card(boardID: UUID(), columnID: colA, title: "Card")
        let cardView = NSView(frame: CGRect(x: 22, y: 60, width: 276, height: 100))
        board.addSubview(cardView)
        drag.frames.register(cardView, role: .card(card.id))

        drag.begin(card: card, sourceIndex: 0, location: CGPoint(x: 40, y: 70))
        XCTAssertEqual(drag.cardID, card.id)
        XCTAssertEqual(drag.origin, CGPoint(x: 22, y: 60))
        XCTAssertEqual(drag.cardSize, CGSize(width: 276, height: 100))
        XCTAssertEqual(drag.targetColumn, colA)

        // Over column B (empty), the card targets index 0 there.
        drag.move(to: CGPoint(x: 360, y: 200)) { _ in [] }
        XCTAssertEqual(drag.targetColumn, colB)
        XCTAssertEqual(drag.targetIndex, 0)
    }

    /// Dropping into a windowed column (only the first N cards have mounted probes) targets the right slot
    /// anywhere in the visible window, and dragging past the last visible card caps at the window boundary
    /// where `ColumnCardWindow.showsTrailingDropGap` opens the gap.
    func testDragIntoWindowedColumnTargetsWithinAndAtEndOfVisibleWindow() {
        let drag = BoardDragController()
        let board = Flipped(frame: CGRect(x: 0, y: 0, width: 800, height: 1200))
        drag.frames.register(board, role: .board)
        let colA = UUID(), colB = UUID()
        let a = NSView(frame: CGRect(x: 14, y: 12, width: 292, height: 1100))
        let b = NSView(frame: CGRect(x: 316, y: 12, width: 292, height: 1100))
        board.addSubview(a); board.addSubview(b)
        drag.frames.register(a, role: .column(colA))
        drag.frames.register(b, role: .column(colB))

        let boardID = UUID()
        let dragged = Card(boardID: boardID, columnID: colA, title: "Dragged")
        let draggedView = NSView(frame: CGRect(x: 22, y: 60, width: 276, height: 80))
        board.addSubview(draggedView)
        drag.frames.register(draggedView, role: .card(dragged.id))

        // 65 cards in colB, only the first 5 mounted (windowed); the remaining 60 have no probe.
        let bCards = (0..<65).map { Card(boardID: boardID, columnID: colB, title: "B-\($0)", sortOrder: Double($0)) }
        var cardViews: [NSView] = []
        for i in 0..<5 {
            let v = NSView(frame: CGRect(x: 324, y: CGFloat(60 + i * 90), width: 276, height: 80))
            board.addSubview(v)
            drag.frames.register(v, role: .card(bCards[i].id))
            cardViews.append(v)
        }
        let visibleSlice = bCards.map(\.id).prefix(5)

        drag.begin(card: dragged, sourceIndex: 0, location: CGPoint(x: 40, y: 80))

        // Above first card -> index 0 (before B-0).
        drag.move(to: CGPoint(x: 360, y: 40)) { col in col == colB ? bCards : [dragged] }
        XCTAssertEqual(drag.targetColumn, colB)
        XCTAssertEqual(drag.targetIndex, 0)
        XCTAssertEqual(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visibleSlice, draggedCardID: dragged.id, targetIndex: drag.targetIndex), bCards[0].id)
        XCTAssertFalse(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: visibleSlice, draggedCardID: dragged.id, targetIndex: drag.targetIndex))

        // Below last visible card (y = 60 + 4*90 + 80 = 500) -> index 5 (trailing gap above "Show more").
        drag.move(to: CGPoint(x: 360, y: 560)) { col in col == colB ? bCards : [dragged] }
        XCTAssertEqual(drag.targetColumn, colB)
        XCTAssertEqual(drag.targetIndex, 5)
        XCTAssertNil(ColumnCardWindow.gapBeforeCardID(visibleCardIDs: visibleSlice, draggedCardID: dragged.id, targetIndex: drag.targetIndex))
        XCTAssertTrue(ColumnCardWindow.showsTrailingDropGap(visibleCardIDs: visibleSlice, draggedCardID: dragged.id, targetIndex: drag.targetIndex))
        _ = cardViews
    }

    func testDragDoesNotStartWithoutAFrame() {
        let drag = BoardDragController()
        let card = Card(boardID: UUID(), columnID: UUID(), title: "Card")
        drag.begin(card: card, sourceIndex: 0, location: .zero)
        XCTAssertNil(drag.cardID)
    }

    /// A card that moves columns has its old and new probe registered together, in either order, and the old one
    /// is removed last: the new one must still be found (this made moved cards undraggable).
    func testMovedCardKeepsItsNewProbeWhenTheOldOneIsRemoved() {
        let reg = BoardFrameRegistry()
        let board = NSView(frame: CGRect(x: 0, y: 0, width: 500, height: 400))
        reg.register(board, role: .board)
        let id = UUID()
        let old = NSView(frame: CGRect(x: 10, y: 10, width: 100, height: 50))
        let new = NSView(frame: CGRect(x: 200, y: 10, width: 100, height: 50))
        board.addSubview(old)
        board.addSubview(new)
        reg.register(old, role: .card(id))
        reg.register(new, role: .card(id))
        reg.register(old, role: .card(id))   // the old row refreshed after the new one registered
        reg.unregister(old, role: .card(id))
        old.removeFromSuperview()
        XCTAssertEqual(reg.frame(card: id)?.minX, 200)
        reg.unregister(new, role: .card(id))
        XCTAssertNil(reg.frame(card: id))
    }
}
