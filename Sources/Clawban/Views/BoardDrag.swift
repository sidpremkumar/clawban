import SwiftUI

/// In-app card dragging. The system drag preview can't animate, so cards are dragged by hand:
/// the card lifts and tilts under the cursor, the other cards slide apart to open a gap where
/// it will land, and on release it springs into that gap.
@MainActor
@Observable
final class BoardDragController {
    var cardID: UUID?
    /// Top-left of the floating card, in board space.
    var origin: CGPoint = .zero
    var cardSize: CGSize = .zero
    var targetColumn: UUID?
    var targetIndex = 0
    var settling = false

    @ObservationIgnored var grabOffset: CGSize = .zero
    @ObservationIgnored var startFrame: CGRect = .zero
    @ObservationIgnored var cardFrames: [UUID: CGRect] = [:]
    @ObservationIgnored var columnFrames: [UUID: CGRect] = [:]
    @ObservationIgnored var placeholderFrame: CGRect?

    var isDragging: Bool { cardID != nil }
    static let spacing: CGFloat = 8
    static let columnSpacing: CGFloat = 10
    static let space = "board"

    // Column drag (by the header). Never active together with a card drag.
    var columnID: UUID?
    /// Left edge of the floating column, in board space.
    var columnX: CGFloat = 0
    /// Where the dragged column sits among the other shown columns.
    var columnTarget = 0
    var columnSettling = false

    @ObservationIgnored var columnStart: CGRect = .zero
    @ObservationIgnored private var columnSource = 0
    @ObservationIgnored private var columnGrabX: CGFloat = 0
    @ObservationIgnored private var shownColumns: [UUID] = []
    @ObservationIgnored private var columnLocation: CGPoint = .zero
    @ObservationIgnored private var columnGestureStart: CGPoint?
    @ObservationIgnored private var columnCancelled = false
    @ObservationIgnored private var scrollStartX: CGFloat = 0
    @ObservationIgnored private var autoScroll: Timer?
    @ObservationIgnored private var keyMonitor: Any?
    @ObservationIgnored private var cursorPushed = false
    /// The board's horizontal scroll view, for edge auto-scroll.
    @ObservationIgnored weak var scrollView: NSScrollView?

    var isDraggingColumn: Bool { columnID != nil }
    var isDraggingAnything: Bool { cardID != nil || columnID != nil }

    /// Called with the ordered cards each column shows (search applied).
    func begin(card: Card, sourceIndex: Int, location: CGPoint) {
        guard columnID == nil, let frame = cardFrames[card.id] else { return }
        startFrame = frame
        grabOffset = CGSize(width: location.x - frame.minX, height: location.y - frame.minY)
        cardSize = frame.size
        origin = frame.origin
        settling = false
        withAnimation(Theme.springy) {
            cardID = card.id
            targetColumn = card.columnID
            targetIndex = sourceIndex
        }
    }

    func move(to location: CGPoint, visibleCards: (UUID) -> [Card]) {
        guard let id = cardID, !settling else { return }
        origin = CGPoint(x: location.x - grabOffset.width, y: location.y - grabOffset.height)
        let center = CGPoint(x: origin.x + cardSize.width / 2, y: origin.y + cardSize.height / 2)

        // Column under the card's center, or the nearest one within reach.
        let column = columnFrames
            .map { (id: $0.key, frame: $0.value, dist: abs($0.value.midX - center.x) - $0.value.width / 2) }
            .filter { $0.dist < 120 }
            .min { $0.dist < $1.dist }?.id

        var index = 0
        if let column {
            let list = visibleCards(column).filter { $0.id != id }
            let gap = cardSize.height + Self.spacing
            for (i, c) in list.enumerated() {
                guard var f = cardFrames[c.id] else { continue }
                // Measure against the layout without the current gap, so the gap doesn't flicker.
                if column == targetColumn && i >= targetIndex { f.origin.y -= gap }
                if center.y > f.midY { index = i + 1 }
            }
        }
        if column != targetColumn || index != targetIndex {
            withAnimation(Theme.springy) {
                targetColumn = column
                targetIndex = index
            }
        }
    }

