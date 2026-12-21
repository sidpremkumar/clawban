import Foundation

/// A card agent change the board's captain thread should hear about.
enum MateEvent: Hashable {
    case needsInput(lastMessage: String?)
    /// The user answered the agent's question in T3; the text is their reply when it could be read.
    case answered(String?)
    case prOpened(PullRequestRef)
    case prMerged(PullRequestRef)
    case completed(lastMessage: String?)
    case stopped(AgentStatus)
    /// The run failed: T3's error and what to do about it. Sent by the monitor once per failure, not by `observe`.
    case failed(message: String, fix: String)
    /// A PR's checks went green and it's open and ready for someone to review. Sent from the PR cache, not by `observe`.
    case prReady(PullRequestRef, title: String?)
    /// A PR's checks started failing. Told to the captain only. Sent from the PR cache, not by `observe`.
    case prChecksFailing(PullRequestRef, title: String?)
    /// GitHub reports a review or queue change on a PR its agent isn't watching. Sent from the PR cache.
    case prChanged(PullRequestRef, title: String?, PRChange)
    /// The user messaged the card's agent themselves, not through the captain or minion (`via`: "T3", "Clawban").
    case userMessaged(String, via: String)
}

/// A change on a PR that the agent's own PR watch would otherwise be the only one to see.
enum PRChange: Hashable {
    case approved, changesRequested, queued, closed
    /// Approved, checks passing, no conflicts: someone can merge it now.
    case readyToMerge

    /// What changed between two GitHub looks at a PR. Nothing the first time a PR is seen (state that already
    /// existed isn't news). Merges are `PRChangeSet.merged`, told through `.prMerged`.
    static func between(old: PRDetails?, new: PRDetails) -> PRChangeSet {
        guard let old else { return PRChangeSet() }
        if new.state == "merged" { return PRChangeSet(merged: old.state != "merged") }
        if new.state == "closed" { return PRChangeSet(changes: old.state == "open" ? [.closed] : []) }
        guard new.state == "open" else { return PRChangeSet() }
        var out: [PRChange] = []
        if new.review == .approved && old.review != .approved { out.append(.approved) }
        if new.review == .changesRequested && old.review != .changesRequested { out.append(.changesRequested) }
        if new.inMergeQueue && !old.inMergeQueue { out.append(.queued) }
        // Approved, green and known to merge cleanly: say so once, as "ready to merge" (it covers the approval). A
        // mergeability GitHub hasn't worked out yet waits for the next look. PRs that need no review are told as green
        // and ready for review instead (`PRTransition`).
        let ready = { (d: PRDetails) in d.review == .approved && d.mergeable == .mergeable && PRWatchSnapshot(d).isReadyToMerge }
        if ready(new) && !ready(old) {
            out.removeAll { $0 == .approved }
            out.append(.readyToMerge)
        }
        return PRChangeSet(changes: out)
    }

    /// Whether the agent's thread is watching PR `number` (T3 holds it with a PR watch, e.g. "Watching PR #12").
    static func isWatched(_ number: Int, by agent: CardAgent) -> Bool {
        guard let label = agent.backgroundWork, label.hasPrefix("Watching PR") else { return false }
        let needle = "#\(number)"
        var searchStart = label.startIndex
        while let r = label.range(of: needle, range: searchStart..<label.endIndex) {
            if r.upperBound == label.endIndex || !label[r.upperBound].isASCII || !label[r.upperBound].isNumber {
                return true
            }
            searchStart = r.upperBound
        }
        return false
    }
}

struct PRChangeSet: Equatable {
    var merged = false
    var changes: [PRChange] = []
}

/// What a change in a PR's GitHub details means for the card's agent and its captain.
enum PRTransition: Equatable {
    case ready, checksFailing

    /// Open (not a draft), checks passing, and still waiting for a review: not approved, no changes requested.
    static func isReady(_ d: PRDetails) -> Bool {
        d.state == "open" && !d.isDraft && d.checks == .passing && (d.review == .reviewRequired || d.review == .none)
    }

    /// `old` is nil the first time the PR is fetched. With `baseline` set that first sighting only records state
    /// (a PR that was already green or red before Clawban started isn't news); without it, the PR is new to us
    /// and counts as a change from "nothing".
    static func between(old: PRDetails?, new: PRDetails, baseline: Bool) -> PRTransition? {
        if old == nil && baseline { return nil }
        if isReady(new) && !(old.map(isReady) ?? false) { return .ready }
        if new.state == "open" && new.checks == .failing && old?.checks != .failing { return .checksFailing }
        return nil
    }
}

