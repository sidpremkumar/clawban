import Foundation

/// The PR events Clawban has sent to boards' captains and minions since it started: a PR opened, merged, green,
/// failing, approved, queued or closed, from a card's agent or from a `clawban_watch_pr` watch. Kept in memory
/// only, for the debug report, so "did the minion hear that #N merged?" can be answered without reading T3.
struct PREventLog {
    enum Via: String { case card, watch }
    enum Outcome: String { case queued, sending, delivered, failed, dropped }

    struct Entry: Identifiable, Equatable {
        let id = UUID()
        var at: Date
        var threadID: String
        var number: Int
        var what: String
        var via: Via
        var outcome: Outcome
    }

    static let limit = 300

    let startedAt: Date
    private(set) var entries: [Entry] = []

    init(startedAt: Date = Date()) { self.startedAt = startedAt }

    @discardableResult
    mutating func add(at: Date, threadID: String, number: Int, what: String, via: Via, outcome: Outcome = .queued) -> UUID {
        let entry = Entry(at: at, threadID: threadID, number: number, what: what, via: via, outcome: outcome)
        entries.append(entry)
        if entries.count > Self.limit { entries.removeFirst(entries.count - Self.limit) }
        return entry.id
    }

    /// Records a card event for `threadID` when it is about a PR; other events are ignored.
    mutating func add(at: Date, threadID: String, event: MateEvent) {
        guard let s = Self.summary(event) else { return }
        add(at: at, threadID: threadID, number: s.number, what: s.what, via: .card)
    }

    /// Entries still waiting in the outbox for `threadID`.
    func queued(for threadID: String) -> [UUID] {
        entries.filter { $0.threadID == threadID && $0.outcome == .queued }.map(\.id)
    }

    mutating func set(_ ids: [UUID], _ outcome: Outcome) {
        guard !ids.isEmpty else { return }
        let set = Set(ids)
        for i in entries.indices where set.contains(entries[i].id) { entries[i].outcome = outcome }
    }

    /// What a card event says about its PR, e.g. (27042, "merged"); nil for events that aren't about a PR.
    static func summary(_ event: MateEvent) -> (number: Int, what: String)? {
        switch event {
        case .prOpened(let pr): return (pr.number, "opened")
        case .prMerged(let pr): return (pr.number, "merged")
        case .prReady(let pr, _): return (pr.number, "green, ready for review")
        case .prChecksFailing(let pr, _): return (pr.number, "checks failing")
        case .prChanged(let pr, _, let change):
            switch change {
            case .approved: return (pr.number, "approved")
            case .changesRequested: return (pr.number, "changes requested")
            case .queued: return (pr.number, "entered the merge queue")
            case .readyToMerge: return (pr.number, "ready to merge")
            case .closed: return (pr.number, "closed without merging")
            }
        default: return nil
        }
    }

    /// Report lines for the threads in `roles` (thread id → "captain"/"minion"), newest first, at most `max`.
    func report(roles: [String: String], now: Date, max: Int = 20) -> [String] {
        let mine = entries.filter { roles[$0.threadID] != nil }
        guard !mine.isEmpty else { return ["- none since Clawban started \(Self.ago(startedAt, now))"] }
        var out = mine.suffix(max).reversed().map { e in
            "- #\(e.number) \(e.what) → \(roles[e.threadID] ?? "?") · \(Self.ago(e.at, now)) (\(e.at.formatted(.iso8601))) · \(e.via.rawValue) · \(e.outcome.rawValue)"
        }
        if mine.count > max { out.append("- … \(mine.count - max) older") }
        return out
    }

    static func ago(_ d: Date, _ now: Date) -> String {
        let s = Swift.max(0, Int(now.timeIntervalSince(d)))
        return s < 90 ? "\(s)s ago" : s < 5400 ? "\(s / 60)m ago" : "\(s / 3600)h ago"
    }
}
