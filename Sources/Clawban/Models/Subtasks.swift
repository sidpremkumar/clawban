import Foundation

/// Where a card's subtasks stand, from the columns they are in. Canceled subtasks are left out of every count.
struct SubtaskRollup: Equatable {
    /// Subtasks that aren't canceled.
    var total = 0
    var done = 0
    /// In an In Progress or In Review column.
    var inProgress = 0
    var canceled = 0

    var isComplete: Bool { total > 0 && done == total }
    var isStarted: Bool { done > 0 || inProgress > 0 }
    var fraction: Double { total == 0 ? 0 : Double(done) / Double(total) }

    /// "3 subtasks · 1 done"; "3 subtasks · all done" when they all are.
    var summary: String {
        let noun = total == 1 ? "1 subtask" : "\(total) subtasks"
        if total == 0 { return canceled == 0 ? "no subtasks" : "\(canceled) canceled" }
        if isComplete { return noun + " · all done" }
        return noun + " · \(done) done"
    }

    /// The column role the parent's state should be in when it follows its subtasks: Done when all are done, In
    /// Progress once any is started, else nil (no opinion).
    var impliedRole: ColumnRole? {
        if isComplete { return .done }
        return isStarted ? .inProgress : nil
    }
}

/// How one card sits in a board's parent/subtask tree. Only cards with a parent or subtasks have one.
struct CardRelations: Equatable {
    /// The card's parent: on the board (`cardID`) or known only by its Linear identifier.
    struct Parent: Equatable {
        var cardID: UUID?
        var identifier: String?
        var title: String?

        /// What to call it: its identifier, else its title.
        var label: String { identifier ?? title ?? "parent" }
    }

    var parent: Parent?
    /// The subtasks on the board, in column order then card order.
    var children: [UUID] = []
    var rollup = SubtaskRollup()

    var hasChildren: Bool { !children.isEmpty }
}

enum Subtasks {
    /// The relationships among `cards` (any boards; only `board`'s are used), resolved in one pass: a card's parent is
    /// the card `parentCardID` names, else the one on the board whose Linear identifier is `parentIdentifier`. A parent
    /// that isn't on the board still shows through its identifier. A card is never its own parent.
    static func relations(cards: [Card], board: Board, preFiltered: Bool = false) -> [UUID: CardRelations] {
        let onBoard = preFiltered ? cards : cards.filter { $0.boardID == board.id && !$0.pendingArchive }
        var byID: [UUID: Card] = [:]
        var byIdentifier: [String: Card] = [:]
        for c in onBoard {
            byID[c.id] = c
            if let id = c.linearIssue?.identifier { byIdentifier[id.uppercased()] = c }
        }
        let roles = Dictionary(board.columns.map { ($0.id, $0.role) }, uniquingKeysWith: { a, _ in a })
        let order = Dictionary(board.columns.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { a, _ in a })

        var out: [UUID: CardRelations] = [:]
        var childrenOf: [UUID: [Card]] = [:]
        for c in onBoard {
            let parentCard = c.parentCardID.flatMap { byID[$0] } ?? c.parentIdentifier.flatMap { byIdentifier[$0.uppercased()] }
            if let parentCard, parentCard.id != c.id {
                out[c.id, default: CardRelations()].parent = .init(
                    cardID: parentCard.id, identifier: parentCard.linearIssue?.identifier, title: parentCard.title)
                childrenOf[parentCard.id, default: []].append(c)
            } else if let identifier = c.parentIdentifier, identifier.caseInsensitiveCompare(c.linearIssue?.identifier ?? "") != .orderedSame {
                out[c.id, default: CardRelations()].parent = .init(cardID: nil, identifier: identifier, title: nil)
            }
        }
        for (parentID, kids) in childrenOf {
            var rollup = SubtaskRollup()
            for k in kids {
                switch roles[k.columnID] {
                case .canceled?: rollup.canceled += 1
                case .done?: rollup.total += 1; rollup.done += 1
                case .inProgress?, .review?: rollup.total += 1; rollup.inProgress += 1
                default: rollup.total += 1
                }
            }
            let sorted = kids.sorted {
                let a = order[$0.columnID] ?? 0, b = order[$1.columnID] ?? 0
                return a != b ? a < b : $0.sortOrder < $1.sortOrder
            }
            out[parentID, default: CardRelations()].children = sorted.map(\.id)
            out[parentID]?.rollup = rollup
        }
        return out
    }

    /// Whether making `parent` the parent of `child` would loop (a card under its own descendant).
    static func wouldLoop(child: UUID, parent: UUID, relations: [UUID: CardRelations]) -> Bool {
        var seen = Set<UUID>()
        var cursor: UUID? = parent
        while let id = cursor, seen.insert(id).inserted {
            if id == child { return true }
            cursor = relations[id]?.parent?.cardID
        }
        return false
    }
}
