import Foundation

/// Deterministic per-card retry & CI-loop circuit breaker (Track 3: D1, D5).
///
/// Counts ONLY genuinely distinct failed attempts keyed by `(runOrHeadID, normalizedFailureSignature)`:
/// - Repeated polls of the same failing PR head SHA or failed agent run count once.
/// - Ordinary coordinator steers/questions without a failure count zero.
/// - Once `bounceCount >= bounceThreshold` (3), pauses automated steering (`pausedAt = now`) and files
///   ONE deduplicated Inbox `action` item (`inboxItemID`).
/// - Resets cleanly (and auto-resolves the linked Inbox item) on passing checks (`PRChecks.passing`),
///   genuine human messages (`T3UserMessages` / Clawban chat), or explicit reset (`reset_loop: true` / UI button).
enum CardLoopGuard {
    static let bounceThreshold = 3
    static let maxSeenAttemptKeys = 24
    static let inboxSummaryPrefix = "Loop paused: "

    struct RecordOutcome: Equatable, Sendable {
        var state: CardLoopState
        /// True when this failure introduced a genuinely new attempt key and incremented `bounceCount`.
        var incremented: Bool
        /// True when this failure transitioned the card into the paused state (`!wasPaused && state.isPaused`).
        var justPaused: Bool
    }

    // MARK: Pure failure classification & normalization

