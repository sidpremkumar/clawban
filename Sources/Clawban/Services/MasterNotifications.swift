import Foundation

/// A card agent change the board's master thread should hear about.
enum MasterEvent: Hashable {
    case needsInput(lastMessage: String?)
    /// The user answered the agent's question in T3; the text is their reply when it could be read.
    case answered(String?)
    case prOpened(PullRequestRef)
    case prMerged(PullRequestRef)
    case completed(lastMessage: String?)
    case stopped(AgentStatus)
    /// The run failed: T3's error and what to do about it. Sent by the monitor once per failure, not by `observe`.
    case failed(message: String, fix: String)
}

/// Decides which agent changes notify the master. Pure state: no I/O, so it is unit-tested directly.
///
/// - The first time a card is seen (the first poll after launch, or a new thread on the card) only records
///   a baseline, so state that already existed is never reported.
/// - "Finished" is reported when the run itself ends, even if T3 then holds the thread for background work (e.g.
///   watching its PR); that work ending later isn't reported again. "PR opened" waits for that work to end.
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
        if old.needsInput && !new.needsInput && new.status != .failed && new.status != .missing {
            candidates.append((.answered(nil), key("answered", String(old.lastMessage?.hashValue ?? 0))))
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
        if new.status.isFinishedBadly && !old.status.isFinishedBadly && new.status != .failed {
            // Including e.g. running → missing between polls without passing through an inactive state we saw.
            candidates.append((.stopped(new.status), key("stopped-\(new.status.rawValue)", String(msg.hashValue))))
        } else if old.status.isActive && !new.status.isActive && !new.needsInput
                    && (new.status == .completed || new.status == .idle) {
            // The run ended (T3 may still hold the thread for background work; that ending isn't news).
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
        case .needsInput(let m):
            return "agent needs your input" + quoted(m) + ". This is the user's to answer in T3: do not answer it or message the agent; tell the user it is waiting"
        case .answered(let reply):
            return "the user answered the agent's question" + (reply.map { " — \"\(oneLine($0, limit: 600))\"" } ?? "")
                + ". The agent has it; just note it, don't repeat it to the agent"
        case .prOpened(let pr): return "agent opened PR #\(pr.number) \(pr.url)"
        case .prMerged(let pr): return "PR #\(pr.number) was merged"
        case .completed(let m): return "agent finished" + quoted(m)
        case .stopped(let s): return s == .missing ? "agent's thread is missing" : "agent stopped (\(s.rawValue))"
        case .failed(let m, let fix):
            let fix = fix.hasSuffix(".") ? String(fix.dropLast()) : fix
            return "agent failed — \"\(oneLine(m, limit: 600))\". Suggested fix: \(fix)"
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

    /// The macOS notifications for one look at a card's agent (`observe`'s events), for every card: hands-off only
    /// keeps the master out, never the user. At most one says the run ended:
    /// - a PR merged: "PR #N merged" (and nothing else about the run ending);
    /// - else the run ended: "Agent opened a PR" if a PR is open, "Your turn" if it handed the work back without
    ///   one (`finishedAwaitingUser`), else "Agent finished". A PR opened mid-run is told here, not on its own.
    /// Plus "Agent needs your input" and "Agent failed". Runs cancelled, interrupted or rolled back (usually by the
    /// user) and deleted threads aren't notified.
    static func userNotifications(for events: [MasterEvent], agent: CardAgent)
        -> [(title: String, id: String, detail: String?)] {
        var out: [(title: String, id: String, detail: String?)] = []
        var merged: [PullRequestRef] = []
        var completed = false
        for event in events {
            switch event {
            case .needsInput: out.append(("Agent needs your input", "input", nil))
            case .answered: break
            case .failed(let m, _): out.append(("Agent failed", "fail", T3Failures.summary(m)))
            case .stopped, .prOpened: break
            case .prMerged(let pr): merged.append(pr)
            case .completed: completed = true
            }
        }
        let watching = agent.isBackgroundWorking ? agent.backgroundWork.map { " · " + lowercasedFirst($0) } ?? "" : ""
        if let pr = merged.first {
            out.append((merged.count == 1 ? "PR #\(pr.number) merged" : "\(merged.count) PRs merged", "merged", nil))
        } else if completed {
            if agent.hasOpenPR {
                out.append(("Agent opened a PR" + watching, "opened", nil))
            } else if agent.finishedAwaitingUser {
                out.append(("Your turn" + watching, "done", nil))
            } else {
                out.append(("Agent finished" + watching, "done", nil))
            }
        }
        return out
    }

    private static func lowercasedFirst(_ text: String) -> String {
        text.prefix(1).lowercased() + text.dropFirst()
    }

    static let replyHint = "Read more with clawban_read_agent; use clawban_send_to_agent only for feedback, never to answer an agent's question to the user."

    static func message(lines: [String]) -> String {
        lines.count == 1 ? lines[0] + " " + replyHint : (lines + [replyHint]).joined(separator: "\n")
    }
}
