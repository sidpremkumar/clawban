import Foundation

/// Bounded prefix of cards rendered in one `ColumnView`.
///
/// Columns use a plain `VStack` rather than `LazyVStack` to avoid the macOS 26 SwiftUI
/// `AllItemsPhaseMutation` / `signalPrefetch` 100% CPU loop on tall columns. Capping the initial
/// rendered prefix keeps switching to a 70+ card board fast while allowing on-demand expansion
/// and automatic reveal of pointed or selected cards.
struct ColumnCardWindow: Equatable {
    /// Cards shown initially, and how many more each "Show N more" click reveals.
    static let step = 30

    private(set) var limit: Int

    init(limit: Int = Self.step) {
        self.limit = max(1, limit)
    }

    /// Number of cards to render from `cardIDs`, automatically expanding past `limit` when
    /// `requiredCardID` (such as a notification's `landingCardID`) sits further down the column.
    func visibleCount(in cardIDs: [UUID], including requiredCardID: UUID? = nil) -> Int {
        guard !cardIDs.isEmpty else { return 0 }
        var count = min(limit, cardIDs.count)
        if let requiredCardID,
           let index = cardIDs.firstIndex(of: requiredCardID),
           index >= count {
            count = index + 1
        }
        return count
    }

    /// The visible prefix of `cardIDs`.
    func visibleIDs(in cardIDs: [UUID], including requiredCardID: UUID? = nil) -> ArraySlice<UUID> {
        cardIDs.prefix(visibleCount(in: cardIDs, including: requiredCardID))
    }

    /// How many cards sit below the current window.
    func hiddenCount(in cardIDs: [UUID], including requiredCardID: UUID? = nil) -> Int {
        max(0, cardIDs.count - visibleCount(in: cardIDs, including: requiredCardID))
    }

    /// How many cards the next "Show N more" action reveals (0 when nothing is hidden).
    func nextBatchCount(in cardIDs: [UUID], including requiredCardID: UUID? = nil) -> Int {
        min(Self.step, hiddenCount(in: cardIDs, including: requiredCardID))
    }

    /// Reveals the next batch of hidden cards.
    mutating func showMore(in cardIDs: [UUID], including requiredCardID: UUID? = nil) {
        let current = visibleCount(in: cardIDs, including: requiredCardID)
        limit = max(limit, min(cardIDs.count, max(limit, current) + Self.step))
    }

    /// Reveals every card currently in `cardIDs`.
    mutating func showAll(in cardIDs: [UUID]) {
        limit = max(limit, cardIDs.count)
    }

    /// Persistently expands `limit` so `cardID` stays visible even after it is no longer pointed at.
    /// Returns `true` if `limit` grew.
    @discardableResult
    mutating func reveal(_ cardID: UUID, in cardIDs: [UUID]) -> Bool {
        guard let index = cardIDs.firstIndex(of: cardID), index >= limit else { return false }
        limit = index + 1
        return true
    }

    /// The visible card that a `DropGap` should appear directly above, or `nil` when no gap
    /// belongs before a visible card (either the column isn't targeted or the gap sits at the end).
    static func gapBeforeCardID(visibleCardIDs: ArraySlice<UUID>, draggedCardID: UUID?, targetIndex: Int?) -> UUID? {
        guard let targetIndex, targetIndex >= 0 else { return nil }
        var otherIndex = 0
        for id in visibleCardIDs where id != draggedCardID {
            if otherIndex == targetIndex { return id }
            otherIndex += 1
        }
        return nil
    }

    /// Whether the `DropGap` belongs after the last visible card (at the bottom of the visible window).
    static func showsTrailingDropGap(visibleCardIDs: ArraySlice<UUID>, draggedCardID: UUID?, targetIndex: Int?) -> Bool {
        guard let targetIndex, targetIndex >= 0 else { return false }
        let otherCount = visibleCardIDs.reduce(into: 0) { count, id in
            if id != draggedCardID { count += 1 }
        }
        return targetIndex >= otherCount
    }
}

/// Bounded tail of `Board.mateMessages` rendered in `MateMessageBoard` (newest at the bottom).
struct MateMessageWindow: Equatable {
    static let step = 80

    private(set) var limit: Int

    init(limit: Int = Self.step) {
        self.limit = max(1, limit)
    }

    /// Index of the first rendered message (also the count of hidden earlier messages).
    func start(in messages: [MateMessage]) -> Int {
        max(0, messages.count - limit)
    }

    /// Reveals the next batch of earlier messages. Returns the ID of the previously-first visible
    /// message so the scroll view can keep the reader's place, or `nil` if nothing was hidden.
    mutating func showEarlier(in messages: [MateMessage]) -> UUID? {
        let first = start(in: messages)
        guard first > 0 else { return nil }
        let earlier = max(0, first - Self.step)
        limit = messages.count - earlier
        return messages[first].id
    }
}
