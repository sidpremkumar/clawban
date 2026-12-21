import Foundation
import Observation

/// A change token. A view's body calls `track()`; the store `bump()`s it when what it stands for changed.
/// Small and separate so a view depends on exactly the pieces of the store it reads.
@Observable
final class StoreSignal {
    private var version = 0
    func track() { _ = version }
    func bump() { version &+= 1 }
}

/// Per-board captain panel change tokens so resizing, tab switching, or opening/closing one board's panel never
/// invalidates cards or unrelated views on this or other boards.
final class MatePanelSignals {
    let state = StoreSignal()
    let width = StoreSignal()
    let isOpen = StoreSignal()
    /// `fullView` alone, and the mission filter alone: what the board view and its canvases read.
    let fullView = StoreSignal()
    let filter = StoreSignal()
}

/// What the board chrome (sidebar row, next bar, toolbar, mission tabs) needs from a board's cards. Every field is
/// assigned only when its value changed, so a card's agent updating re-evaluates only the views whose summary value moved.
@Observable
final class BoardSummary {
    struct PRRef: Equatable {
        let cardID: UUID
        let ref: PullRequestRef
    }

    struct MissionProgress: Equatable {
        var done: Int
        var total: Int
    }

    /// Plain values of the summary: what `BoardSummary.apply` compares field by field.
    struct Values: Equatable {
        var openCount = 0
        var cardIDs: Set<UUID> = []
        var needingUserIDs: [UUID] = []
        var activeIDs: Set<UUID> = []
        var hasAgentOrT3 = false
        var firstLinearURL: String?
        var prRefs: [PRRef] = []
        var relations: [UUID: CardRelations] = [:]
        var missionProgress: [UUID: MissionProgress] = [:]

        /// `cards` are the board's cards that aren't pending archive, in store order.
        init(board: Board, cards: [Card]) {
            var closed = Set<UUID>()
            var done = Set<UUID>()
            for col in board.columns {
                if col.role == .done {
                    closed.insert(col.id)
                    done.insert(col.id)
                } else if col.role == .canceled {
                    closed.insert(col.id)
                }
            }

            cardIDs.reserveCapacity(cards.count)
            var failed: [UUID] = []
            var input: [UUID] = []
            var turn: [UUID] = []
            var hasSubtasks = false

            for c in cards {
                cardIDs.insert(c.id)
                let isClosed = closed.contains(c.columnID)
                if !isClosed { openCount += 1 }
                if firstLinearURL == nil, let url = c.linear?.url { firstLinearURL = url }
                if !hasSubtasks, c.parentIdentifier != nil || c.parentCardID != nil { hasSubtasks = true }

                if let mid = c.missionID {
                    var prog = missionProgress[mid] ?? MissionProgress(done: 0, total: 0)
                    prog.total += 1
                    if done.contains(c.columnID) { prog.done += 1 }
                    missionProgress[mid] = prog
                }

                if let agent = c.agent {
                    hasAgentOrT3 = true
                    if agent.status.isActive { activeIDs.insert(c.id) }
                    if !agent.pullRequests.isEmpty {
                        for ref in agent.pullRequests {
                            prRefs.append(PRRef(cardID: c.id, ref: ref))
                        }
                    }
                    let openBoardCard = c.boardID == board.id && !isClosed
                    let isFailed = openBoardCard && (agent.hasFailed || agent.isLoopPaused)
                    if isFailed {
                        failed.append(c.id)
                    } else if agent.needsInput {
                        input.append(c.id)
                    }
                    if !isFailed && openBoardCard && agent.finishedAwaitingUser && !Nudger.mateHasIt(c, on: board, now: .now) {
                        turn.append(c.id)
                    }
                } else if !hasAgentOrT3 && (c.t3 != nil || c.rex != nil) {
                    hasAgentOrT3 = true
                }
            }

            if !failed.isEmpty || !input.isEmpty || !turn.isEmpty {
                needingUserIDs.reserveCapacity(failed.count + input.count + turn.count)
                needingUserIDs.append(contentsOf: failed)
                needingUserIDs.append(contentsOf: input)
                needingUserIDs.append(contentsOf: turn)
            }

            // Most boards have no subtasks: skip the lookup tables then.
            if hasSubtasks {
                relations = Subtasks.relations(cards: cards, board: board, preFiltered: true)
            }
        }
    }