/// Decides which agent changes notify the captain. Pure state: no I/O, so it is unit-tested directly.
///
/// - The first time a card is seen (the first poll after launch, or a new thread on the card) only records
///   a baseline, so state that already existed is never reported.
/// - "Finished" is reported when the run itself ends, even if T3 then holds the thread for background work (e.g.
///   watching its PR); that work ending later isn't reported again. "PR opened" waits for that work to end.
/// - Each card + transition is reported once, keyed by the thread, the kind of change, and the PR number or
///   the agent's last message (so a second question or a follow-up run is new, a repeat of the same one isn't).
struct MateNotifications {
    private(set) var lastSeen: [UUID: CardAgent] = [:]
    private var sentByCard: [UUID: Set<String>] = [:]
    /// PRs opened while the agent was still holding for background work, reported once it ends (by PR number).
    private(set) var heldOpened: [UUID: Set<Int>] = [:]

    /// Record a starting point without reporting anything (e.g. an agent Clawban just started).
    mutating func setBaseline(cardID: UUID, agent: CardAgent) {
        lastSeen[cardID] = agent
    }

    /// Claim reporting PR `number` merged for this card's thread, shared with `observe` so a merge that T3 and GitHub
    /// both report is told once. Returns false when it was already told.
    mutating func claimMerged(cardID: UUID, threadID: String, number: Int) -> Bool {
        sentByCard[cardID, default: []].insert("\(cardID)|\(threadID)|merged|\(number)").inserted
    }

    mutating func forget(cardID: UUID) {
        lastSeen[cardID] = nil
        heldOpened[cardID] = nil
        sentByCard[cardID] = nil
    }

    /// Feed the latest agent state for a card; returns the events to report (often none).
    mutating func observe(cardID: UUID, agent new: CardAgent) -> [MateEvent] {
        defer { lastSeen[cardID] = new }
        guard let old = lastSeen[cardID], old.threadID == new.threadID else {
            heldOpened[cardID] = nil
            return []
        }

        var candidates: [(MateEvent, String)] = []
        let key = { (kind: String, detail: String) in "\(cardID)|\(new.threadID)|\(kind)|\(detail)" }
        let msg = new.lastMessage ?? ""

        // Only a real request is a question for the user: T3's "waiting" alone (on CI, subagents, background work) is
        // a status update, and pinging the captain with it as "agent needs your input" had it relay every one.
        if new.awaitsUser && !old.awaitsUser {
            let dedupDetail: String
            if new.effectiveRuntime == .rex {
                dedupDetail = "\(msg)|\(new.waitingRequest ?? "")|\(new.updatedAt?.timeIntervalSince1970 ?? 0)"
            } else {
                dedupDetail = String(msg.hashValue)
            }
            candidates.append((.needsInput(lastMessage: new.lastMessage), key("input", dedupDetail)))
        }
        if old.awaitsUser && !new.awaitsUser && new.status != .failed && new.status != .missing {
            candidates.append((.answered(nil), key("answered", String(old.lastMessage?.hashValue ?? 0))))
        }
        let holding = new.isBackgroundWorking
        let held = heldOpened[cardID] ?? []
        if !holding && !held.isEmpty { heldOpened[cardID] = nil }
        if !new.pullRequests.isEmpty && (old.pullRequests != new.pullRequests || !held.isEmpty) {
            let oldPRs = Dictionary(old.pullRequests.map { ($0.number, $0) }, uniquingKeysWith: { a, _ in a })
            for pr in new.pullRequests {
                let before = oldPRs[pr.number]
                if pr.state == "merged" && before?.state != "merged" {
                    candidates.append((.prMerged(pr), key("merged", String(pr.number))))
                } else if pr.state == "open" && (before == nil || held.contains(pr.number)) {
                    if holding {
                        heldOpened[cardID, default: []].insert(pr.number)
                    } else {
                        candidates.append((.prOpened(pr), key("opened", String(pr.number))))
                    }
                }
            }
        }
        if new.status.isFinishedBadly && !old.status.isFinishedBadly && new.status != .failed {
            // Including e.g. running → missing between polls without passing through an inactive state we saw.
            candidates.append((.stopped(new.status), key("stopped-\(new.status.rawValue)", String(msg.hashValue))))
        } else if (old.status.isActive || old.isWaitingOnWork) && !new.status.isActive && !new.awaitsUser
                    && (new.status == .completed || new.status == .idle) {
            // The run ended (T3 may still hold the thread for background work; that ending isn't news). A run that
            // paused "waiting" on CI or subagents was still live, so its ending is told too.
            candidates.append((.completed(lastMessage: new.lastMessage), key("completed", String(msg.hashValue))))
        }

        guard !candidates.isEmpty else { return [] }
        var events: [MateEvent] = []
        for (event, k) in candidates {
            if sentByCard[cardID, default: []].insert(k).inserted {
                events.append(event)
            }
        }
        return events
    }