    /// Springs the card into its gap (or back home), then commits.
    func end(commit: @escaping (UUID, UUID, Int) -> Void) {
        guard let id = cardID else { return }
        let landing = targetColumn != nil ? (placeholderFrame ?? startFrame) : startFrame
        withAnimation(.spring(response: 0.26, dampingFraction: 0.82)) {
            settling = true
            origin = landing.origin
        }
        let column = targetColumn, index = targetIndex
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
            guard let self else { return }
            var t = Transaction(animation: nil)
            t.disablesAnimations = true
            withTransaction(t) {
                if let column { commit(id, column, index) }
                self.cardID = nil
                self.targetColumn = nil
                self.settling = false
                self.placeholderFrame = nil
            }
        }
    }
}

// MARK: Column drag

extension BoardDragController {
    /// Drag-gesture change on a column header. `shown` is the on-screen column order.
    func columnDragChanged(_ id: UUID, shown: [UUID], start: CGPoint, location: CGPoint) {
        if columnGestureStart != start {  // A new gesture: forget an Escape from the last one.
            columnGestureStart = start
            columnCancelled = false
        }
        guard !columnCancelled, cardID == nil else { return }
        if columnID == nil {
            guard let frame = columnFrames[id], let source = shown.firstIndex(of: id) else { return }
            columnStart = frame
            columnGrabX = start.x - frame.minX
            columnX = frame.minX
            columnSource = source
            shownColumns = shown
            scrollStartX = scrollView?.contentView.bounds.minX ?? 0
            columnSettling = false
            columnTarget = source
            withAnimation(Theme.springy) { columnID = id }
            NSCursor.closedHand.push()
            cursorPushed = true
            keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard event.keyCode == 53 else { return event }  // Escape
                MainActor.assumeIsolated { self?.cancelColumnDrag() }
                return nil
            }
        }
        guard columnID == id else { return }
        columnLocation = location
        retargetColumn()
        updateAutoScroll()
    }

    /// Drag-gesture end on a column header. `commit` gets the column and its new index among the shown ones.
    func columnDragEnded(commit: @escaping (UUID, Int) -> Void) {
        columnGestureStart = nil
        if columnCancelled { columnCancelled = false; return }
        if isOutsideBoard(columnLocation) { columnTarget = columnSource }
        settleColumn(commit: commit)
    }

    private func cancelColumnDrag() {
        guard columnID != nil, !columnSettling else { return }
        columnCancelled = true
        withAnimation(Theme.springy) { columnTarget = columnSource }
        settleColumn(commit: { _, _ in })
    }

    private func retargetColumn() {
        guard let id = columnID, !columnSettling else { return }
        columnX = columnLocation.x - columnGrabX
        var index = columnSource
        if !isOutsideBoard(columnLocation) {
            let center = columnX + columnStart.width / 2
            let gap = columnStart.width + Self.columnSpacing
            index = 0
            for (i, c) in shownColumns.filter({ $0 != id }).enumerated() {
                guard var f = columnFrames[c] else { continue }
                // Measure against the layout without the gap, so the gap doesn't flicker.
                if i >= columnTarget { f.origin.x -= gap }
                if center > f.midX { index = i + 1 }
            }
        }
        if index != columnTarget {
            withAnimation(Theme.springy) { columnTarget = index }
        }
    }

    /// Springs the column into its gap (or back home), then commits.
    private func settleColumn(commit: @escaping (UUID, Int) -> Void) {
        guard let id = columnID else { return }
        stopColumnTracking()
        let index = columnTarget
        let scrolled = (scrollView?.contentView.bounds.minX ?? 0) - scrollStartX
        // At home the gap's frame may not be laid out yet; the start frame shifted by the scroll is exact.
        let landing = index == columnSource ? columnStart.minX - scrolled : (columnFrames[id]?.minX ?? columnStart.minX)
        withAnimation(.spring(response: 0.26, dampingFraction: 0.82)) {
            columnSettling = true
            columnX = landing
        }
        let source = columnSource
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
            guard let self else { return }
            var t = Transaction(animation: nil)
            t.disablesAnimations = true
            withTransaction(t) {
                if index != source { commit(id, index) }
                self.columnID = nil
                self.columnSettling = false
            }
        }
    }

    private func stopColumnTracking() {
        autoScroll?.invalidate()
        autoScroll = nil
        if let keyMonitor { NSEvent.removeMonitor(keyMonitor) }
        keyMonitor = nil
        if cursorPushed { NSCursor.pop(); cursorPushed = false }
    }

    private func isOutsideBoard(_ p: CGPoint) -> Bool {
        guard let sv = scrollView else { return false }
        return !CGRect(origin: .zero, size: sv.frame.size).insetBy(dx: -24, dy: -24).contains(p)
    }

    // Edge auto-scroll: within `edge` points of either side, scroll faster the closer the pointer is.
    private static let edge: CGFloat = 56

    private func autoScrollSpeed() -> CGFloat {
        guard let sv = scrollView, columnID != nil, !columnSettling, !isOutsideBoard(columnLocation) else { return 0 }
        let x = columnLocation.x, width = sv.frame.width
        if x < Self.edge { return -18 * (Self.edge - max(x, 0)) / Self.edge }
        if x > width - Self.edge { return 18 * (min(x, width) - (width - Self.edge)) / Self.edge }
        return 0
    }

    private func updateAutoScroll() {
        if autoScrollSpeed() == 0 {
            autoScroll?.invalidate()
            autoScroll = nil
        } else if autoScroll == nil {
            let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.autoScrollTick() }
            }
            RunLoop.main.add(timer, forMode: .common)
            autoScroll = timer
        }
    }

    private func autoScrollTick() {
        let speed = autoScrollSpeed()
        guard speed != 0, let sv = scrollView, let doc = sv.documentView else { updateAutoScroll(); return }
        let clip = sv.contentView
        let maxX = max(0, doc.frame.width - clip.bounds.width)
        let x = min(max(clip.bounds.minX + speed, 0), maxX)
        guard x != clip.bounds.minX else { return }
        clip.scroll(to: NSPoint(x: x, y: clip.bounds.minY))
        sv.reflectScrolledClipView(clip)
        retargetColumn()
    }
}

