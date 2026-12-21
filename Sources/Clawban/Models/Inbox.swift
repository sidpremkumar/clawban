import Foundation

/// Something a board's minion brought to the user with `clawban_tell_mate`: a decision, an action or an FYI.
/// Open items wait in the captain panel's inbox tray until the user answers or dismisses them.
struct InboxItem: Codable, Identifiable, Hashable {
    enum Kind: String, Codable, CaseIterable {
        case decision, action, fyi

        var label: String {
            switch self {
            case .decision: return "Decision"
            case .action: return "Action"
            case .fyi: return "FYI"
            }
        }

        var symbol: String {
            switch self {
            case .decision: return "arrow.triangle.branch"
            case .action: return "hand.point.right.fill"
            case .fyi: return "info.circle"
            }
        }

        /// Decisions and actions need the user; an FYI doesn't.
        var needsUser: Bool { self != .fyi }
    }

    /// One answer the user can pick with a click.
    struct Option: Codable, Hashable {
        var label: String
        var detail: String?
    }

    /// A short id the captain can pass to `clawban_inbox_resolve`.
    var id: String = InboxItem.newID()
    var kind: Kind
    /// One line.
    var summary: String {
        didSet { if summary != oldValue { parsedLinkCardID = Self.extractCardID(detail: detail, summary: summary) } }
    }
    /// The minion's full message, markdown.
    var detail: String {
        didSet { if detail != oldValue { parsedLinkCardID = Self.extractCardID(detail: detail, summary: summary) } }
    }
    var cardID: UUID?
    /// A small HTML page (or fragment) the minion drew for the item; the tray shows it inline. Preferred over `detail`.
    var html: String?
    var options: [Option]?
    /// Index into `options` of the minion's recommendation.
    var pick: Int?
    var createdAt: Date = .now
    /// Set once the user answered or dismissed it.
    var resolvedAt: Date?
    /// What happened: the answer, or "Dismissed".
    var resolution: String?
    /// When it went out in an `[Clawban] Inbox triage` digest (or busy note) to the captain.
    var digestedAt: Date?
    /// When Clawban sent it to the captain again on its own, because the captain's run failed after it got it.
    /// Set once and never cleared: an item is sent again automatically at most one time.
    var autoResentAt: Date?
    /// When the captain finished a clean run after receiving this item and left it open for the user.
    /// Nil while the item hasn't reached the captain yet or the captain is still working on it.
    var reviewedAt: Date?
    /// When the user was notified about it (decisions and actions only, and only after the captain reviewed it).
    var notifiedAt: Date?
    /// When the user took it to the captain to talk through (or the captain raised it with them in chat). While set the
    /// item is still open, but the captain has it: it leaves the user's count and notifications until it's resolved.
    var discussedAt: Date?
    /// When Clawban last saw the user say something that may answer it somewhere else: to the agent on its card, or
    /// to the captain of the card's mission. The thread that heard them is asked to resolve it; meanwhile the user's
    /// notification waits (`InboxActions.shouldNotify`).
    var userSpokeAt: Date?
    /// Set when the minion withdrew an item the captain had already heard about (or was holding), until the captain is told
    /// in a digest. Nil for every other item, so older resolved items are never re-announced.
    var withdrawnUnheardAt: Date?
    /// When Clawban asked the captain to bring it up because the user had the captain's chat open
    /// (`InboxActions.watchingMessage`). Once per item.
    var presentedAt: Date?

    /// Cached card UUID parsed from `detail` or `summary` so `linkedCardID` is O(1). Not persisted.
    private var parsedLinkCardID: UUID?

    enum CodingKeys: String, CodingKey {
        case id, kind, summary, detail, cardID, html, options, pick, createdAt, resolvedAt, resolution
        case digestedAt, autoResentAt, reviewedAt, notifiedAt, discussedAt, userSpokeAt, withdrawnUnheardAt, presentedAt
    }

