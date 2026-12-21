import Foundation

/// The Shipping Yard (docs/missions.md, "Shipping Yard"): the captain takes the window instead of the board, with every
/// mission and agent that's shipping listed on the left. This is the part that says what the person does next there.
/// Stored as `MatePanelState.fullView` (the view's name before it was the Shipping Yard), so saved state still opens.
enum ShippingYard {
    static let title = "Shipping Yard"
    static let symbol = "shippingbox.fill"
    /// Help text for the buttons that open it.
    static let help = "Shipping Yard: the captain takes the window, with every mission and what waits on you (⌥⌘Y)"

    /// Sidebar sections that start folded: they hold what's in motion or finished, not what waits on the person (that is
    /// "Up next", and the groups that need the person stay open). The raw value is also the key an open section is kept under.
    static let foldedSections: Set<String> = ["With the Captain", "Running", "Waiting in Background", "Recently Finished",
                                              "Recently done"]

    /// Whether a sidebar section shows its rows: a folded one only once the person opened it, or when the chat on show
    /// is one of its rows (so the selection is never hidden behind a header).
    static func isSectionOpen(_ title: String, toggled: Set<String>, holdsSelection: Bool) -> Bool {
        if holdsSelection { return true }
        return foldedSections.contains(title) ? toggled.contains(title) : !toggled.contains(title)
    }

    /// One thing in the yard that waits on the person, most urgent first in `nextSteps`.
    enum Step: Equatable {
        /// The mission's mate asked questions (planning, or a replan in Build).
        case answer(missionID: UUID, title: String, count: Int)
        /// The plan is ready to approve.
        case approve(missionID: UUID, title: String)
        /// A card's agent stopped for the person: failed, needs input, or finished and handed back.
        case card(cardID: UUID, title: String, headline: String)
        /// Decisions and actions the minion brought to the board's Inbox, reviewed by the captain and left for the person.
        case inbox(count: Int)

        /// What to do, as a verb first: "Answer 2 questions", "Approve the plan".
        var action: String {
            switch self {
            case let .answer(_, _, n): n == 1 ? "Answer 1 question" : "Answer \(n) questions"
            case .approve: "Approve the plan"
            case let .card(_, _, headline): headline
            case let .inbox(n): n == 1 ? "Decide 1 inbox item" : "Decide \(n) inbox items"
            }
        }

        /// Which mission or card it's about.
        var subject: String {
            switch self {
            case let .answer(_, t, _), let .approve(_, t), let .card(_, t, _): t
            case .inbox: "Open the Inbox"
            }
        }

        var symbol: String {
            switch self {
            case .answer: "questionmark.bubble.fill"
            case .approve: "checkmark.seal.fill"
            case .card: "person.fill.badge.plus"
            case .inbox: "tray.fill"
            }
        }
    }

    /// Everything in the yard waiting on the person: mission questions, then plans to approve (both in board order),
    /// then cards in the board's own "needs you" order (failed, needs input, your turn).
    static func nextSteps(board: Board, cards: [Card]) -> [Step] {
        let open = board.allMissions.filter { $0.isOpen && $0.phase != .proposed }
        var steps: [Step] = open.filter { !$0.questions.isEmpty }
            .map { .answer(missionID: $0.id, title: $0.title, count: $0.questions.count) }
        steps += open.filter { $0.questions.isEmpty && $0.phase == .approve }
            .map { .approve(missionID: $0.id, title: $0.title) }
        for card in board.cardsNeedingUser(cards) where card.agent?.canChat == true {
            guard let why = NeedsYou.of(card, on: board) else { continue }
            steps.append(.card(cardID: card.id, title: card.title, headline: why.headline))
        }
        let inbox = board.inbox?.filter { board.inboxItemNeedsUser($0) }.count ?? 0
        if inbox > 0 { steps.append(.inbox(count: inbox)) }
        return steps
    }

    /// The open missions, the ones waiting on the person first (questions, approval, cards waiting), then the rest;
    /// board order within each.
    static func orderedMissions(board: Board, cards: [Card]) -> [Mission] {
        let open = board.allMissions.enumerated().filter { $0.element.isOpen && $0.element.phase != .proposed }
        func waits(_ m: Mission) -> Bool {
            m.isWaitingOnUser || YourTurnFocus.waitingCount(for: m, cards: cards, board: board) > 0
        }
        return open.sorted { a, b in
            let (wa, wb) = (waits(a.element), waits(b.element))
            return wa != wb ? wa : a.offset < b.offset
        }
        .map(\.element)
    }
}
