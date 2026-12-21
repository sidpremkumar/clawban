import Foundation
import SQLite3

/// The board inbox's behaviour: what the minion's `clawban_tell_mate` turns into, the messages the user's answers
/// become, and when the captain hears about it. Items live on `Board.inbox` (see `InboxItem`).
enum InboxActions {
    /// Sends a message to a T3 thread: the real T3 send in the app, a fake in tests.
    typealias Send = (_ threadID: String, _ message: String) async throws -> Void

    static let summaryLimit = 120

    // MARK: Parsing

    private static let sentenceEndRegex = try! NSRegularExpression(pattern: #"[.!?](\s|$)"#)
    private static let settledItemRegex = try! NSRegularExpression(pattern: #"Re:\s*(ib-[0-9a-f]{6})"#, options: .caseInsensitive)
    private static let kindTagRegex = try! NSRegularExpression(pattern: #"^\s*\[(decision|action|fyi)\]:?\s*"#, options: .caseInsensitive)
    private static let whitespaceRegex = try! NSRegularExpression(pattern: #"\s+"#)

    /// The first sentence of `message`, flattened to one line, without markdown emphasis; at most `summaryLimit`.
    static func summary(from message: String) -> String {
        let firstPara = message.components(separatedBy: "\n\n").first { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty } ?? ""
        var flat = flatten(firstPara.replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "`", with: ""))
        while let first = flat.first, "#->*".contains(first) { flat = String(flat.dropFirst()).trimmingCharacters(in: .whitespaces) }
        let nsRange = NSRange(flat.startIndex..., in: flat)
        if let m = sentenceEndRegex.firstMatch(in: flat, range: nsRange), let end = Range(m.range, in: flat) {
            flat = String(flat[..<end.lowerBound]) + (flat[end.lowerBound] == "." ? "" : String(flat[end.lowerBound]))
        }
        return cap(flat, summaryLimit)
    }

    /// The item ids a captain's message answers: "Re: ib-1a2b3c".
    static func settledItemIDs(in message: String) -> [String] {
        guard message.contains("ib-") || message.contains("IB-") else { return [] }
        let range = NSRange(message.startIndex..., in: message)
        return settledItemRegex.matches(in: message, range: range).compactMap { m in
            Range(m.range(at: 1), in: message).map { String(message[$0]).lowercased() }
        }
    }

    /// An item's drawn page is cut at this many characters.
    static let htmlLimit = 20_000

    /// Drops a leading "[decision]", "[action]" or "[fyi]" the minion put in front of a line: the icon says it already.
    static func stripKindTag(_ text: String) -> String {
        guard text.contains("[") else { return text }
        let range = NSRange(text.startIndex..., in: text)
        return kindTagRegex.stringByReplacingMatches(in: text, range: range, withTemplate: "")
    }

    /// One line, whitespace collapsed.
    static func flatten(_ text: String) -> String {
        let range = NSRange(text.startIndex..., in: text)
        return whitespaceRegex.stringByReplacingMatches(in: text, range: range, withTemplate: " ")
            .trimmingCharacters(in: .whitespaces)
    }

    static func cap(_ text: String, _ limit: Int) -> String {
        text.count > limit ? String(text.prefix(limit - 1)).trimmingCharacters(in: .whitespaces) + "…" : text
    }

    /// `kind`: decision, action or fyi; nil when not given.
    static func kind(_ raw: Any?) throws -> InboxItem.Kind? {
        guard let raw, !(raw is NSNull) else { return nil }
        guard let s = raw as? String, let kind = InboxItem.Kind(rawValue: s.trimmingCharacters(in: .whitespaces).lowercased()) else {
            throw ToolError("`kind` must be decision, action or fyi.")
        }
        return kind
    }

    /// `options`: a list of {label, detail?} or of plain labels; nil when not given or empty.
    static func options(_ raw: Any?) throws -> [InboxItem.Option]? {
        guard let raw, !(raw is NSNull) else { return nil }
        guard let list = raw as? [Any] else { throw ToolError("`options` must be a list of {label, detail?}.") }
        let options = try list.map { entry -> InboxItem.Option in
            let label: String?, detail: String?
            if let s = entry as? String {
                label = s; detail = nil
            } else if let d = entry as? [String: Any] {
                label = d["label"] as? String; detail = d["detail"] as? String
            } else {
                label = nil; detail = nil
            }
            guard let label = label.map(flatten), !label.isEmpty else {
                throw ToolError("Each of `options` needs a `label`.")
            }
            let d = detail?.trimmingCharacters(in: .whitespacesAndNewlines)
            return InboxItem.Option(label: label, detail: d?.isEmpty == false ? d : nil)
        }
        return options.isEmpty ? nil : options
    }

    /// `pick`: the recommended option, by 0-based index or by label (case-insensitive); nil when not given.
    static func pick(_ raw: Any?, options: [InboxItem.Option]) throws -> Int? {
        guard let raw, !(raw is NSNull) else { return nil }
        guard !options.isEmpty else { throw ToolError("`pick` needs `options` to pick from.") }
        let index: Int?
        if let n = raw as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() {
            index = n.intValue
        } else if let s = (raw as? String)?.trimmingCharacters(in: .whitespaces) {
            index = Int(s) ?? options.firstIndex { $0.label.caseInsensitiveCompare(s) == .orderedSame }
        } else {
            index = nil
        }
        guard let index, options.indices.contains(index) else {
            throw ToolError("`pick` must be an option's 0-based index (0…\(options.count - 1)) or its exact label.")
        }
        return index
    }

    // MARK: Messages

    /// What the minion hears when the user answers (or dismisses) an item.
    static func answerMessage(_ item: InboxItem, answer: String, by: Responder = .user) -> String {
        switch by {
        case .user: return "[User] Re: \(item.summary) — \(answer)"
        case .mate: return "[Captain] Re: \(item.summary) — \(answer) (the captain settled this from the user's instructions; "
            + "the user hasn't seen it, and it is still theirs to change)"
        }
    }

    /// Who answered an inbox item.
    enum Responder { case user, mate }

    /// Ends the `[Inbox]` message: Clawban's note to the captain, cut from the chat's view of it (`ChatNote`).
    static let discussHintMarker = "\n\n(The user brought this from their inbox"

    /// What the captain hears when the user brings an item to talk through.
    static func discussMessage(_ item: InboxItem, card: Card?) -> String {
        var lines = ["[Inbox] \(item.summary)"]
        if let card { lines.append("Card: \(label(card)) \(DeepLink.card(card.id).string)") }
        var text = lines.joined(separator: "\n")
        let detail = item.detail.trimmingCharacters(in: .whitespacesAndNewlines)
        if !detail.isEmpty, detail != item.summary {
            let nonce = MCPFencing.randomNonce()
            text += "\n\n" + MCPFencing.instruction(nonce: nonce) + "\n" + MCPFencing.wrap(detail, nonce: nonce)
        }
        if !item.choices.isEmpty {
            text += "\n\nOptions:\n" + item.choices.enumerated().map { i, o in
                "\(i + 1). \(o.label)" + (o.detail.map { " — \($0)" } ?? "") + (item.pick == i ? " (the minion's pick)" : "")
            }.joined(separator: "\n")
        }
        return text + discussHintMarker + " (item \(item.id), from the board's minion) to talk it through with you. Help "
            + "them decide (post the short decision brief first — what it's about with a link, what happened, what's at "
            + "stake, your pick and why, and what's waiting; check the card or agent first if anything is missing — "
            + "before opening a picker); once they have, call clawban_inbox_resolve {item: \"\(item.id)\", answer} and "
            + "Clawban passes the answer to the minion.)"
    }

    /// What the captain hears when items come in and it's quiet: one line each with its id. It settles what it can
    /// and tells the user in a line or two about the rest.
    /// `resend`: the user asked to send it again (the obligations pill's Re-send inbox digest); the items aren't new.
    static func digestMessage(_ items: [InboxItem], withdrawn: [InboxItem] = [], boardID: UUID, cards: [Card],
                              resend: Bool = false) -> String {
        let nonce = (!items.isEmpty || !withdrawn.isEmpty) ? MCPFencing.randomNonce() : nil
        var parts: [String] = []
        if !items.isEmpty {
            let count = items.count == 1 ? "1 new item" : "\(items.count) new items"
            let waiting = items.count == 1 ? "1 item still waits" : "\(items.count) items still wait"
            let head = resend ? "\(waiting) for your triage (sent again; you may have seen some)." : "\(count) from the minion."
            let notice = nonce.map { "\n" + MCPFencing.instruction(nonce: $0) } ?? ""
            parts.append("[Clawban] Inbox triage: \(head)\(notice)\n" + itemLines(items, cards: cards, nonce: nonce).joined(separator: "\n")
                         + "\n\n" + MateSession.inboxTriage(inboxLink: DeepLink.inbox(boardID).string))
        }
        if !withdrawn.isEmpty {
            let notice = items.isEmpty ? (nonce.map { "\n" + MCPFencing.instruction(nonce: $0) } ?? "") : ""
            let lines = zip(withdrawn, itemLines(withdrawn, cards: cards, nonce: nonce)).map { item, line in
                let resolution = item.resolution ?? "Withdrawn by the minion"
                let rendered = nonce.map { MCPFencing.wrapInline(resolution, nonce: $0) } ?? resolution
                return line + " — " + rendered
            }
            parts.append("[Clawban] Inbox update: the minion withdrew \(withdrawn.count == 1 ? "an item" : "\(withdrawn.count) items") "
                         + "you had heard about; it's resolved, nothing is waiting on the user for it.\(notice)\n"
                         + lines.joined(separator: "\n")
                         + "\n\nNo action needed. If you told the user it was still waiting, say it's settled next time you talk; "
                         + "don't message them just for this.")
        }
        return parts.joined(separator: "\n\n")
    }

    /// The first line of `watchingMessage`.
    static let watchingMarker = "[Clawban] The user has your chat open"

    /// Asks the captain to take what it left in the Inbox to the user, who has its chat open, in its question tool.
    static func watchingMessage(_ items: [InboxItem], boardID: UUID, cards: [Card]) -> String {
        let count = items.count == 1 ? "1 Inbox item is" : "\(items.count) Inbox items are"
        let nonce = MCPFencing.randomNonce()
        return "\(watchingMarker), and \(count) still waiting on them:\n" + MCPFencing.instruction(nonce: nonce) + "\n"
            + itemLines(items, cards: cards, nonce: nonce).joined(separator: "\n")
            + "\n\nBring them up now, while they're here (if you're in the middle of something with them, finish that first). "
            + "Call `clawban_inbox_resolve` {item, hold: true} for each, post the short decision brief (read the item with "
            + "`clawban_inbox` if the summary isn't enough), then ask with your question tool (AskUserQuestion), one question "
            + "per item, several in one call. For an action only they can do, ask whether they'll do it or want you or the "
            + "minion to take the step you can. Then `clawban_inbox_resolve` {item, answer} with what they pick. "
            + "This is the only reminder for these items."
    }

    /// The first line of the inbox note Clawban appends to a message the user sends the captain. The chat hides it from
    /// the user's bubble (`MateTranscript.extractPathImages`).
    static let busyNoteMarker = "[Clawban] Also new in the Inbox"

    /// Items the captain hasn't heard about, appended to the user's message while the captain is busy, so it sees them now
    /// rather than after its turn. Empty when there are none.
    static func busyNote(_ items: [InboxItem], boardID: UUID, cards: [Card]) -> String {
        guard !items.isEmpty else { return "" }
        let lines = itemLines(items, cards: cards)
        return "\n\n\(busyNoteMarker) (from the minion; answer the user first, then triage these as usual):\n"
            + lines.joined(separator: "\n")
    }

    // MARK: Answered elsewhere

    /// One line per item: "- ib-1a2b3c [Decision] summary (PLA-1 Title clawban://card/…)".
    static func itemLines(_ items: [InboxItem], cards: [Card], nonce: String? = nil) -> [String] {
        var byID: [UUID: Card] = [:]
        byID.reserveCapacity(cards.count)
        for c in cards { byID[c.id] = c }
        return items.map { item -> String in
            let card = item.linkedCardID.flatMap { byID[$0] }
            let rawSummary = stripKindTag(item.summary)
            let rendered = nonce.map { MCPFencing.wrapInline(rawSummary, nonce: $0) } ?? rawSummary
            return "- \(item.id) [\(item.kind.label)] \(rendered)"
                + (card.map { " (\(label($0)) \(DeepLink.card($0.id).string))" } ?? "")
        }
    }

    /// At most this many items ride along with one message.
    static let answeredElsewhereLimit = 6

    /// Ends a `[Clawban]` line that carries the user's own words about a card (a message to its agent, an answer to
    /// its question): the open decisions and actions about that card, so the thread that hears them can clear what
    /// the user just answered instead of the user being asked again. Empty when there are none.
    static func answeredElsewhereHint(_ items: [InboxItem]) -> String {
        let asks = items.filter(\.isOpenAsk).prefix(answeredElsewhereLimit)
        guard !asks.isEmpty else { return "" }
        let list = asks.map { "\($0.id) [\($0.kind.label)] \"\(MateNotifications.oneLine(stripKindTag($0.summary), limit: 140))\"" }
            .joined(separator: "; ")
        return ". Still open in the Inbox about this card: \(list). If what the user just said answers or overtakes one, "
            + "clear it now with clawban_inbox_resolve {item, answer} (the board's minion: that withdraws its own item, "
            + "`answer` is why; a captain: `answer` is the user's answer, in their words), so they aren't asked again. If it "
            + "doesn't, leave it"
    }

    /// The first line of the note Clawban appends to what the user sends a captain, listing Inbox items that are still
    /// open. The chat hides it from the user's bubble (`MateTranscript.stripInboxNote`).
    static let stillOpenMarker = "[Clawban] Still open in the Inbox"

    /// Open decisions and actions a captain could settle from the user's message, appended to it: `items` (already sent
    /// for triage, or held). `ownCards` are the cards of the mission whose captain gets it, listed first. Empty when
    /// there are none.
    static func stillOpenNote(_ items: [InboxItem], cards: [Card], ownCards: Set<UUID> = []) -> String {
        let asks = items.filter(\.isOpenAsk)
        guard !asks.isEmpty else { return "" }
        let ordered = asks.filter { $0.linkedCardID.map(ownCards.contains) == true }
            + asks.filter { $0.linkedCardID.map(ownCards.contains) != true }
        return "\n\n\(stillOpenMarker) (asked by the board's minion; don't bring these up yourself. If the user's message "
            + "above answers or overtakes one, resolve it with clawban_inbox_resolve {item, answer: their answer} so they "
            + "aren't asked again):\n" + itemLines(Array(ordered.prefix(answeredElsewhereLimit)), cards: cards).joined(separator: "\n")
    }

    /// What rides along with a message the user sends `threadID` from the captain chat, and what it means for the Inbox.
    struct ComposerNote: Equatable {
        var text = ""
        /// Items the board's captain hears about for the first time (mark them digested once the send works).
        var firstTold: Set<String> = []
        /// Items the user may have just answered (the cards of the mission whose captain they wrote to).
        var spokeAbout: Set<String> = []
    }

    /// The board's captain gets the items it hasn't heard about (`busyNote`), the decisions and actions still open
    /// (`stillOpenNote`), and every mission's waiting decisions (`Missions.boardQuestionsNote`, with or without a
    /// minion); a mission's own mate gets every open decision and action, its mission's cards first, and its question
    /// cards still waiting (`Missions.questionsNote`). So whichever captain the user answers in can settle
    /// what's asked elsewhere. Other threads get nothing.
    static func composerNote(board: Board, threadID: String?, cards: [Card]) -> ComposerNote {
        guard let threadID, !threadID.isEmpty else { return ComposerNote() }
        var note = ComposerNote()
        let open = board.openInbox
        if board.mate?.threadID == threadID {
            if board.minion != nil {
                let fresh = open.filter { $0.digestedAt == nil }
                note.text = busyNote(fresh, boardID: board.id, cards: cards)
                    + stillOpenNote(open.filter { $0.digestedAt != nil }, cards: cards)
                note.firstTold = Set(fresh.map(\.id))
            }
            // Missions' decisions show on the Board tab too, so the board's captain may hear the answer.
            note.text += Missions.boardQuestionsNote(board) + Missions.continueAsksNote(board, cards: cards)
        } else if let mission = board.mission(withMateThread: threadID) {
            let own = Set(cards.filter { $0.missionID == mission.id }.map(\.id))
            note.text = stillOpenNote(open, cards: cards, ownCards: own) + Missions.questionsNote(mission)
                + Missions.continueAsksNote(board, cards: cards, only: mission.id)
            note.spokeAbout = Set(open.filter { $0.isOpenAsk && $0.linkedCardID.map(own.contains) == true }.map(\.id))
        }
        return note
    }

    /// The notes Clawban may append to a user's message, by their first line.
    static var composerNoteMarkers: [String] { [busyNoteMarker, stillOpenMarker, Missions.questionsNoteMarker, Missions.boardQuestionsNoteMarker,
                                                    Missions.continueNoteMarker] }

    static func label(_ card: Card) -> String {
        card.linearIssue.map { "\($0.identifier) \(card.title)" } ?? card.title
    }

    /// "5m", "3h", "2d".
    static func age(of item: InboxItem, now: Date) -> String {
        duration(now.timeIntervalSince(item.createdAt))
    }

    /// "5m", "3h", "2d".
    static func duration(_ seconds: TimeInterval) -> String {
        let s = max(0, seconds)
        if s < 3600 { return "\(Int(s / 60))m" }
        if s < 86_400 { return "\(Int(s / 3600))h" }
        return "\(Int(s / 86_400))d"
    }

    // MARK: Actions

    enum Failure: LocalizedError {
        case noMate
        var errorDescription: String? { "This board has no captain to talk it through with." }
    }

    /// Sends the user's answer to the board's minion as `[User] Re: …`, then resolves the item. A send that fails throws
    /// and leaves the item open. With no minion (it was removed) the item is just resolved.
    @MainActor
    static func answer(_ item: InboxItem, with answer: String, boardID: UUID, store: AppStore, send: Send,
                       by: Responder = .user) async throws {
        let text = flatten(answer)
        guard !text.isEmpty else { return }
        if let minion = store.board(boardID)?.minion {
            try await send(minion.threadID, answerMessage(item, answer: text, by: by))
        }
        store.resolveInboxItem(item.id, boardID: boardID, resolution: by == .mate ? "Captain: " + text : text)
    }

    /// Dismisses an item. The minion hears "[User] Re: <summary> — dismissed" for decisions and actions; an FYI
    /// dismisses silently.
    @MainActor
    static func dismiss(_ item: InboxItem, boardID: UUID, store: AppStore, send: Send, by: Responder = .user) async throws {
        if item.kind.needsUser, let minion = store.board(boardID)?.minion {
            try await send(minion.threadID, answerMessage(item, answer: "dismissed", by: by))
        }
        store.resolveInboxItem(item.id, boardID: boardID, resolution: by == .mate ? "Captain dismissed it" : "Dismissed")
    }

    /// Brings an item to the captain as an `[Inbox]` message, to talk it through with the user. Leaves it open, but
    /// "with the captain": out of the user's count and notifications until it is resolved.
    @MainActor
    static func discuss(_ item: InboxItem, boardID: UUID, store: AppStore, send: Send) async throws {
        guard let mate = store.board(boardID)?.mate else { throw Failure.noMate }
        let card = item.linkedCardID.flatMap { store.card($0) }
        try await send(mate.threadID, discussMessage(item, card: card))
        store.holdInboxItem(item.id, boardID: boardID)
    }

    // MARK: Lulls

    /// A thread's latest run: still going (a `queued` or `waiting` run counts), when it ended (nil: never ran, or no
    /// time), and whether it finished cleanly (`completed`, not failed/cancelled/interrupted).
    struct LatestRun: Equatable, Sendable {
        var active: Bool
        var endedAt: Date?
        var completed: Bool = true
    }

    static let activeStatuses: Set<String> = ["preparing", "queued", "starting", "running", "waiting"]
    /// How long after the user spoke elsewhere (`userSpokeAt`) or on a board without a captain before an open item notifies.
    static let notifyAnywayAfter: TimeInterval = 10 * 60

    /// Whether the captain has finished a clean run after receiving `item` (`digestedAt`) and stayed quiet for `lull`
    /// so a queued follow-up turn isn't about to start.
    static func hasMateReviewed(_ item: InboxItem, mateRun: LatestRun?, now: Date) -> Bool {
        guard item.isOpen, !item.isHeld, let digested = item.digestedAt else { return false }
        guard let run = mateRun, !run.active, run.completed, let endedAt = run.endedAt else { return false }
        return endedAt >= digested && now.timeIntervalSince(endedAt) >= lull
    }

    /// Whether the user should hear about an open decision or action now.
    /// On a board with captain triage (`hasMate == true`), never notifies until the captain has finished reviewing it
    /// (`reviewedAt != nil`). Without captain triage (`hasMate == false`), falls back to `notifyAnywayAfter`.
    /// Never within `notifyAnywayAfter` of the user saying something elsewhere that may answer it (`userSpokeAt`).
    static func shouldNotify(_ item: InboxItem, now: Date, hasMate: Bool = true) -> Bool {
        guard item.isOpen, !item.isHeld, item.kind.needsUser, item.notifiedAt == nil else { return false }
        // The user just said something that may answer it elsewhere: give the thread that heard them time to clear it.
        if let spoke = item.userSpokeAt, now.timeIntervalSince(spoke) < notifyAnywayAfter { return false }
        if hasMate { return item.reviewedAt != nil }
        return now.timeIntervalSince(item.createdAt) >= notifyAnywayAfter
    }

    /// How long the user must have had the captain's chat in view before the captain is asked to bring up what's
    /// waiting on them (`watchingMessage`).
    static let watchingFor: TimeInterval = 20

    /// Whether the captain should be asked to raise `item` with a user who has its chat open: an open decision or action
    /// it reviewed and left for them, that it isn't already holding, and that it hasn't been asked about before.
    /// Not within `notifyAnywayAfter` of the user saying something elsewhere that may answer it.
    static func shouldPresent(_ item: InboxItem, now: Date) -> Bool {
        guard item.isOpen, !item.isHeld, item.kind.needsUser, item.reviewedAt != nil, item.presentedAt == nil else { return false }
        if let spoke = item.userSpokeAt, now.timeIntervalSince(spoke) < notifyAnywayAfter { return false }
        return true
    }

    /// The items the captain may raise now: only those about the card the user has open (`selectedCardID`). Items about
    /// other cards, or about no card, wait until the user opens their card, so the captain never asks about a ticket
    /// the user isn't looking at.
    static func presentable(_ items: [InboxItem], onCard cardID: UUID?, now: Date) -> [InboxItem] {
        guard let cardID else { return [] }
        return items.filter { $0.cardID == cardID && shouldPresent($0, now: now) }
    }

    /// How long the captain must have been quiet before it gets a digest: long enough not to land mid-exchange, short
    /// enough that a new item reaches it within about half a minute.
    static let lull: TimeInterval = 15
    /// At most one digest per board this often (failed sends included).
    static let digestSpacing: TimeInterval = 60

    /// Whether the captain has been quiet long enough for a digest.
    static func isLull(_ run: LatestRun, now: Date) -> Bool {
        guard !run.active else { return false }
        return run.endedAt.map { now.timeIntervalSince($0) >= lull } ?? true
    }

    /// The thread's latest run, read read-only from T3's state database; nil when it can't be read. Never writes.
    static func latestRun(threadID: String, dbPath: String = T3Client.stateDBPath) -> LatestRun? {
        guard let lease = T3Database.acquire(dbPath) else { return nil }
        defer { lease.release() }
        let sql = """
            SELECT r.status, r.completed_at,
                   (SELECT MAX(completed_at) FROM orchestration_v2_projection_runs WHERE thread_id = ?1),
                   EXISTS(SELECT 1 FROM orchestration_v2_projection_runs WHERE thread_id = ?1
                          AND status IN ('preparing', 'queued', 'starting', 'running', 'waiting'))
            FROM orchestration_v2_projection_runs r WHERE r.thread_id = ?1 ORDER BY r.ordinal DESC LIMIT 1
            """
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(lease.db, sql, -1, &stmt, nil) == SQLITE_OK else { return nil }
        defer { sqlite3_finalize(stmt) }
        sqlite3_bind_text(stmt, 1, threadID, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        switch sqlite3_step(stmt) {
        case SQLITE_DONE: return LatestRun(active: false, endedAt: nil)
        case SQLITE_ROW:
            func text(_ i: Int32) -> String? { sqlite3_column_text(stmt, i).map { String(cString: $0) } }
            guard let status = text(0) else { return nil }
            let hasActive = sqlite3_column_int(stmt, 3) != 0
            let active = hasActive || activeStatuses.contains(status)
            let completed = !active && status == "completed"
            return LatestRun(active: active, endedAt: active ? nil : (text(1) ?? text(2)).flatMap(T3Visits.parse),
                             completed: completed)
        default: return nil
        }
    }
}
