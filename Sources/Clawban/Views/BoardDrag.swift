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
    static let space = "board"

    /// Called with the ordered cards each column shows (search applied).
    func begin(card: Card, sourceIndex: Int, location: CGPoint) {
        guard let frame = cardFrames[card.id] else { return }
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