    /// Cards not in a Done/Canceled column.
    private(set) var openCount: Int
    /// Cards on the board (not pending archive).
    private(set) var cardIDs: Set<UUID>
    /// Cards waiting on the user, failed first, then needing input, then "your turn" (`Board.cardsNeedingUser`).
    private(set) var needingUserIDs: [UUID]
    /// Cards whose agent is running (`AgentStatus.isActive`).
    private(set) var activeIDs: Set<UUID>
    /// Some card has an agent or its own T3 project (the toolbar's PR button).
    private(set) var hasAgentOrT3: Bool
    /// The first card's Linear issue URL (the toolbar's "Open in Linear").
    private(set) var firstLinearURL: String?
    /// Every PR of the board's agents, by card.
    private(set) var prRefs: [PRRef]
    /// Parent and subtask links of the board's cards, by card id (only cards that have either).
    private(set) var relations: [UUID: CardRelations]
    /// Done / total card counts per mission on this board.
    private(set) var missionProgress: [UUID: MissionProgress]
    /// Snapshot of relations without registering observation on the whole dictionary (used by per-card `relations(for:)`).
    @ObservationIgnored var rawRelations: [UUID: CardRelations]

    init(_ v: Values) {
        openCount = v.openCount
        cardIDs = v.cardIDs
        needingUserIDs = v.needingUserIDs
        activeIDs = v.activeIDs
        hasAgentOrT3 = v.hasAgentOrT3
        firstLinearURL = v.firstLinearURL
        prRefs = v.prRefs
        relations = v.relations
        missionProgress = v.missionProgress
        rawRelations = v.relations
    }

    init(snapshotOf other: BoardSummary) {
        openCount = other.openCount
        cardIDs = other.cardIDs
        needingUserIDs = other.needingUserIDs
        activeIDs = other.activeIDs
        hasAgentOrT3 = other.hasAgentOrT3
        firstLinearURL = other.firstLinearURL
        prRefs = other.prRefs
        relations = other.rawRelations
        missionProgress = other.missionProgress
        rawRelations = other.rawRelations
    }

    /// Updates changed fields and returns the card IDs whose `CardRelations` value changed.
    @discardableResult
    func apply(_ v: Values) -> [UUID] {
        if openCount != v.openCount { openCount = v.openCount }
        if cardIDs != v.cardIDs { cardIDs = v.cardIDs }
        if needingUserIDs != v.needingUserIDs { needingUserIDs = v.needingUserIDs }
        if activeIDs != v.activeIDs { activeIDs = v.activeIDs }
        if hasAgentOrT3 != v.hasAgentOrT3 { hasAgentOrT3 = v.hasAgentOrT3 }
        if firstLinearURL != v.firstLinearURL { firstLinearURL = v.firstLinearURL }
        if prRefs != v.prRefs { prRefs = v.prRefs }
        if missionProgress != v.missionProgress { missionProgress = v.missionProgress }
        var changedRelationIDs: [UUID] = []
        if rawRelations != v.relations {
            let old = rawRelations
            for (id, rel) in old where v.relations[id] != rel { changedRelationIDs.append(id) }
            for (id, _) in v.relations where old[id] == nil { changedRelationIDs.append(id) }
            rawRelations = v.relations
            relations = v.relations
        }
        return changedRelationIDs
    }
}

extension AppStore {
    /// One group of the sidebar's Agents section: the ids of its cards in store order.
    struct AgentGroupEntry: Equatable, Identifiable {
        let group: AgentGroup
        let ids: [UUID]
        var id: Int { group.rawValue }
    }

    // MARK: Signals

    func cardSignal(_ id: UUID) -> StoreSignal {
        if let s = cardSignals[id] { return s }
        let s = StoreSignal()
        cardSignals[id] = s
        return s
    }

    func relationSignal(_ id: UUID) -> StoreSignal {
        if let s = relationSignals[id] { return s }
        let s = StoreSignal()
        relationSignals[id] = s
        return s
    }