    // MARK: Message text

    /// Collapses whitespace to single spaces and caps to `limit` characters in O(limit) time without compiling a regex.
    static func oneLine(_ text: String, limit: Int) -> String {
        guard limit > 0 else { return "" }
        var out = ""
        out.reserveCapacity(min(text.utf8.count, limit + 4))
        var count = 0
        var pendingSpace = false
        for ch in text {
            if ch.isWhitespace || ch.isNewline {
                if count > 0 { pendingSpace = true }
                continue
            }
            if pendingSpace {
                if count == limit { return out + "…" }
                out.append(" ")
                count += 1
                pendingSpace = false
            }
            if count == limit { return out + "…" }
            out.append(ch)
            count += 1
        }
        return out
    }

    private static func titled(_ title: String?) -> String {
        title.flatMap { $0.isEmpty ? nil : " \"\(oneLine($0, limit: 100))\"" } ?? ""
    }

    static func describe(_ event: MateEvent, runtime: AgentRuntimeKind = .t3, nonce: String? = nil) -> String {
        let quoted = { (m: String?, limit: Int) -> String in
            guard let m else { return "" }
            let trimmed = oneLine(m, limit: limit)
            if let nonce { return " — " + MCPFencing.wrapInline(trimmed, nonce: nonce) }
            return " — \"\(trimmed)\""
        }
        switch event {
        case .needsInput(let m):
            if runtime == .rex {
                return "agent needs your input" + quoted(m, 300) + ". This is the user's to answer in Rex: do not answer it or message the agent; tell the user it is waiting"
            }
            return "agent needs your input" + quoted(m, 300) + ". If it asked the user a question, ask them it here with your "
                + "question tool (`clawban_read_agent` shows the exact questions and options), then pass on exactly what they "
                + "answer with `clawban_answer_agent`; never answer it yourself, and don't send them to T3. An approval or a "
                + "secret is theirs alone: tell them to use the card's Answer button in Clawban"
        case .answered(let reply):
            return "the user answered the agent's question" + (reply.map { " — \"\(oneLine($0, limit: 600))\"" } ?? "")
                + ". The agent has it; just note it, don't repeat it to the agent"
        case .prOpened(let pr): return "agent opened PR #\(pr.number) \(pr.url)"
        case .prMerged(let pr): return "PR #\(pr.number) was merged"
        case .completed(let m):
            let last = quoted(m, 1500)
            return "agent finished" + last + ". Its run has ended, so it is doing nothing until someone messages it. "
                + "Read it (`clawban_read_agent`) before deciding: the quote may be cut. If it ends with a plan, a proposal or "
                + "questions for the user, it is waiting on them: bring it to them as an Inbox item whose summary is the one "
                + "concrete thing they do next (\"Run terraform apply in monitoring/\"), since that line is what their "
                + "\"Your Turn\" list shows. If it stopped partway, saying what it "
                + "would do next, send it on with `clawban_send_to_agent`. Otherwise move the plan on"
        case .stopped(let s): return s == .missing ? "agent's thread is missing" : "agent stopped (\(s.rawValue))"
        case .prReady(let pr, let title):
            return "PR #\(pr.number)\(titled(title)) is green and ready for review: \(pr.url). Clawban has already told the "
                + "user, so don't notify them about it again. Look it over (`clawban_read_agent`), make sure the board "
                + "and canvas show it, and carry on with the next ready card"
        case .prChecksFailing(let pr, let title):
            return "PR #\(pr.number)\(titled(title)) has failing checks: \(pr.url). If its agent is still working it may "
                + "already be on it (`clawban_read_agent`); if it has finished or stalled, send it feedback to fix the "
                + "checks. Ask the user only if the failure is theirs to decide"
        case .prChanged(let pr, let title, let change):
            let name = "PR #\(pr.number)\(titled(title))"
            switch change {
            case .approved:
                return "\(name) was approved: \(pr.url). Its agent isn't watching the PR, so nothing will act on this "
                    + "unless you do: work out the next step (merge if the plan says so and it's not the user's call, "
                    + "or bring it to the user when merging is theirs) and update the board and canvas"
            case .changesRequested:
                return "a reviewer requested changes on \(name): \(pr.url). Its agent isn't watching the PR: read the "
                    + "review (`gh pr view \(pr.number) --comments`), then send the agent the feedback to address "
                    + "(`clawban_send_to_agent`); bring it to the user only if the review needs their judgment"
            case .queued:
                return "\(name) entered the merge queue: \(pr.url). Just note it on the board and canvas"
            case .readyToMerge:
                return "\(name) is approved with checks passing and no conflicts: ready to merge: \(pr.url). Its agent "
                    + "isn't watching the PR, so nothing will act on this unless you do: merge it if the plan says so and "
                    + "it's not the user's call, otherwise bring it to the user, and update the board and canvas"
            case .closed:
                return "\(name) was closed without merging: \(pr.url). Its agent isn't watching it. Find out whether "
                    + "that was intended (the PR's comments, the agent); if it's unclear, bring it to the user, and "
                    + "update the card"
            }
        case .userMessaged(let text, let via):
            return "the user messaged the agent directly (in \(via), not through you) — \"\(oneLine(text, limit: 600))\". "
                + "Take it as their direction for this card: update the card, plan and canvas so you aren't working "
                + "against it, and don't repeat it to the agent"
        case .failed(let m, let fix):
            let fix = fix.hasSuffix(".") ? String(fix.dropLast()) : fix
            return "agent failed" + quoted(m, 600) + ". Suggested fix: \(fix)"
        }
    }

