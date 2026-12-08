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

    /// LazyVStack keeps some scrolled-off rows hidden in the tree; they must read as "no frame", like before.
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
