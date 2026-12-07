import Foundation

/// A card agent change the board's master thread should hear about.
enum MasterEvent: Hashable {
    case needsInput(lastMessage: String?)
    case prOpened(PullRequestRef)
    case prMerged(PullRequestRef)
    case completed(lastMessage: String?)
    case stopped(AgentStatus)
}

/// Decides which agent changes notify the master. Pure state: no I/O, so it is unit-tested directly.
///
/// - The first time a card is seen (the first poll after launch, or a new thread on the card) only records
///   a baseline, so state that already existed is never reported.
/// - While the agent's run has ended but T3 still holds the thread for background work (e.g. watching its PR),
///   "PR opened" and "finished" wait: they're reported once that work ends.
/// - Each card + transition is reported once, keyed by the thread, the kind of change, and the PR number or
///   the agent's last message (so a second question or a follow-up run is new, a repeat of the same one isn't).
struct MasterNotifications {
    private(set) var lastSeen: [UUID: CardAgent] = [:]
    private(set) var sent: Set<String> = []
    /// PRs opened while the agent was still holding for background work, reported once it ends (by PR number).
    private(set) var heldOpened: [UUID: [Int]] = [:]

    /// Record a starting point without reporting anything (e.g. an agent Clawban just started).
    mutating func setBaseline(cardID: UUID, agent: CardAgent) {
        lastSeen[cardID] = agent
    }

    mutating func forget(cardID: UUID) {
        lastSeen[cardID] = nil
        heldOpened[cardID] = nil
    }

    /// Feed the latest agent state for a card; returns the events to report (often none).
    mutating func observe(cardID: UUID, agent new: CardAgent) -> [MasterEvent] {
        defer { lastSeen[cardID] = new }
        guard let old = lastSeen[cardID], old.threadID == new.threadID else {
            heldOpened[cardID] = nil
            return []
        }

        var candidates: [(MasterEvent, String)] = []
        let key = { (kind: String, detail: String) in "\(cardID)|\(new.threadID)|\(kind)|\(detail)" }
        let msg = new.lastMessage ?? ""

        if new.needsInput && !old.needsInput {
            candidates.append((.needsInput(lastMessage: new.lastMessage), key("input", String(msg.hashValue))))
        }
        let holding = new.isBackgroundWorking
        let held = heldOpened[cardID] ?? []
        if !holding { heldOpened[cardID] = nil }
        let oldPRs = Dictionary(old.pullRequests.map { ($0.number, $0) }, uniquingKeysWith: { a, _ in a })
        for pr in new.pullRequests {
            let before = oldPRs[pr.number]
            if pr.state == "merged" && before?.state != "merged" {
                candidates.append((.prMerged(pr), key("merged", String(pr.number))))
            } else if pr.state == "open" && (before == nil || held.contains(pr.number)) {
                if holding {
                    if !held.contains(pr.number) { heldOpened[cardID, default: []].append(pr.number) }
                } else {
                    candidates.append((.prOpened(pr), key("opened", String(pr.number))))
                }
            }
        }
        if new.status.isFinishedBadly && !old.status.isFinishedBadly {
            // Including e.g. running → missing between polls without passing through an inactive state we saw.
            candidates.append((.stopped(new.status), key("stopped-\(new.status.rawValue)", String(msg.hashValue))))
        } else if old.isWorking && !new.isWorking && !new.needsInput && (new.status == .completed || new.status == .idle) {
            // The run ended and nothing holds the thread any more (e.g. it stopped watching its PR).
            candidates.append((.completed(lastMessage: new.lastMessage), key("completed", String(msg.hashValue))))
        }

        var events: [MasterEvent] = []
        for (event, k) in candidates where !sent.contains(k) {
            sent.insert(k)
            events.append(event)
        }
        return events
    }

    // MARK: Message text

    static func oneLine(_ text: String, limit: Int) -> String {
        let flat = text.split(whereSeparator: \.isNewline).joined(separator: " ")
            .replacingOccurrences(of: "\\s+", with: " ", options: .regularExpression)
            .trimmingCharacters(in: .whitespaces)
        return flat.count > limit ? String(flat.prefix(limit)) + "…" : flat
    }

    static func describe(_ event: MasterEvent) -> String {
        let quoted = { (m: String?) in m.map { " — \"\(oneLine($0, limit: 300))\"" } ?? "" }
        switch event {
        case .needsInput(let m): return "agent needs your input" + quoted(m)
        case .prOpened(let pr): return "agent opened PR #\(pr.number) \(pr.url)"
        case .prMerged(let pr): return "PR #\(pr.number) was merged"
        case .completed(let m): return "agent finished" + quoted(m)
        case .stopped(let s): return s == .missing ? "agent's thread is missing" : "agent stopped (\(s.rawValue))"
        }
    }

    /// One line per card event, e.g. `[Clawban] PLA-1 "Title": agent needs your input — "…". Card: clawban://card/<id>.`
    static func line(for card: Card, _ event: MasterEvent) -> String {
        let id = card.linearIssue.map { "\($0.identifier) " } ?? ""
        return "[Clawban] \(id)\"\(oneLine(card.title, limit: 60))\": \(describe(event)). Card: \(DeepLink.card(card.id).string)."
    }

    /// The master thread to message about this card's agent, or nil (no master, notifications off, the
    /// agent is the master itself, or the card is hands-off).
    static func masterThread(for card: Card, board: Board?, agent: CardAgent) -> String? {
        guard !card.isHandsOff, let board, board.notifiesMaster,
              let master = board.master?.threadID, master != agent.threadID else { return nil }
        return master
    }

    static func cardLabel(_ card: Card) -> String {
        card.linearIssue.map { "\($0.identifier) \(card.title)" } ?? card.title
    }

    /// macOS notification title and id prefix for an event (used for hands-off cards).
    static func userNotification(for event: MasterEvent) -> (title: String, id: String) {
        switch event {
        case .needsInput: ("Agent needs your input", "input")
        case .prOpened(let pr): ("Agent opened PR #\(pr.number)", "opened")
        case .prMerged(let pr): ("PR #\(pr.number) merged", "merged")
        case .completed: ("Agent finished", "done")
        case .stopped(let s): ("Agent stopped (\(s.rawValue))", "fail")
        }
    }

    static let replyHint = "Reply with clawban_send_to_agent, read more with clawban_read_agent."

    static func message(lines: [String]) -> String {
        lines.count == 1 ? lines[0] + " " + replyHint : (lines + [replyHint]).joined(separator: "\n")
    }
}