    init(
        id: String = InboxItem.newID(),
        kind: Kind,
        summary: String,
        detail: String,
        cardID: UUID? = nil,
        html: String? = nil,
        options: [Option]? = nil,
        pick: Int? = nil,
        createdAt: Date = .now,
        resolvedAt: Date? = nil,
        resolution: String? = nil,
        digestedAt: Date? = nil,
        autoResentAt: Date? = nil,
        reviewedAt: Date? = nil,
        notifiedAt: Date? = nil,
        discussedAt: Date? = nil,
        userSpokeAt: Date? = nil,
        withdrawnUnheardAt: Date? = nil,
        presentedAt: Date? = nil
    ) {
        self.id = id
        self.kind = kind
        self.summary = summary
        self.detail = detail
        self.cardID = cardID
        self.html = html
        self.options = options
        self.pick = pick
        self.createdAt = createdAt
        self.resolvedAt = resolvedAt
        self.resolution = resolution
        self.digestedAt = digestedAt
        self.autoResentAt = autoResentAt
        self.reviewedAt = reviewedAt
        self.notifiedAt = notifiedAt
        self.discussedAt = discussedAt
        self.userSpokeAt = userSpokeAt
        self.withdrawnUnheardAt = withdrawnUnheardAt
        self.presentedAt = presentedAt
        self.parsedLinkCardID = Self.extractCardID(detail: detail, summary: summary)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? InboxItem.newID()
        kind = try c.decode(Kind.self, forKey: .kind)
        summary = try c.decode(String.self, forKey: .summary)
        detail = try c.decode(String.self, forKey: .detail)
        cardID = try c.decodeIfPresent(UUID.self, forKey: .cardID)
        html = try c.decodeIfPresent(String.self, forKey: .html)
        options = try c.decodeIfPresent([Option].self, forKey: .options)
        pick = try c.decodeIfPresent(Int.self, forKey: .pick)
        createdAt = try c.decodeIfPresent(Date.self, forKey: .createdAt) ?? .now
        resolvedAt = try c.decodeIfPresent(Date.self, forKey: .resolvedAt)
        resolution = try c.decodeIfPresent(String.self, forKey: .resolution)
        digestedAt = try c.decodeIfPresent(Date.self, forKey: .digestedAt)
        autoResentAt = try c.decodeIfPresent(Date.self, forKey: .autoResentAt)
        reviewedAt = try c.decodeIfPresent(Date.self, forKey: .reviewedAt)
        notifiedAt = try c.decodeIfPresent(Date.self, forKey: .notifiedAt)
        discussedAt = try c.decodeIfPresent(Date.self, forKey: .discussedAt)
        userSpokeAt = try c.decodeIfPresent(Date.self, forKey: .userSpokeAt)
        withdrawnUnheardAt = try c.decodeIfPresent(Date.self, forKey: .withdrawnUnheardAt)
        presentedAt = try c.decodeIfPresent(Date.self, forKey: .presentedAt)
        parsedLinkCardID = Self.extractCardID(detail: detail, summary: summary)
    }

    static func == (lhs: InboxItem, rhs: InboxItem) -> Bool {
        lhs.id == rhs.id && lhs.kind == rhs.kind && lhs.summary == rhs.summary && lhs.detail == rhs.detail
            && lhs.cardID == rhs.cardID && lhs.html == rhs.html && lhs.options == rhs.options && lhs.pick == rhs.pick
            && lhs.createdAt == rhs.createdAt && lhs.resolvedAt == rhs.resolvedAt && lhs.resolution == rhs.resolution
            && lhs.digestedAt == rhs.digestedAt && lhs.autoResentAt == rhs.autoResentAt && lhs.reviewedAt == rhs.reviewedAt && lhs.notifiedAt == rhs.notifiedAt
            && lhs.discussedAt == rhs.discussedAt && lhs.userSpokeAt == rhs.userSpokeAt
            && lhs.withdrawnUnheardAt == rhs.withdrawnUnheardAt && lhs.presentedAt == rhs.presentedAt
    }

    func hash(into hasher: inout Hasher) {
        hasher.combine(id)
        hasher.combine(kind)
        hasher.combine(summary)
        hasher.combine(detail)
        hasher.combine(cardID)
        hasher.combine(html)
        hasher.combine(options)
        hasher.combine(pick)
        hasher.combine(createdAt)
        hasher.combine(resolvedAt)
        hasher.combine(resolution)
        hasher.combine(digestedAt)
        hasher.combine(autoResentAt)
        hasher.combine(reviewedAt)
        hasher.combine(notifiedAt)
        hasher.combine(discussedAt)
        hasher.combine(userSpokeAt)
        hasher.combine(withdrawnUnheardAt)
        hasher.combine(presentedAt)
    }

