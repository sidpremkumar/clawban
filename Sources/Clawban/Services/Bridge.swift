import Foundation

/// The Bridge: everything that waits on the user, from every open board, in one list. Nothing is stored: it is worked
/// out from the boards each time it's asked, so it can't drift from what the boards themselves show.
///
/// Two tiers. **Blocking** holds what an agent or a mission can't go on without: a request an agent stopped on
/// (approval, question, secret), a mission's waiting decision, a paused mission's Continue, and the decisions and
/// actions a minion raised (once the captain reviewed them, as on the board). **Review** holds the work handed
/// back: an agent that finished, failed or was paused by the loop guard.
///
/// FYIs and what coordinators are owed (`CoordinatorObligations`) stay on their boards.
enum Bridge {
    enum Tier: Int, CaseIterable, Comparable {
        case blocking, review

        var title: String {
            switch self {
            case .blocking: "Blocking work"
            case .review: "Waiting for your review"
            }
        }

        static func < (a: Tier, b: Tier) -> Bool { a.rawValue < b.rawValue }
    }

    enum Kind: Equatable {
        /// An agent stopped on a request that can be answered in place.
        case agentRequest(WaitingAgent)
        /// A mission's next waiting decision.
        case missionQuestion(Missions.WaitingAsk)
        /// A paused mission's next Wave waits on Continue.
        case missionContinue(Missions.ContinueAsk)
        /// A decision or action a minion raised.
        case inbox(InboxItem)
        /// A card to go and look at: its agent finished, failed, was loop-paused, or waits on something that can only
        /// be answered in its own chat.
        case card(cardID: UUID, title: String, need: NeedsYou, detail: String)
    }

    struct Item: Identifiable, Equatable {
        var id: String
        var boardID: UUID
        var boardName: String
        var tier: Tier
        var kind: Kind
        /// When it began waiting; nil when nothing says.
        var since: Date?

        /// Within a tier, what unblocks the most comes first: a stopped agent, then a mission, then the minion's
        /// items; in review, failures before finished work.
        var rank: Int {
            switch kind {
            case .agentRequest: 0
            case .missionQuestion, .missionContinue: 1
            case .inbox: 2
            case .card(_, _, let need, _): tier == .blocking ? 0 : (need.failed ? 0 : 1)
            }
        }

        /// The card it's about, if any.
        var cardID: UUID? {
            switch kind {
            case .agentRequest(let w): w.cardID
            case .inbox(let item): item.linkedCardID
            case .card(let id, _, _, _): id
            case .missionQuestion, .missionContinue: nil
            }
        }

        /// The mission it belongs to, if any.
        var missionID: UUID? {
            switch kind {
            case .missionQuestion(let a): a.mission.id
            case .missionContinue(let a): a.mission.id
            default: nil
            }
        }
    }

    /// One board's items, unordered. `needing` are the board's cards that wait on the user (`BoardSummary.needingUserIDs`);
    /// `missionCards` are the cards of its missions' stages (all the board's cards will do).
    static func items(on board: Board, needing: [Card], missionCards: [Card], now: Date = .now) -> [Item] {
        guard !board.isCompleted else { return [] }
        var out: [Item] = []
        func add(_ id: String, _ tier: Tier, _ kind: Kind, since: Date?) {
            out.append(Item(id: "\(board.id.uuidString)/\(id)", boardID: board.id, boardName: board.name, tier: tier,
                            kind: kind, since: since))
        }

        let waiting = WaitingAgent.on(needing)
        for w in waiting { add("agent-\(w.cardID.uuidString)", .blocking, .agentRequest(w), since: w.since) }

        for a in Missions.waitingAsks(on: board) {
            add("question-\(a.question.id.uuidString)", .blocking, .missionQuestion(a), since: a.question.askedAt)
        }
        for c in Missions.continueAsks(on: board, cards: missionCards) {
            add("continue-\(c.id)", .blocking, .missionContinue(c), since: nil)
        }

        var askedAbout = Set<UUID>()
        for item in board.inbox ?? [] where board.inboxItemNeedsUser(item) {
            if let id = item.linkedCardID { askedAbout.insert(id) }
            add("inbox-\(item.id)", .blocking, .inbox(item), since: item.createdAt)
        }

        let answerable = Set(waiting.map(\.cardID))
        for card in needing where !answerable.contains(card.id) {
            guard let need = NeedsYou.of(card, on: board) else { continue }
            let blocking = !need.failed && card.agent?.needsInput == true
            // An ask about the card (what to do with its finished work, or with its failure) is already in the list,
            // can be answered there, and leads to the agent: one row for it, not two.
            if !blocking, askedAbout.contains(card.id) { continue }
            add("card-\(card.id.uuidString)", blocking ? .blocking : .review,
                .card(cardID: card.id, title: MateNotifications.cardLabel(card), need: need,
                      detail: YourTurnFocus.detail(for: card, on: board, now: now)),
                since: YourTurnFocus.waitingSince(card, on: board))
        }
        return out
    }