/// Hands the enclosing NSScrollView (SwiftUI's ScrollView on macOS) to the drag controller.
struct EnclosingScrollViewReader: NSViewRepresentable {
    var found: (NSScrollView) -> Void

    func makeNSView(context: Context) -> NSView { Probe(found: found) }
    func updateNSView(_ nsView: NSView, context: Context) {}

    final class Probe: NSView {
        let found: (NSScrollView) -> Void
        init(found: @escaping (NSScrollView) -> Void) { self.found = found; super.init(frame: .zero) }
        required init?(coder: NSCoder) { fatalError() }
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if let sv = enclosingScrollView { found(sv) }
        }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }
    }
}

/// Where the dragged column will land.
struct ColumnDropGap: View {
    var color: Color

    var body: some View {
        RoundedRectangle(cornerRadius: 10)
            .fill(color.opacity(0.06))
            .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(color.opacity(0.55), style: StrokeStyle(lineWidth: 1.2, dash: [5, 4])))
            .transition(.opacity)
    }
}

// MARK: Frame reporting

struct CardFramesKey: PreferenceKey {
    static let defaultValue: [UUID: CGRect] = [:]
    static func reduce(value: inout [UUID: CGRect], nextValue: () -> [UUID: CGRect]) {
        value.merge(nextValue()) { $1 }
    }
}

struct ColumnFramesKey: PreferenceKey {
    static let defaultValue: [UUID: CGRect] = [:]
    static func reduce(value: inout [UUID: CGRect], nextValue: () -> [UUID: CGRect]) {
        value.merge(nextValue()) { $1 }
    }
}

struct PlaceholderFrameKey: PreferenceKey {
    static let defaultValue: CGRect? = nil
    static func reduce(value: inout CGRect?, nextValue: () -> CGRect?) { value = nextValue() ?? value }
}

extension View {
    func reportFrame<K: PreferenceKey>(_ key: K.Type, _ make: @escaping (CGRect) -> K.Value) -> some View {
        background(GeometryReader { g in
            Color.clear.preference(key: key, value: make(g.frame(in: .named(BoardDragController.space))))
        })
    }
}

/// Where the dragged card will land.
struct DropGap: View {
    var height: CGFloat
    var color: Color

    var body: some View {
        RoundedRectangle(cornerRadius: 9)
            .fill(color.opacity(0.08))
            .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(color.opacity(0.55), style: StrokeStyle(lineWidth: 1.2, dash: [5, 4])))
            .frame(height: height)
            .reportFrame(PlaceholderFrameKey.self) { $0 }
            .transition(.opacity.combined(with: .scale(scale: 0.96, anchor: .top)))
    }
}