    private static func extractCardID(detail: String, summary: String) -> UUID? {
        if let uuid = extractCardID(in: detail) { return uuid }
        return extractCardID(in: summary)
    }

    private static func extractCardID(in text: String) -> UUID? {
        guard let r = text.range(of: "clawban://card/") else { return nil }
        let id = text[r.upperBound...].prefix(36)
        return UUID(uuidString: String(id))
    }

    /// The card it's about: `cardID`, else the first `clawban://card/<id>` link in the message (the minion often
    /// leaves `card` out and just links it).
    var linkedCardID: UUID? { cardID ?? parsedLinkCardID }

    /// The summary without a leading "[decision]" tag (older items have one).
    var displaySummary: String { InboxActions.stripKindTag(summary) }

    var isOpen: Bool { resolvedAt == nil }
    /// Open, and being talked through with the captain.
    var isHeld: Bool { resolvedAt == nil && discussedAt != nil }
    /// True once the captain finished reviewing this item (or it was already notified on an older build).
    var isReviewedByMate: Bool { reviewedAt != nil || notifiedAt != nil }
    var choices: [Option] { options ?? [] }
    /// Open and asking something of the user (a decision or an action).
    var isOpenAsk: Bool { isOpen && kind.needsUser }

    static func newID() -> String { "ib-" + String(UUID().uuidString.lowercased().prefix(6)) }
}

extension Board {
    /// Open inbox items, oldest first.
    var openInbox: [InboxItem] { (inbox ?? []).filter(\.isOpen) }
    /// Items the minion withdrew after the captain had heard about them, that the captain hasn't been told were withdrawn.
    var unheardWithdrawals: [InboxItem] { (inbox ?? []).filter { !$0.isOpen && $0.withdrawnUnheardAt != nil } }
    /// Resolved inbox items, newest first.
    var resolvedInbox: [InboxItem] {
        (inbox ?? []).filter { !$0.isOpen }.sorted { ($0.resolvedAt ?? .distantPast) > ($1.resolvedAt ?? .distantPast) }
    }
    /// Open decisions and actions about `cardID`, oldest first.
    func openAsks(aboutCard cardID: UUID) -> [InboxItem] {
        (inbox ?? []).filter { $0.isOpenAsk && $0.linkedCardID == cardID }
    }
    /// Whether open inbox items on this board wait for the captain to triage them before flagging the user.
    /// Only boards with both a captain and a minion run the Inbox triage digest loop.
    var inboxAwaitsMateReview: Bool { mate != nil && minion != nil }
    /// True when `item` is open, not held by the captain, and still waiting for the captain to finish reviewing it.
    func isPendingMateReview(_ item: InboxItem) -> Bool {
        inboxAwaitsMateReview && item.isOpen && !item.isHeld && !item.isReviewedByMate
    }
    /// True when `item` should flag the user: open, not held, a decision or action, and reviewed by the captain
    /// (or on a board that doesn't run captain triage).
    func inboxItemNeedsUser(_ item: InboxItem) -> Bool {
        item.isOpen && !item.isHeld && item.kind.needsUser && (!inboxAwaitsMateReview || item.isReviewedByMate)
    }
    /// Open items the captain doesn't have, FYIs included.
    var openInboxCount: Int { inbox?.reduce(0) { $0 + ($1.isOpen && !$1.isHeld ? 1 : 0) } ?? 0 }
    /// The sidebar's badge: the open decisions and actions the captain has reviewed and left for the user, read from
    /// the board value the row already has. FYIs and items still waiting for captain review wait without a badge.
    /// Mission decisions waiting on the user count too: they're asked in the chat as cards, not as inbox items.
    var inboxNeedsUserCount: Int {
        let inboxCount = inbox?.reduce(0) { $0 + (inboxItemNeedsUser($1) ? 1 : 0) } ?? 0
        return inboxCount + Missions.waitingAsks(on: self).reduce(0) { $0 + $1.waiting }
    }
}