    /// The list in the order to work it: blocking before review, then by `rank`, then the longest wait first.
    static func ordered(_ items: [Item]) -> [Item] {
        items.enumerated().sorted { a, b in
            let x = a.element, y = b.element
            if x.tier != y.tier { return x.tier < y.tier }
            if x.rank != y.rank { return x.rank < y.rank }
            let sx = x.since ?? .distantFuture, sy = y.since ?? .distantFuture
            if sx != sy { return sx < sy }
            return a.offset < b.offset
        }
        .map(\.element)
    }

    struct BoardGroup: Identifiable, Equatable {
        var boardID: UUID
        var boardName: String
        var items: [Item]
        var id: UUID { boardID }
    }

    /// `ordered` items by board. Boards come in the order of their most pressing item.
    static func byBoard(_ ordered: [Item]) -> [BoardGroup] {
        var groups: [BoardGroup] = []
        var index: [UUID: Int] = [:]
        for item in ordered {
            if let i = index[item.boardID] {
                groups[i].items.append(item)
            } else {
                index[item.boardID] = groups.count
                groups.append(BoardGroup(boardID: item.boardID, boardName: item.boardName, items: [item]))
            }
        }
        return groups
    }

    /// The item after `id` (before it with `forward` false), stopping at the ends. With nothing selected, or the
    /// selection gone, the first (or last) item.
    static func step(from id: String?, in items: [Item], forward: Bool) -> String? {
        guard !items.isEmpty else { return nil }
        guard let id, let i = items.firstIndex(where: { $0.id == id }) else {
            return forward ? items.first?.id : items.last?.id
        }
        return items[min(max(i + (forward ? 1 : -1), 0), items.count - 1)].id
    }

    /// "3 blocking work · 2 to review", or nil with nothing waiting.
    static func countsText(_ items: [Item]) -> String? {
        let blocking = items.filter { $0.tier == .blocking }.count
        let review = items.count - blocking
        var parts: [String] = []
        if blocking > 0 { parts.append("\(blocking) blocking work") }
        if review > 0 { parts.append("\(review) to review") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

@MainActor
extension Bridge {
    /// Every open board's items, in working order. Reads each board's maintained summary and only the cards it
    /// names, so a view showing this redraws when one of those changes, not on every card edit.
    static func items(in store: AppStore, now: Date = .now) -> [Item] {
        var all: [Item] = []
        for id in store.allBoardIDs {
            guard let board = store.board(id), !board.isCompleted else { continue }
            let needing = store.summary(for: id).needingUserIDs.compactMap { store.card($0) }
            let stageCards = board.allMissions
                .filter { $0.isOpen && $0.phase == .build }
                .flatMap { $0.stages.compactMap(\.cardID) }
                .compactMap { store.card($0) }
            all += items(on: board, needing: needing, missionCards: stageCards, now: now)
        }
        return ordered(all)
    }
}