    func boardSignal(_ id: UUID) -> StoreSignal {
        if let s = boardSignals[id] { return s }
        let s = StoreSignal()
        boardSignals[id] = s
        return s
    }

    func layoutSignal(_ boardID: UUID) -> StoreSignal {
        if let s = layoutSignals[boardID] { return s }
        let s = StoreSignal()
        layoutSignals[boardID] = s
        return s
    }

    /// The board's summary (see `BoardSummary`), kept current by `publishChanges`. Reading a field registers
    /// only that field.
    func summary(for boardID: UUID) -> BoardSummary {
        if let s = summaries[boardID] { return s }
        let s = BoardSummary(summaryValues(boardID) ?? BoardSummary.Values(board: Board(name: "", columns: []), cards: []))
        summaries[boardID] = s
        return s
    }

    /// Parent/subtask relations for a single card: tracks only that card's relation signal so editing a parent or
    /// moving a subtask doesn't re-evaluate every other card on the board.
    func relations(for cardID: UUID, boardID: UUID) -> CardRelations? {
        relationSignal(cardID).track()
        return summary(for: boardID).rawRelations[cardID]
    }

    /// Cards waiting on the user, across boards (the menu bar's count).
    var needingUserCount: Int { needingUserIDs.count }

    private func summaryValues(_ boardID: UUID) -> BoardSummary.Values? {
        ensureIndexes()
        guard let bi = boardIndexByID[boardID] else { return nil }
        let board = storage.boards[bi]
        let cards = (cardIDsByBoard[boardID] ?? []).compactMap { cardIndexByID[$0].map { storage.cards[$0] } }
        return BoardSummary.Values(board: board, cards: cards)
    }

    // MARK: CoW & Field-Dirty Helpers

    private static func sameBuffer<T>(_ a: [T], _ b: [T]) -> Bool {
        if a.isEmpty && b.isEmpty { return true }
        guard a.count == b.count else { return false }
        return a.withUnsafeBufferPointer { ap in
            b.withUnsafeBufferPointer { bp in
                ap.baseAddress != nil && ap.baseAddress == bp.baseAddress
            }
        }
    }

    private static func layoutFieldsDiffer(_ old: Card, _ new: Card) -> Bool {
        old.boardID != new.boardID || old.columnID != new.columnID || old.sortOrder != new.sortOrder
            || old.pendingArchive != new.pendingArchive || old.missionID != new.missionID
    }

    private static func agentSummaryFieldsDiffer(_ old: CardAgent?, _ new: CardAgent?) -> Bool {
        switch (old, new) {
        case (nil, nil): return false
        case (nil, _), (_, nil): return true
        case let (a?, b?):
            return a.status != b.status || a.pendingRequestCount != b.pendingRequestCount
                || a.waitingRequest != b.waitingRequest || a.backgroundWork != b.backgroundWork
                || a.isSettled != b.isSettled || a.turnDismissed != b.turnDismissed
                || a.pullRequests != b.pullRequests || a.runtime != b.runtime
                || a.loopState?.isPaused != b.loopState?.isPaused
        }
    }

    private static func agentAggregateFieldsDiffer(_ old: CardAgent?, _ new: CardAgent?) -> Bool {
        if agentSummaryFieldsDiffer(old, new) { return true }
        guard let a = old, let b = new else { return false }
        return a.lastFinishedAt != b.lastFinishedAt || a.lastVisitedAt != b.lastVisitedAt
            || a.finishAckedAt != b.finishAckedAt
    }

    private func summaryFieldsDiffer(_ old: Card, _ new: Card) -> Bool {
        if Self.layoutFieldsDiffer(old, new) { return true }
        if old.linear?.url != new.linear?.url || old.linear?.identifier != new.linear?.identifier
            || old.importedFrom?.identifier != new.importedFrom?.identifier { return true }
        if old.parentIdentifier != new.parentIdentifier || old.parentCardID != new.parentCardID { return true }
        if (old.t3 != nil) != (new.t3 != nil) || (old.rex != nil) != (new.rex != nil) { return true }
        if Self.agentSummaryFieldsDiffer(old.agent, new.agent) { return true }
        if old.title != new.title, let s = summaries[new.boardID], !s.rawRelations.isEmpty { return true }
        return false
    }

