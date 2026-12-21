import Foundation

/// What a board's coordinators are still owed, worked out from live state each time it's asked (nothing is stored):
///
/// 1. a batch of `[Clawban]` events that failed every send and sits as a dead letter (`CoordinatorOutbox`),
/// 2. an inbox item the captain hasn't triaged `triageStall` after it last reached it, or whose triage run failed.
///
/// Mission decisions waiting on the user aren't here: the sidebar badge already counts them
/// (`Board.inboxNeedsUserCount`), and they are owed by the user, not to a coordinator.
///
/// The obligations pill (`ObligationsPill`) and the debug report (`MateDebug`) show them. This never notifies the
/// user: on a board with a captain an inbox item notifies only once the captain reviewed it
/// (`InboxActions.shouldNotify`), and a stalled item shows here instead.
enum CoordinatorObligations {
    /// How long an inbox item may wait for the captain's triage before it counts as stalled.
    static let triageStall: TimeInterval = 10 * 60

    /// What clears an obligation with one click.
    enum Action: Equatable {
        /// Send the board's dead letters again (`AgentMonitor.retryDeadLetters`).
        case retryOutbox
        /// Send the captain the untriaged items again (`AgentMonitor.resendInboxDigest`).
        case resendDigest
    }

    enum Kind: Equatable {
        /// `events` lines for `role`'s thread failed `attempts` sends.
        case deadLetter(threadID: String, role: String, events: Int, attempts: Int)
        /// An open inbox item still waiting for the captain. `runFailed`: the captain's run after it got the item
        /// ended badly, so it won't review it on its own.
        case untriagedInbox(itemID: String, runFailed: Bool)
    }

    struct Obligation: Identifiable, Equatable {
        var id: String
        var kind: Kind
        /// One line: what is owed.
        var title: String
        /// One line: why it is stuck.
        var detail: String
        /// When it started being owed.
        var since: Date
        var action: Action?

        var isDeadLetter: Bool { if case .deadLetter = kind { true } else { false } }
        var isUntriagedInbox: Bool { if case .untriagedInbox = kind { true } else { false } }
    }

    /// The board's open obligations: dead letters first, then stalled inbox items, each oldest first. `deadLetters` may hold other boards' batches; only this board's threads are read.
    /// `mateRun` is the captain's latest run, nil when it isn't known.
    static func open(board: Board, deadLetters: [CoordinatorOutbox.Batch], mateRun: InboxActions.LatestRun?,
                     now: Date) -> [Obligation] {
        guard !board.isCompleted else { return [] }
        var out: [Obligation] = []
        let roles = board.coordinatorRoles
        for batch in deadLetters {
            guard let role = roles[batch.threadID] else { continue }
            let n = batch.lines.count
            out.append(Obligation(
                id: "dead-\(batch.id.uuidString)",
                kind: .deadLetter(threadID: batch.threadID, role: role, events: n, attempts: batch.attempts),
                title: "\(n == 1 ? "1 event" : "\(n) events") never reached the \(role)",
                detail: "Failed \(batch.attempts) sends" + (batch.lastError.map { ": " + MateDebug.clip($0, 120) } ?? ""),
                since: batch.firstFailedAt ?? now,
                action: .retryOutbox))
        }
        for item in (board.inbox ?? []).sorted(by: { $0.createdAt < $1.createdAt }) where board.isPendingMateReview(item) {
            // The clock runs from when the item last reached the captain, or from when it was filed if it never did.
            let since = item.digestedAt ?? item.createdAt
            let runFailed = captainRunFailed(after: item, mateRun: mateRun)
            guard runFailed || now.timeIntervalSince(since) >= triageStall else { continue }
            let detail: String
            if runFailed {
                detail = "The captain's run failed after it got this"
            } else if item.digestedAt == nil {
                detail = "Not sent to the captain yet, filed \(ago(item.createdAt, now))"
            } else {
                detail = "Sent to the captain \(ago(since, now)), not triaged"
            }
            out.append(Obligation(
                id: "inbox-\(item.id)",
                kind: .untriagedInbox(itemID: item.id, runFailed: runFailed),
                title: "\(item.kind.label) awaits captain triage: \(MateDebug.clip(item.displaySummary, 70))",
                detail: detail, since: since, action: .resendDigest))
        }
        return out
    }

    /// Whether the captain's latest run ended badly (failed, cancelled, interrupted) after `item` reached it: the
    /// review that `InboxActions.hasMateReviewed` waits for won't come until something starts another run.
    static func captainRunFailed(after item: InboxItem, mateRun: InboxActions.LatestRun?) -> Bool {
        guard let digested = item.digestedAt, let run = mateRun, !run.active, !run.completed,
              let endedAt = run.endedAt else { return false }
        return endedAt >= digested
    }

    /// "2 undelivered · 1 untriaged": what the pill says, shortest first. Empty when nothing is owed.
    static func summary(_ obligations: [Obligation]) -> String {
        let dead = obligations.filter(\.isDeadLetter).count
        let inbox = obligations.filter(\.isUntriagedInbox).count
        var parts: [String] = []
        if dead > 0 { parts.append("\(dead) undelivered") }
        if inbox > 0 { parts.append("\(inbox) untriaged") }
        return parts.joined(separator: " · ")
    }

    private static func ago(_ d: Date, _ now: Date) -> String { PREventLog.ago(d, now) }
}

extension Board {
    /// Every coordinator thread of this board and what it is: the captain, the minion, each mission's own mate
    /// (finished missions' too, until their mate is settled: a dead letter for one still shows).
    var coordinatorRoles: [String: String] {
        var roles: [String: String] = [:]
        for mission in allMissions {
            if let m = mission.mate { roles[m.threadID] = "mate of \"\(mission.title)\"" }
        }
        if let n = minion { roles[n.threadID] = "minion" }
        if let m = mate { roles[m.threadID] = "captain" }
        return roles
    }
}