    /// The events that end a run an asker waits on: its answer (or its question), or the run stopping or failing.
    static func endsWaitForReply(_ event: MateEvent) -> Bool {
        switch event {
        case .completed, .needsInput, .stopped, .failed: return true
        default: return false
        }
    }

    /// For the thread that messaged the agent (`clawban_send_to_agent`) while its events go to another thread (the
    /// minion, or a mission's mate): the run that followed has ended. Nil for events that don't end it, and for
    /// `.needsInput`, which already goes to the thread that talks with the user.
    static func replyForAsker(_ event: MateEvent, nonce: String? = nil) -> String? {
        switch event {
        case .completed(let m):
            let quoted: String
            if let m {
                let trimmed = oneLine(m, limit: 1500)
                quoted = nonce.map { " — " + MCPFencing.wrapInline(trimmed, nonce: $0) } ?? " — \"\(trimmed)\""
            } else {
                quoted = ""
            }
            return "agent answered the message you sent it" + quoted
                + ". You asked it, so bring the answer to the user: read it in full first (`clawban_read_agent`; the quote "
                + "may be cut). If it's still on an earlier task and hasn't got to your message, say so and wait for the "
                + "next one. The board's events still go to the minion, which handles the board side"
        case .stopped, .failed:
            return describe(event, nonce: nonce) + ". You were waiting on its answer to the message you sent it: tell the user it "
                + "didn't answer, and send it on again if it should retry"
        default:
            return nil
        }
    }

    /// Added to the events thread's line when the asker has been given the agent's answer.
    static let askerHasTheReply = " The captain sent this agent that message and has been given its answer to pass to "
        + "the user: don't put it in the Inbox; update the board and canvas if it changes anything"

    /// One line per card event, e.g. `[Clawban] PLA-1 "Title": agent needs your input — "…". Card: clawban://card/<id>.`
    static func line(for card: Card, _ event: MateEvent, nonce: String? = nil) -> String {
        line(for: card, text: describe(event, runtime: card.agent?.effectiveRuntime ?? .t3, nonce: nonce))
    }

    /// One line per card event with any untrusted external prose (agent replies, failure text, PR titles) fenced
    /// with a fresh random nonce while keeping Clawban's directives and card metadata outside the tags.
    static func fencedLine(for card: Card, _ event: MateEvent, nonce: String = MCPFencing.randomNonce()) -> String {
        line(for: card, event, nonce: nonce)
    }

    static func line(for card: Card, text: String) -> String {
        let id = card.linearIssue.map { "\($0.identifier) " } ?? ""
        return "[Clawban] \(id)\"\(oneLine(card.title, limit: 60))\": \(text). Card: \(DeepLink.card(card.id).string)."
    }