    private static func aggregateFieldsDiffer(_ old: Card, _ new: Card) -> Bool {
        old.boardID != new.boardID || old.columnID != new.columnID || old.pendingArchive != new.pendingArchive
            || agentAggregateFieldsDiffer(old.agent, new.agent)
    }

    // MARK: Publishing

    /// Diff the store against `old` (the state before a mutation) and notify only what changed: the signal of
    /// each card/board that differs, the board list and the board's card layout when those moved, then the
    /// derived summaries and aggregates, each only if its value changed.
    func publishChanges(from old: AppData) {
        HangWatchdog.mark("AppStore.publishChanges")
        let new = storage
        var layoutDirty = Set<UUID>()
        var summaryDirty = Set<UUID>()
        var cardSetChanged = false
        var aggregatesDirty = false
        var relocated: [(old: Card, new: Card)] = []

        let cardsSameBuffer = Self.sameBuffer(old.cards, new.cards)
        let boardsSameBuffer = Self.sameBuffer(old.boards, new.boards)

        func noteCard(old: Card?, new: Card?) {
            guard old != new, let id = (new ?? old)?.id else { return }
            cardSignals[id]?.bump()
            if let old, let new {
                if Self.layoutFieldsDiffer(old, new) {
                    layoutDirty.insert(old.boardID)
                    layoutDirty.insert(new.boardID)
                }
                if summaryFieldsDiffer(old, new) {
                    summaryDirty.insert(old.boardID)
                    summaryDirty.insert(new.boardID)
                }
                if Self.aggregateFieldsDiffer(old, new) { aggregatesDirty = true }
                if old.columnID != new.columnID { relocated.append((old, new)) }
            } else {
                cardSetChanged = true
                let boardID = (old ?? new)!.boardID
                layoutDirty.insert(boardID)
                summaryDirty.insert(boardID)
                aggregatesDirty = true
                if new == nil {
                    cardSignals[id] = nil
                    relationSignals[id] = nil
                }
            }
        }

        if !cardsSameBuffer {
            if old.cards.count == new.cards.count, zip(old.cards, new.cards).allSatisfy({ $0.id == $1.id }) {
                var changedPairs: [(index: Int, old: Card, new: Card)] = []
                for i in new.cards.indices {
                    let o = old.cards[i], n = new.cards[i]
                    if o != n {
                        noteCard(old: o, new: n)
                        changedPairs.append((i, o, n))
                    }
                }
                if !indexesDirty {
                    applyCardIndexUpdates(changedPairs)
                }
            } else {
                let oldByID = Dictionary(old.cards.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
                let newByID = Dictionary(new.cards.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
                for (id, o) in oldByID { noteCard(old: o, new: newByID[id]) }
                for (id, n) in newByID where oldByID[id] == nil { noteCard(old: nil, new: n) }
                indexesDirty = true
            }
        }
        if cardSetChanged { cardSetSignal.bump() }

        func noteBoard(old: Board?, new: Board?) {
            guard old != new, let id = (new ?? old)?.id else { return }
            boardSignals[id]?.bump()
            if let old, let new {
                if old.columns != new.columns {
                    summaryDirty.insert(id)
                    aggregatesDirty = true
                }
            } else {
                summaryDirty.insert(id)
                aggregatesDirty = true
                if new == nil {
                    boardSignals[id] = nil
                    summaries[id] = nil
                }
            }
        }

        var boardListDirty = false
        if !boardsSameBuffer {
            rebuildBoardIndexes()
            if old.boards.count == new.boards.count, zip(old.boards, new.boards).allSatisfy({ $0.id == $1.id }) {
                for (o, n) in zip(old.boards, new.boards) { noteBoard(old: o, new: n) }
            } else {
                let oldByID = Dictionary(old.boards.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
                let newByID = Dictionary(new.boards.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
                for (id, o) in oldByID { noteBoard(old: o, new: newByID[id]) }
                for (id, n) in newByID where oldByID[id] == nil { noteBoard(old: nil, new: n) }
            }
            func listKey(_ d: AppData) -> [BoardListEntry] {
                d.boards.sorted { $0.sortOrder < $1.sortOrder }
                    .map { BoardListEntry(id: $0.id, isLinear: $0.isLinear, sectionID: $0.sectionID,
                                          completedAt: $0.completedAt) }
            }
            if listKey(old) != listKey(new) { boardListDirty = true }
        }
        if (old.sections ?? []) != (new.sections ?? []) { boardListDirty = true }
        if boardListDirty {
            sortedBoardsCache = nil
            boardListSignal.bump()
        }

        ensureIndexes()

        if !layoutDirty.isEmpty {
            for id in layoutDirty {
                columnCardIDsCache[id] = nil
                layoutSignals[id]?.bump()
                if boardIndexByID[id] == nil { layoutSignals[id] = nil }
            }
        }

        refreshSummaries(of: summaryDirty)
        if aggregatesDirty {
            refreshAggregates()
        } else {
            expireRecentlyFinishedIfNeeded()
        }
        tellMoveObservers(relocated)
    }

    /// Fast publish for a single card appended to the end of `storage.cards` (`appendCardDirect`).
    func publishAppendedCard(_ card: Card, at index: Int) {
        if !indexesDirty {
            indexAppendedCard(card, at: index)
        }
        cardSetSignal.bump()
        columnCardIDsCache[card.boardID] = nil
        layoutSignals[card.boardID]?.bump()
        refreshSummaries(of: [card.boardID])
        if card.agent != nil && !card.pendingArchive {
            refreshAggregates()
        } else {
            expireRecentlyFinishedIfNeeded()
        }
    }

    /// Tells the boards on either end of each move (see `cardMoveObservers`).
    private func tellMoveObservers(_ changes: [(old: Card, new: Card)]) {
        guard !changes.isEmpty, !cardMoveObservers.isEmpty else { return }
        ensureIndexes()
        for (boardID, observer) in cardMoveObservers {
            let here = changes.filter { $0.old.boardID == boardID || $0.new.boardID == boardID }
            guard !here.isEmpty else { continue }
            observer(here.map { old, new in
                let ids = cachedColumnCardIDs(in: old.boardID, column: old.columnID)
                var following = Set<UUID>()
                for id in ids {
                    if let idx = cardIndexByID[id], storage.cards[idx].sortOrder >= old.sortOrder {
                        following.insert(id)
                    }
                }
                return CardRelocation(old: old, new: new, following: following)
            })
        }
    }

    /// Rebuilds the summaries of `boardIDs` (those that exist) from indexed board cards.
    private func refreshSummaries(of boardIDs: Set<UUID>) {
        guard !boardIDs.isEmpty else { return }
        ensureIndexes()
        for id in boardIDs {
            guard let summary = summaries[id], let bi = boardIndexByID[id] else { continue }
            let board = storage.boards[bi]
            let cards = (cardIDsByBoard[id] ?? []).compactMap { cardIndexByID[$0].map { storage.cards[$0] } }
            let changedRelationIDs = summary.apply(BoardSummary.Values(board: board, cards: cards))
            for cid in changedRelationIDs { relationSignals[cid]?.bump() }
        }
    }

    /// `publishChanges` for a write that changed only the given cards, in place (`writeCard`, `writeCards`): the
    /// same signals and values, without diffing every card. Only boards whose summary-relevant fields changed are
    /// rebuilt, and aggregates are recomputed only when aggregate-relevant fields changed.
    func publishCardChanges(_ changes: [(index: Int, old: Card, new: Card)]) {
        var layoutDirty = Set<UUID>()
        var summaryDirty = Set<UUID>()
        var aggregatesDirty = false
        var relocated: [(old: Card, new: Card)] = []
        var anyChanged = false

        for (_, old, new) in changes where old != new {
            anyChanged = true
            cardSignals[new.id]?.bump()
            if Self.layoutFieldsDiffer(old, new) {
                layoutDirty.insert(old.boardID)
                layoutDirty.insert(new.boardID)
            }
            if summaryFieldsDiffer(old, new) {
                summaryDirty.insert(old.boardID)
                summaryDirty.insert(new.boardID)
            }
            if Self.aggregateFieldsDiffer(old, new) {
                aggregatesDirty = true
            }
            if old.columnID != new.columnID {
                relocated.append((old, new))
            }
        }
        guard anyChanged else { return }

        if !indexesDirty {
            applyCardIndexUpdates(changes)
        } else {
            ensureIndexes()
        }

        if !layoutDirty.isEmpty {
            for id in layoutDirty {
                columnCardIDsCache[id] = nil
                layoutSignals[id]?.bump()
            }
        }
        if !summaryDirty.isEmpty {
            refreshSummaries(of: summaryDirty)
        }
        if aggregatesDirty {
            refreshAggregates()
        } else {
            expireRecentlyFinishedIfNeeded()
        }
        tellMoveObservers(relocated)
    }

    private struct BoardListEntry: Equatable {
        let id: UUID
        let isLinear: Bool
        let sectionID: UUID?
        let completedAt: Date?
    }

    /// Drops expired `.recentlyFinished` cards when a write didn't touch aggregate-relevant fields (O(|recentlyFinished|)).
    private func expireRecentlyFinishedIfNeeded() {
        guard let idx = agentGroups.firstIndex(where: { $0.group == .recentlyFinished }) else { return }
        let now = Date.now
        ensureIndexes()
        let ids = agentGroups[idx].ids
        var stillFresh: [UUID] = []
        stillFresh.reserveCapacity(ids.count)
        for id in ids {
            if let ci = cardIndexByID[id], storage.cards[ci].agent?.hasUnreadFinish(now: now) == true {
                stillFresh.append(id)
            }
        }
        guard stillFresh.count != ids.count else { return }
        var updated = agentGroups
        if stillFresh.isEmpty {
            updated.remove(at: idx)
        } else {
            updated[idx] = AgentGroupEntry(group: .recentlyFinished, ids: stillFresh)
        }
        agentGroups = updated
    }

    /// The sidebar's agent groups and the menu bar's waiting list, from the cards as they are now.
    /// Iterates only `agentCardIDs` (`O(A)`) with O(1) closed-column lookups and a single hoisted `now`.
    func refreshAggregates() {
        ensureIndexes()
        let now = Date.now
        var idsByGroup: [AgentGroup: [UUID]] = [:]
        var failed: [UUID] = [], input: [UUID] = [], turn: [UUID] = []
        for id in agentCardIDs {
            guard let ci = cardIndexByID[id] else { continue }
            let card = storage.cards[ci]
            guard !card.pendingArchive, let agent = card.agent else { continue }
            let closed = closedColumnIDsByBoard[card.boardID]
            let isOpenOnBoard = closed.map { !$0.contains(card.columnID) } ?? false
            let hasFailed = isOpenOnBoard && (agent.hasFailed || agent.isLoopPaused)
            let needsInput = agent.needsInput
            let handedBack = isOpenOnBoard && agent.finishedAwaitingUser
            let withMate = handedBack && mateHasIt(card, now: now)
            let awaits = handedBack && !withMate

            if hasFailed {
                failed.append(card.id)
                idsByGroup[.failed, default: []].append(card.id)
            } else if needsInput {
                input.append(card.id)
                idsByGroup[.needsInput, default: []].append(card.id)
            } else if awaits {
                turn.append(card.id)
                idsByGroup[.yourTurn, default: []].append(card.id)
            } else if withMate {
                idsByGroup[.withMate, default: []].append(card.id)
            } else if isOpenOnBoard && agent.hasOpenPR && !agent.isWorking && !agent.isSettled {
                idsByGroup[.toReview, default: []].append(card.id)
            } else if agent.status.isActive {
                idsByGroup[.running, default: []].append(card.id)
            } else if agent.isBackgroundWorking {
                idsByGroup[.background, default: []].append(card.id)
            } else if agent.hasUnreadFinish(now: now) {
                idsByGroup[.recentlyFinished, default: []].append(card.id)
            }

            if awaits && needsInput && !hasFailed {
                turn.append(card.id)
            }
        }
        let groups = AgentGroup.allCases.compactMap { g in idsByGroup[g].map { AgentGroupEntry(group: g, ids: $0) } }
        if groups != agentGroups { agentGroups = groups }
        let waiting = failed + input + turn
        if waiting != needingUserIDs { needingUserIDs = waiting }
    }
}