    private static let status401Regex = try! NSRegularExpression(pattern: #"(?i)\b401\b"#)
    private static let isoTimestampRegex = try! NSRegularExpression(
        pattern: #"\d{4}-\d{2}-\d{2}[tT ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:[zZ]|[+-]\d{2}:?\d{2})?"#
    )
    private static let uuidRegex = try! NSRegularExpression(
        pattern: #"(?i)\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b"#
    )
    private static let hexSHARegex = try! NSRegularExpression(pattern: #"(?i)\b[0-9a-f]{7,40}\b"#)
    private static let durationRegex = try! NSRegularExpression(pattern: #"(?i)\b\d+(?:\.\d+)?(?:ms|s|m\d+s|m|h)\b"#)
    private static let whitespaceRegex = try! NSRegularExpression(pattern: #"\s+"#)

    /// Pure classifier detecting environmental blockers (`auth_expired`, `missing_exe`, `bad_args`)
    /// before falling back to `defaultKind` (`.ciLoop` or `.steerLoop`).
    static func classify(text: String?, defaultKind: CardLoopKind) -> CardLoopKind {
        guard let raw = text?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            return defaultKind
        }
        let lower = raw.lowercased()

        // 1. Auth / token expiry blockers
        if lower.contains("gh auth")
            || lower.contains("token expired")
            || lower.contains("expired token")
            || lower.contains("authentication failed")
            || lower.contains("not logged into any github hosts")
            || lower.contains("bad credentials")
            || lower.contains("unauthorized")
            || matches(status401Regex, in: raw) {
            return .authExpired
        }

        // 2. Missing executable / path blockers
        if lower.contains("command not found")
            || lower.contains("no such file")
            || lower.contains("executable not found")
            || lower.contains("not recognized as an internal or external command") {
            return .missingExe
        }

        // 3. Invalid CLI flags / arguments
        if lower.contains("unknown flag")
            || lower.contains("invalid option")
            || lower.contains("unknown option")
            || lower.contains("unrecognized option")
            || lower.contains("unrecognized arguments")
            || lower.contains("unexpected argument") {
            return .badArgs
        }

        return defaultKind
    }

    /// Normalizes volatile tokens (timestamps, UUIDs, commit SHAs, durations, extra whitespace)
    /// so repeated occurrences of the same underlying error share one stable signature.
    static func normalizeSignature(_ raw: String?, fallback: String) -> String {
        let base = raw?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard !base.isEmpty else { return fallback.lowercased() }
        var s = base.lowercased()
        s = replacing(isoTimestampRegex, in: s, with: "<ts>")
        s = replacing(uuidRegex, in: s, with: "<uuid>")
        s = replacing(hexSHARegex, in: s, with: "<sha>")
        s = replacing(durationRegex, in: s, with: "<dur>")
        s = replacing(whitespaceRegex, in: s, with: " ").trimmingCharacters(in: .whitespacesAndNewlines)
        guard !s.isEmpty else { return fallback.lowercased() }
        if s.count > 160 {
            return String(s.prefix(160)).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return s
    }

    /// Builds the deduplication key combining run/head identity and normalized failure signature.
    static func attemptKey(runOrHeadID: String, failureSignature: String) -> String {
        let cleanID = runOrHeadID.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let cleanSig = failureSignature.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return "\(cleanID)|\(cleanSig)"
    }

    /// Pure state transition for observing a failure on a card.
    /// Repeated observations with an attempt key already in `seenAttemptKeys` are ignored (`incremented == false`).
    static func recordFailure(
        current: CardLoopState?,
        runOrHeadID: String,
        failureText: String?,
        defaultKind: CardLoopKind,
        summary: String? = nil,
        now: Date = .now
    ) -> RecordOutcome {
        let kind = classify(text: failureText, defaultKind: defaultKind)
        let signature = normalizeSignature(failureText, fallback: kind.rawValue)
        let key = attemptKey(runOrHeadID: runOrHeadID, failureSignature: signature)

        var state = current ?? CardLoopState(
            kind: kind,
            bounceCount: 0,
            seenAttemptKeys: [],
            lastFailureSignature: nil,
            pausedAt: nil,
            inboxItemID: nil,
            summary: nil
        )

        if state.seenAttemptKeys.contains(key) {
            return RecordOutcome(state: state, incremented: false, justPaused: false)
        }

        state.seenAttemptKeys.append(key)
        if state.seenAttemptKeys.count > maxSeenAttemptKeys {
            state.seenAttemptKeys.removeFirst(state.seenAttemptKeys.count - maxSeenAttemptKeys)
        }
        state.bounceCount += 1
        state.lastFailureSignature = signature
        // Preserve an environmental root-cause classification if one was detected, or upgrade to a newly detected one.
        if kind.isEnvironmental || !state.kind.isEnvironmental {
            state.kind = kind
        }
        if let cleanSummary = cleanOneLine(summary ?? failureText, limit: 180) {
            state.summary = cleanSummary
        }

        let wasPaused = state.isPaused
        if !wasPaused && state.bounceCount >= bounceThreshold {
            state.pausedAt = now
        }
        return RecordOutcome(state: state, incremented: true, justPaused: !wasPaused && state.isPaused)
    }

    /// Concise refusal message returned when an automated `.mate`/`.minion` send hits a loop-paused card.
    static func pausedErrorMessage(card: Card, state: CardLoopState) -> String {
        let detail = state.summary.map { " (\($0))" } ?? ""
        return "Automated steering is paused for \"\(card.title)\" (\(state.badgeLabel))\(detail). "
            + "Resolve the underlying blocker first, or pass `reset_loop: true` to clear the circuit breaker and resume "
            + "(or click Reset Loop & Resume in Card Detail). \(DeepLink.card(card.id).markdown)"
    }

    // MARK: AppStore integration (MainActor)

    /// Records a distinct failed attempt for `cardID` in `store`, persisting `CardLoopState` and filing ONE
    /// deduplicated Inbox `action` item once `bounceCount >= bounceThreshold`.
    /// A hands-off card records nothing (returns `nil`): the gate lives here so every caller is covered, while
    /// `reset` stays ungated so a merged or green PR still clears a paused card someone is fixing by hand.
    @MainActor
    @discardableResult
    static func recordFailure(
        cardID: UUID,
        runOrHeadID: String,
        failureText: String?,
        defaultKind: CardLoopKind,
        summary: String? = nil,
        in store: AppStore,
        now: Date = .now
    ) -> RecordOutcome? {
        guard let card = store.card(cardID),
              var agent = card.agent,
              let board = store.board(card.boardID) else { return nil }
        guard CardAutomationGate.allows(.nudge, on: card) else { return nil }

        var outcome = recordFailure(
            current: agent.loopState,
            runOrHeadID: runOrHeadID,
            failureText: failureText,
            defaultKind: defaultKind,
            summary: summary,
            now: now
        )

        guard outcome.incremented else { return outcome }

        store.batch {
            if outcome.state.isPaused {
                let existingOpenID = existingOpenLoopInboxID(
                    for: card.id,
                    preferredID: outcome.state.inboxItemID,
                    in: board
                )
                if let existingOpenID {
                    outcome.state.inboxItemID = existingOpenID
                } else {
                    let item = makeInboxItem(for: card, state: outcome.state, now: now)
                    outcome.state.inboxItemID = item.id
                    store.addInboxItem(item, to: board.id)
                }
            }
            agent.loopState = outcome.state
            store.setAgent(agent, for: cardID)
        }

        return outcome
    }

    /// Resets `loopState` on `cardID` and automatically resolves its linked Inbox item (if still open).
    /// Returns `true` when an existing `loopState` was cleared.
    @MainActor
    @discardableResult
    static func reset(
        cardID: UUID,
        in store: AppStore,
        reason: String,
        at date: Date = .now
    ) -> Bool {
        guard let card = store.card(cardID),
              var agent = card.agent,
              let existing = agent.loopState else { return false }

        store.batch {
            agent.loopState = nil
            store.setAgent(agent, for: cardID)
            if let inboxID = existing.inboxItemID {
                store.resolveInboxItem(inboxID, boardID: card.boardID, resolution: reason, at: date)
            }
        }
        return true
    }

    // MARK: Helpers

    private static func existingOpenLoopInboxID(for cardID: UUID, preferredID: String?, in board: Board) -> String? {
        let items = board.inbox ?? []
        if let preferredID, items.contains(where: { $0.id == preferredID && $0.isOpen }) {
            return preferredID
        }
        return items.first(where: {
            $0.isOpen && $0.kind == .action && $0.linkedCardID == cardID && $0.summary.hasPrefix(inboxSummaryPrefix)
        })?.id
    }

    private static func makeInboxItem(for card: Card, state: CardLoopState, now: Date) -> InboxItem {
        let cardLabel = card.linearIssue?.identifier ?? card.title
        let rawSummary = "\(inboxSummaryPrefix)\(cardLabel) — \(state.badgeLabel)"
        let summary = InboxActions.cap(InboxActions.flatten(rawSummary), InboxActions.summaryLimit)
        var lines: [String] = [
            "Automated steering and nudges are paused for \(DeepLink.card(card.id).markdown) after **\(state.bounceCount)** distinct failed attempts (`\(state.kind.rawValue)`)."
        ]
        if let s = state.summary, !s.isEmpty {
            lines.append("Latest failure: \(s)")
        }
        lines.append("Open the card to fix the blocker and click **Reset Loop & Resume** (or send with `reset_loop: true`).")
        // Mark `reviewedAt = now` so circuit-breaker escalations surface to the user immediately
        // without waiting on captain triage digest polling.
        return InboxItem(
            kind: .action,
            summary: summary,
            detail: lines.joined(separator: "\n\n"),
            cardID: card.id,
            createdAt: now,
            reviewedAt: now
        )
    }

    private static func cleanOneLine(_ text: String?, limit: Int) -> String? {
        guard let text else { return nil }
        let single = text.split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
            .joined(separator: " ")
        guard !single.isEmpty else { return nil }
        return single.count > limit ? String(single.prefix(limit - 1)) + "…" : single
    }

    private static func matches(_ regex: NSRegularExpression, in text: String) -> Bool {
        let range = NSRange(text.startIndex..<text.endIndex, in: text)
        return regex.firstMatch(in: text, range: range) != nil
    }

    private static func replacing(_ regex: NSRegularExpression, in text: String, with template: String) -> String {
        let range = NSRange(text.startIndex..<text.endIndex, in: text)
        return regex.stringByReplacingMatches(in: text, range: range, withTemplate: template)
    }
}