    /// The thread to message about this card's agent: the own mate of the open mission the card is a stage of, else
    /// the board's minion when it has one, else its captain. Nil when there is none, notifications are off, the board is
    /// completed, the agent is one of them, or the card is hands-off.
    static func mateThread(for card: Card, board: Board?, agent: CardAgent) -> String? {
        guard !card.isHandsOff, let board, board.notifiesMate, !board.isCompleted,
              !board.isCoordinator(agent.threadID) else { return nil }
        if let own = board.missionMate(forCard: card) { return own.threadID }
        return board.eventsThreadID
    }

    /// The thread that talks with the user about this card: its mission's own mate, else the board's captain.
    static func talkerThread(for card: Card, board: Board?) -> String? {
        guard let board else { return nil }
        return board.missionMate(forCard: card)?.threadID ?? board.mate?.threadID
    }

    static func cardLabel(_ card: Card) -> String {
        card.linearIssue.map { "\($0.identifier) \(card.title)" } ?? card.title
    }

    /// The macOS notification for a PR that just turned green and ready for review (every card, hands-off included).
    static func readyNotification(card: Card, pr: PullRequestRef, title: String?) -> (title: String, body: String) {
        let what = "#\(pr.number)" + (title.flatMap { $0.isEmpty ? nil : " " + oneLine($0, limit: 80) } ?? "")
        return ("PR ready for review", cardLabel(card) + " — " + what)
    }

    /// The macOS notifications for one look at a card's agent (`observe`'s events), for every card: hands-off only
    /// keeps the captain out, never the user. At most one says the run ended:
    /// - a PR merged: "PR #N merged" (and nothing else about the run ending);
    /// - else the run ended: "Agent opened a PR" if a PR is open, "Your turn" if it handed the work back without
    ///   one (`finishedAwaitingUser`), else "Agent finished". A PR opened mid-run is told here, not on its own.
    /// Plus "Agent needs your input" and "Agent failed". Runs cancelled, interrupted or rolled back (usually by the
    /// user) and deleted threads aren't notified.
    static func userNotifications(for events: [MateEvent], agent: CardAgent)
        -> [(title: String, id: String, detail: String?)] {
        // Only an explicit request for the user's input interrupts them. Finished runs, merged PRs, opened PRs and
        // failures stay on the board (and go to the captain).
        var out: [(title: String, id: String, detail: String?)] = []
        for event in events {
            if agent.effectiveRuntime == .rex {
                // Rex Tier 1 hooks set `status == .waiting` explicitly on permission/input requests (even without T3's
                // pendingRequestCount), so fire macOS "Agent needs your input" directly.
                if case .needsInput = event, agent.status == .waiting {
                    out.append((inputTitle(agent.waitingKind), "input", agent.waitingRequest.map { oneLine($0, limit: 120) }))
                }
            } else {
                // A run status of "waiting" alone isn't enough (T3 uses it for e.g. waiting on subagents or background
                // work): there must be an actual open request addressed to the user.
                if case .needsInput = event, agent.pendingRequestCount > 0 || agent.waitingRequest != nil {
                    out.append((inputTitle(agent.waitingKind), "input", agent.waitingRequest.map { oneLine($0, limit: 120) }))
                }
            }
        }
        return out
    }

    /// The notification's title for what the agent waits on. The body names the card and the request's title (a
    /// secret's label, never its value: Clawban never has it).
    static func inputTitle(_ kind: T3RequestKind?) -> String {
        switch kind {
        case .approval: return "Agent needs your approval"
        case .question: return "Agent has a question"
        case .secret: return "Agent needs a secret"
        case .link, nil: return "Agent needs your input"
        }
    }

    private static func lowercasedFirst(_ text: String) -> String {
        text.prefix(1).lowercased() + text.dropFirst()
    }

    static let replyHint = "Read more with clawban_read_agent; use clawban_send_to_agent only for feedback. An agent's question to the user goes to the user (your question tool), and their answer back with clawban_answer_agent: never answer it yourself. "
        + "Move the plan forward yourself; ask the user (clawban_notify_user) only when you're unsure."

