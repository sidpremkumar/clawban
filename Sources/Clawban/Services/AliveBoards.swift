import Foundation

/// Which boards keep a built canvas, so switching back is a show/hide instead of a rebuild.
/// `ids` keeps a stable slot order (views never reshuffle); `recent` is the visit order, newest first.
struct AliveBoards: Equatable {
    static let defaultCapacity = 4

    private(set) var ids: [UUID] = []
    private var recent: [UUID] = []
    var capacity = AliveBoards.defaultCapacity

    /// Marks `id` as the selected board, evicting the least recently visited ones past `capacity`.
    mutating func visit(_ id: UUID) {
        if !ids.contains(id) { ids.append(id) }
        recent.removeAll { $0 == id }
        recent.insert(id, at: 0)
        while ids.count > max(1, capacity), let oldest = recent.last {
            recent.removeLast()
            ids.removeAll { $0 == oldest }
        }
    }

    /// Drops boards that no longer exist.
    mutating func prune(keeping existing: Set<UUID>) {
        ids.removeAll { !existing.contains($0) }
        recent.removeAll { !existing.contains($0) }
    }

    /// What to render now: the alive boards, plus the selected one if it isn't recorded yet.
    func rendered(selected: UUID?) -> [UUID] {
        guard let selected, !ids.contains(selected) else { return ids }
        return ids + [selected]
    }
}

/// The search text and "Show Done" toggle, tagged with the board they were set on. Anything read for
/// another board is the default, so switching boards resets them without a second render pass.
struct BoardFilter: Equatable {
    var boardID: UUID?
    var search = ""
    var showDone = true

    func resolved(for id: UUID) -> BoardFilter {
        boardID == id ? self : BoardFilter(boardID: id)
    }
}
