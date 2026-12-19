import Foundation

/// What "Your Turn" means to the person: which of the waiting threads comes first, what the captain says they are to do
/// there, and a reminder of their own when one sits too long. The flag behind "Your Turn" is only the agent's
/// (`Board.awaitsUser`); the mission and its captain say what to do about it.
enum YourTurnFocus {
    static let enabledKey = "clawban.remindWaitingThreads"
    static let hoursKey = "clawban.remindAfterHours"
    static let defaultHours = 4
    static let remindEvery: TimeInterval = 24 * 60 * 60
    static let maxReminders = 3
    static let maxAge: TimeInterval = 7 * 24 * 60 * 60

    // MARK: What the captain says

    /// The newest open decision or action the captain raised about the card, if any.
    static func ask(for card: Card, on board: Board) -> InboxItem? {
        board.openAsks(aboutCard: card.id).last
    }

    /// When the card began waiting on the person: the captain's ask, else the agent's finish.
    static func waitingSince(_ card: Card, on board: Board) -> Date? {
        if let ask = ask(for: card, on: board) { return ask.createdAt }
        return card.agent?.lastFinishedAt ?? card.agent?.updatedAt
    }

    /// "S3" for a card made from a mission stage.
    static func stageTag(for card: Card, on board: Board) -> String? {
        guard let mid = card.missionID, let mission = board.allMissions.first(where: { $0.id == mid }),
              let i = mission.stages.firstIndex(where: { $0.cardID == card.id }) else { return nil }
        return Mission.stageTag(i)
    }

    /// The sidebar's second line for a "Your Turn" row: the stage, what the captain asks, how long it has waited.
    static func detail(for card: Card, on board: Board, now: Date) -> String {
        var parts: [String] = []
        if let tag = stageTag(for: card, on: board) { parts.append(tag) }
        if let ask = ask(for: card, on: board) {
            parts.append(MateNotifications.oneLine(ask.summary, limit: 70))
        } else if board.mate != nil {
            parts.append("waiting for the captain's summary")
        } else if let id = card.linearIssue?.identifier {
            parts.append(id)
        }
        if let since = waitingSince(card, on: board) { parts.append(InboxActions.duration(now.timeIntervalSince(since))) }
        return parts.joined(separator: "  ·  ")
    }

    /// Mission cards first, in the order of their missions, then the rest; within each, the longest wait first.
    static func order(_ ids: [UUID], card: (UUID) -> Card?, board: Board) -> [UUID] {
        let missionIndex = Dictionary(uniqueKeysWithValues: board.allMissions.enumerated().map { ($1.id, $0) })
        func key(_ id: UUID) -> (Int, Date) {
            guard let c = card(id) else { return (Int.max, .distantFuture) }
            let m = c.missionID.flatMap { missionIndex[$0] } ?? Int.max
            return (m, waitingSince(c, on: board) ?? .distantFuture)
        }
        return ids.enumerated().sorted { a, b in
            let ka = key(a.element), kb = key(b.element)
            if ka.0 != kb.0 { return ka.0 < kb.0 }
            if ka.1 != kb.1 { return ka.1 < kb.1 }
            return a.offset < b.offset
        }.map(\.element)
    }

    /// How many of a mission's cards wait on the person.
    static func waitingCount(for mission: Mission, cards: [Card], board: Board) -> Int {
        cards.reduce(0) { $0 + ($1.missionID == mission.id && board.awaitsUser($1) ? 1 : 0) }
    }

    // MARK: Reminding the person

    /// The state to record if the person is due a reminder about the card now, else nil. Waits for `after` since the
    /// wait began, then repeats daily, three times at most per wait. Items the person is talking through with the captain,
    /// or has answered elsewhere, hands-off cards and cards the captain still has (`Nudger.mateHasIt`) are left alone.
    static func reminderDue(_ card: Card, on board: Board, now: Date, after: TimeInterval) -> Nudger.State? {
        guard !board.isCompleted, !card.isHandsOff, board.agentHandedBack(card),
              let since = waitingSince(card, on: board) else { return nil }
        let age = now.timeIntervalSince(since)
        guard age >= after, age <= maxAge else { return nil }
        // The captain (or minion) has it and hasn't brought it to the person: let it try first.
        if Nudger.mateHasIt(card, on: board, now: now) { return nil }
        let asks = board.openAsks(aboutCard: card.id)
        if asks.contains(where: { $0.discussedAt != nil || $0.userSpokeAt != nil }) { return nil }
        let previous = card.agent?.reminder.flatMap { $0.since == since ? $0 : nil }
        if let previous {
            guard previous.count < maxReminders, now.timeIntervalSince(previous.lastAt) >= remindEvery else { return nil }
        }
        return Nudger.State(since: since, count: (previous?.count ?? 0) + 1, lastAt: now)
    }

    /// The notification's title and body.
    static func reminderText(for card: Card, on board: Board, state: Nudger.State, now: Date) -> (title: String, body: String) {
        let waited = InboxActions.duration(now.timeIntervalSince(state.since))
        let title = state.count > 1 ? "Still waiting on you (\(waited))" : "Waiting on you for \(waited)"
        let what = ask(for: card, on: board).map { MateNotifications.oneLine($0.summary, limit: 90) }
        let name = MateNotifications.oneLine(card.title, limit: 60)
        return (title, what.map { "\(name) — \($0)" } ?? name)
    }
}
