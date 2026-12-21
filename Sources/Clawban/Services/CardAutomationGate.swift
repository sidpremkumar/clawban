import Foundation

/// Automated actions Clawban can perform for a card. Every automated path checks `CardAutomationGate`
/// at execution time so `mateHandsOff` atomically suppresses all card automation behind one gate.
enum CardAutomationAction: String, Sendable {
    case autoMove = "auto-move"
    case returnToReview = "return-to-review"
    case reopen = "reopen"
    case autoSettle = "auto-settle"
    case nudge = "nudge"
    case prWatch = "pr-watch"
    case mateEvent = "mate-event"
}

/// Centralized per-card automation gate (inspired by Sindri's `ICardAutomationGate`).
///
/// Single source of truth checked at execution time by `AgentMonitor` (`transitions`, `advance`,
/// `returnToReview`, `reopen`, `settleDoneCards`, `deliverWatchedPRs`, `flushMateOutbox`), `Nudger`,
/// and `PRWatches`. When `card.isHandsOff` is true, every automated action for that card is blocked.
enum CardAutomationGate {
    /// Optional test hook capturing every `moves.log` entry written by the gate (unit tests skip real disk logs).
    nonisolated(unsafe) static var logSink: ((String) -> Void)?

    /// Pure gate check for a card snapshot.
    static func allows(_ action: CardAutomationAction, on card: Card?) -> Bool {
        guard let card else { return true }
        return !card.isHandsOff
    }

    /// Execution-time gate check reading live card state from `store`.
    @MainActor
    static func allows(_ action: CardAutomationAction, cardID: UUID?, in store: AppStore) -> Bool {
        guard let cardID else { return true }
        return allows(action, on: store.card(cardID))
    }

    /// Appends a hands-off toggle audit entry to `~/Library/Logs/Clawban/moves.log`.
    nonisolated static func logHandsOffChange(
        card: Card,
        boardName: String,
        enabled: Bool,
        clearedWatches: Int = 0,
        clearedOutboxLines: Int = 0
    ) {
        let label = card.linearIssue?.identifier ?? "“\(card.title.prefix(60))”"
        var details: [String] = []
        if clearedWatches > 0 { details.append("cleared \(clearedWatches) PR watch(es)") }
        if clearedOutboxLines > 0 { details.append("suppressed \(clearedOutboxLines) queued message(s)") }
        let suffix = details.isEmpty ? "" : " (\(details.joined(separator: ", ")))"
        emitLog("\(boardName): \(label) hands-off \(enabled ? "ON" : "OFF")\(suffix)")
    }

    /// Appends a suppressed automation audit entry to `~/Library/Logs/Clawban/moves.log`.
    nonisolated static func logSuppressed(
        _ action: CardAutomationAction,
        card: Card,
        boardName: String,
        detail: String? = nil
    ) {
        let label = card.linearIssue?.identifier ?? "“\(card.title.prefix(60))”"
        let extra = detail.map { " (\($0))" } ?? ""
        emitLog("\(boardName): \(label) suppressed \(action.rawValue)\(extra) — hands-off")
    }

    private nonisolated static func emitLog(_ line: String) {
        logSink?(line)
        LinearSync.log(line, file: "moves.log")
    }
}
