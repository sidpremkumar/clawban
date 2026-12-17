import Foundation

/// Something a board's minion brought to the user with `clawban_tell_mate`: a decision, an action or an FYI.
/// Open items wait in the mate panel's inbox tray until the user answers or dismisses them.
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

    /// A short id the mate can pass to `clawban_inbox_resolve`.
    var id: String = InboxItem.newID()
    var kind: Kind
    /// One line.
    var summary: String
    /// The minion's full message, markdown.
    var detail: String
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
    /// When it went out in an `[Clawban] Inbox triage` digest (or busy note) to the mate.
    var digestedAt: Date?
    /// When the mate finished a clean run after receiving this item and left it open for the user.
    /// Nil while the item hasn't reached the mate yet or the mate is still working on it.
    var reviewedAt: Date?
    /// When the user was notified about it (decisions and actions only, and only after the mate reviewed it).
    var notifiedAt: Date?
    /// When the user took it to the mate to talk through (or the mate raised it with them in chat). While set the
    /// item is still open, but the mate has it: it leaves the user's count and notifications until it's resolved.
    var discussedAt: Date?
    /// When Clawban last saw the user say something that may answer it somewhere else: to the agent on its card, or
    /// to the mate of the card's mission. The thread that heard them is asked to resolve it; meanwhile the user's
    /// notification waits (`InboxActions.shouldNotify`).
    var userSpokeAt: Date?
    /// Set when the minion withdrew an item the mate had already heard about (or was holding), until the mate is told
    /// in a digest. Nil for every other item, so older resolved items are never re-announced.
    var withdrawnUnheardAt: Date?

    /// The card it's about: `cardID`, else the first `clawban://card/<id>` link in the message (the minion often
    /// leaves `card` out and just links it).
    var linkedCardID: UUID? {
        if let cardID { return cardID }
        for text in [detail, summary] {
            guard let r = text.range(of: "clawban://card/") else { continue }
            let id = text[r.upperBound...].prefix(36)
            if let uuid = UUID(uuidString: String(id)) { return uuid }
        }
        return nil
    }

    /// The summary without a leading "[decision]" tag (older items have one).
    var displaySummary: String { InboxActions.stripKindTag(summary) }

    var isOpen: Bool { resolvedAt == nil }
    /// Open, and being talked through with the mate.
    var isHeld: Bool { resolvedAt == nil && discussedAt != nil }
    /// True once the mate finished reviewing this item (or it was already notified on an older build).
    var isReviewedByMate: Bool { reviewedAt != nil || notifiedAt != nil }
    var choices: [Option] { options ?? [] }
    /// Open and asking something of the user (a decision or an action).
    var isOpenAsk: Bool { isOpen && kind.needsUser }

    static func newID() -> String { "ib-" + String(UUID().uuidString.lowercased().prefix(6)) }
}

extension Board {
    /// Open inbox items, oldest first.
    var openInbox: [InboxItem] { (inbox ?? []).filter(\.isOpen) }
    /// Items the minion withdrew after the mate had heard about them, that the mate hasn't been told were withdrawn.
    var unheardWithdrawals: [InboxItem] { (inbox ?? []).filter { !$0.isOpen && $0.withdrawnUnheardAt != nil } }
    /// Resolved inbox items, newest first.
    var resolvedInbox: [InboxItem] {
        (inbox ?? []).filter { !$0.isOpen }.sorted { ($0.resolvedAt ?? .distantPast) > ($1.resolvedAt ?? .distantPast) }
    }
    /// Open decisions and actions about `cardID`, oldest first.
    func openAsks(aboutCard cardID: UUID) -> [InboxItem] {
        (inbox ?? []).filter { $0.isOpenAsk && $0.linkedCardID == cardID }
    }
    /// Whether open inbox items on this board wait for the mate to triage them before flagging the user.
    /// Only boards with both a mate and a minion run the Inbox triage digest loop.
    var inboxAwaitsMateReview: Bool { mate != nil && minion != nil }
    /// True when `item` is open, not held by the mate, and still waiting for the mate to finish reviewing it.
    func isPendingMateReview(_ item: InboxItem) -> Bool {
        inboxAwaitsMateReview && item.isOpen && !item.isHeld && !item.isReviewedByMate
    }
    /// True when `item` should flag the user: open, not held, a decision or action, and reviewed by the mate
    /// (or on a board that doesn't run mate triage).
    func inboxItemNeedsUser(_ item: InboxItem) -> Bool {
        item.isOpen && !item.isHeld && item.kind.needsUser && (!inboxAwaitsMateReview || item.isReviewedByMate)
    }
    /// Open items the mate doesn't have, FYIs included.
    var openInboxCount: Int { inbox?.reduce(0) { $0 + ($1.isOpen && !$1.isHeld ? 1 : 0) } ?? 0 }
    /// The sidebar's badge: the open decisions and actions the mate has reviewed and left for the user, read from
    /// the board value the row already has. FYIs and items still waiting for mate review wait without a badge.
    var inboxNeedsUserCount: Int {
        inbox?.reduce(0) { $0 + (inboxItemNeedsUser($1) ? 1 : 0) } ?? 0
    }
}