    /// How a captain should work, repeated in every `clawban_board_status` so captains started before it was added follow it too.
    static let operatingReminder = "How to work: you are the user's minion. Act on your own for clear, reversible things "
        + "(plan and tighten cards, start agents on well-briefed cards, steer agents, keep the canvas current) and say what "
        + "you did. When you'd be guessing, or a step is costly or irreversible, first post a short brief in chat so the "
        + "user switching in cold can decide without opening anything else (what it's about with a link, what happened and "
        + "what you checked, what's at stake for each option including cost/risk/reversibility, your pick and why, and "
        + "what's waiting; check the card or agent first if anything is missing), call clawban_notify_user (kind question), "
        + "then ask with your question tool (AskUserQuestion: 2-4 short options, your pick first; the user can also type "
        + "their own answer) and wait for their answer. Clawban itself already notifies the user "
        + "when an agent needs their input and when a PR is green and ready for review. Report through your canvas "
        + "(clawban_canvas_publish, same id): status, what's left, diagrams. Keep chat replies short. "
        + "When you tell the user anything from an agent or a [Clawban] event, or about a ticket or a decision, "
        + "first sketch it with clawban_sketch (a flow of boxes and arrows, a compare with a column per option and your pick "
        + "marked, steps, a sticky note), shown in this chat, then reply in one or two sentences (or the short decision brief above)."

    /// `operatingReminder` for a minion: it runs the board and reaches the user through their Inbox.
    static let minionReminder = "How to work: you are this board's minion. Run it day to day on your own: handle every "
        + "[Clawban] event, plan and tighten cards, start and steer agents, keep the canvas current. You don't talk to "
        + "the user: when they need to know, decide or do something, put it in their Inbox with clawban_tell_mate, one "
        + "item per decision (kind, a one-line summary, card, options and your pick; fyi only when really worth knowing), "
        + "never your built-in question tool (nobody reads your thread). "
        + "Their answers arrive as [User] Re: … messages: act on them, and on the captain's [Captain] messages."

    /// `operatingReminder` for a captain that has a minion: it talks with the user and leaves the board to the minion.
    static let mateWithMinionReminder = "How to work: you talk with the user; the board's minion runs it day to day "
        + "and gets every [Clawban] event. Pass the user's direction to the minion with clawban_tell_minion. The minion "
        + "puts what the user needs into their Inbox, so keep your chat on what the user is discussing. For a [Clawban] "
        + "Inbox digest, tell the user briefly what's waiting; for an [Inbox] message or any decision you bring up in chat, "
        + "first post a short brief so the user switching in cold can decide without opening anything else (what it's about "
        + "with a link, what happened and what was checked, what's at stake for each option including cost/risk/reversibility, "
        + "your pick and why, and what's waiting; check the card, agent or Inbox item first if anything is missing), then ask "
        + "with your question tool (AskUserQuestion) when there are options to pick from, and clawban_inbox_resolve "
        + "with their answer (clawban_inbox lists items). Keep chat replies short. "
        + "When you tell the user anything from an agent, the minion, the Inbox or Clawban, or about a ticket or a decision, "
        + "first sketch it with clawban_sketch (a flow of boxes and arrows, a compare with a column per option and your pick "
        + "marked, steps, a sticky note), shown in this chat, then reply in one or two sentences (or the short decision brief above)."

    static func reminder(board: Board, caller: String?) -> String {
        guard board.minion != nil else { return operatingReminder }
        return caller != nil && caller == board.minion?.threadID ? minionReminder : mateWithMinionReminder
    }

    static func message(lines: [String]) -> String {
        let nonces = MCPFencing.extractNonces(in: lines)
        let notices = nonces.map { MCPFencing.instruction(nonce: $0) }
        if lines.count == 1 {
            let base = lines[0] + " " + replyHint
            guard !notices.isEmpty else { return base }
            return base + "\n" + notices.joined(separator: "\n")
        }
        return (lines + notices + [replyHint]).joined(separator: "\n")
    }
}

/// The PRs already announced as green and ready for review. An agent pushing a fix re-runs the checks (passing →
/// pending → passing), which used to announce the same PR again each time; it's the same news, so it's told once.
/// A reviewer requesting changes, or the PR closing, re-arms it: ready again after that is news.
struct ReadyAnnouncements {
    private(set) var told: Set<String> = []

    /// True the first time `url` is announced; false when it already was.
    mutating func claim(_ url: String) -> Bool { told.insert(url).inserted }

    /// Feed every look at a PR.
    mutating func saw(_ d: PRDetails) {
        if d.review == .changesRequested || d.state != "open" { told.remove(d.url) }
    }
}
