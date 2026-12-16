import Foundation

/// Keeps work that waits on the user from getting lost. When a card's agent hands the work back ("Your turn") or
/// fails, the board's minion (or mate) hears about it once, in a `[Clawban]` event, and one message is easy to misread
/// or drop: PLA-1825's minion took a finished agent's plan and questions for a progress note and did nothing, so the
/// card sat as "Your turn" with nothing in the Inbox.
///
/// The nudger looks again. A card still waiting `firstAfter` after it started waiting, with nothing in the Inbox about
/// it since, is raised with the minion again, then every `repeatEvery` while that stays true, at most `maxNudges`
/// times per wait. What it sent is kept on the agent (`CardAgent.nudge`), so a relaunch doesn't start over. Hands-off
/// cards, completed boards, boards whose mate doesn't get events and waits older than `maxAge` are left alone.
enum Nudger {
    static let checkInterval: TimeInterval = 60
    static let firstAfter: TimeInterval = 10 * 60
    static let repeatEvery: TimeInterval = 2 * 60 * 60
    static let maxNudges = 3
    static let maxAge: TimeInterval = 3 * 24 * 60 * 60

    /// What was sent for the card's current wait.
    struct State: Codable, Hashable {
        /// When the wait began (the agent's finish or failure): a new wait starts the count over.
        var since: Date
        var count: Int
        var lastAt: Date
    }

    enum Reason: Equatable { case yourTurn, failed }

    /// Why and since when the card waits on the user, or nil. Needs-input isn't here: it has its own path (the
    /// user is notified, and the question is asked and answered through the mate).
    static func waiting(_ card: Card, on board: Board) -> (reason: Reason, since: Date)? {
        guard let agent = card.agent else { return nil }
        if board.awaitsUser(card), let since = agent.lastFinishedAt ?? agent.updatedAt { return (.yourTurn, since) }
        if board.hasFailedAgent(card), let since = agent.failedAt ?? agent.updatedAt { return (.failed, since) }
        return nil
    }

    /// The Inbox already has it: an open item about the card, or one raised since the wait began (resolved since
    /// counts too: the user decided, and the minion has their answer).
    static func isCovered(_ card: Card, on board: Board, since: Date) -> Bool {
        (board.inbox ?? []).contains { item in
            item.linkedCardID == card.id && (item.isOpen || item.createdAt >= since)
        }
    }

    /// The state to record if the card is due a nudge now, else nil.
    static func due(_ card: Card, on board: Board, now: Date) -> (reason: Reason, state: State)? {
        guard !board.isCompleted, !card.isHandsOff, let (reason, since) = waiting(card, on: board) else { return nil }
        let age = now.timeIntervalSince(since)
        guard age >= firstAfter, age <= maxAge, !isCovered(card, on: board, since: since) else { return nil }
        let previous = card.agent?.nudge.flatMap { $0.since == since ? $0 : nil }
        if let previous {
            guard previous.count < maxNudges, now.timeIntervalSince(previous.lastAt) >= repeatEvery else { return nil }
        }
        return (reason, State(since: since, count: (previous?.count ?? 0) + 1, lastAt: now))
    }

    /// The `[Clawban]` line for the minion (or, on a board without one, the mate).
    static func line(for card: Card, reason: Reason, state: State, hasMinion: Bool, now: Date) -> String {
        let waited = InboxActions.duration(now.timeIntervalSince(state.since))
        let bringIt = hasMinion
            ? "put it in the user's Inbox (`clawban_tell_mate`), with its questions as options and your pick"
            : "tell the user (`clawban_notify_user`) and ask them with options"
        let again = state.count > 1 ? " (reminder \(state.count) of \(maxNudges))" : ""
        let what: String
        switch reason {
        case .yourTurn:
            what = "still waiting on the user\(again): its agent finished \(waited) ago and is idle until someone "
                + "messages it, and nothing in the Inbox is about it. Read the agent (`clawban_read_agent`). If it ends "
                + "with a plan, a proposal or questions for the user, \(bringIt). If it stopped partway, saying what it "
                + "would do next, send it on (`clawban_send_to_agent`). If its work is done, move the card to Done or "
                + "settle its thread (`clawban_settle_thread`) so it stops waiting"
        case .failed:
            what = "still waiting on the user\(again): its agent failed \(waited) ago and nothing in the Inbox is about "
                + "it. Read the agent (`clawban_read_agent`). If the failure is one you can fix (retry, a fresh agent, a "
                + "clearer brief), fix it; if it's the user's to sort out, \(bringIt)"
        }
        return MateNotifications.line(for: card, text: what)
    }
}
