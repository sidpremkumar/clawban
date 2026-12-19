import Foundation
import UserNotifications

/// Where a notification comes from: the board, and who on it is asking. It's the notification's subtitle
/// ("OVH Migration › 🎯 Mission: Debezium"), so the user can tell the board's captain from a mission's mate or a card's
/// agent before opening anything, and the bar the app shows after the click names it again.
struct NotificationOrigin: Codable, Equatable {
    enum Speaker: String, Codable {
        /// The board's own mate.
        case mate
        /// A mission's mate (or the board's captain speaking for the mission).
        case mission
        /// A card's coding agent.
        case agent
        /// About a card that has no agent (or a card's PR).
        case card
        /// The board's inbox: what the minion brought the user.
        case inbox
    }

    var boardID: UUID?
    var board: String?
    var speaker: Speaker
    /// The mission's title for `.mission`; the card's short label for `.agent` and `.card`.
    var name: String?
    /// The mission a card belongs to, said before the card's agent.
    var mission: String?
    /// The card the notification is about, so the app can point at it after the click.
    var cardID: UUID?

    /// "🎯 Mission: Debezium › 🤖 Agent · PLA-1999": who is asking, without the board.
    var speakerLabel: String {
        var parts: [String] = []
        if let mission, speaker == .agent || speaker == .card { parts.append("🎯 Mission: \(mission)") }
        switch speaker {
        case .mate: parts.append("⛵ Captain")
        case .mission: parts.append("🎯 Mission" + (name.map { ": \($0)" } ?? ""))
        case .agent: parts.append("🤖 Agent" + (name.map { " · \($0)" } ?? ""))
        case .card: parts.append(name ?? "Card")
        case .inbox: parts.append("📥 Inbox")
        }
        return parts.joined(separator: " › ")
    }

    /// The notification's subtitle: the board, then who is asking.
    var subtitle: String {
        [board, speakerLabel].compactMap { $0 }.joined(separator: " › ")
    }

    /// The board's captain.
    static func mate(_ board: Board) -> NotificationOrigin {
        NotificationOrigin(boardID: board.id, board: board.name, speaker: .mate)
    }

    /// A mission's mate.
    static func mission(_ mission: Mission, on board: Board) -> NotificationOrigin {
        NotificationOrigin(boardID: board.id, board: board.name, speaker: .mission, name: short(mission.title))
    }

    /// The board's inbox.
    static func inbox(_ board: Board) -> NotificationOrigin {
        NotificationOrigin(boardID: board.id, board: board.name, speaker: .inbox)
    }

    /// A card's agent (or the card itself when it has none), under its mission when it's one of a mission's stages.
    static func card(_ card: Card, on board: Board?) -> NotificationOrigin {
        let mission = card.missionID.flatMap { id in board?.allMissions.first { $0.id == id } }
        return NotificationOrigin(boardID: card.boardID, board: board?.name, speaker: card.agent == nil ? .card : .agent,
                                  name: cardName(card), mission: mission.map { short($0.title) }, cardID: card.id)
    }

    /// The origin a notification that opens `link` has when its sender didn't say: a card's agent, a mission's mate,
    /// the board's captain or its inbox. Nil when the link's target is gone.
    @MainActor
    static func of(_ link: DeepLink, in store: AppStore) -> NotificationOrigin? {
        switch link {
        case .card(let id), .agentChat(let id):
            guard let c = store.card(id) else { return nil }
            return card(c, on: store.board(c.boardID))
        case .mission(let id):
            guard let b = store.board(containingMission: id), let m = b.allMissions.first(where: { $0.id == id }) else { return nil }
            return mission(m, on: b)
        case .mate(let id), .board(let id):
            return store.board(id).map(mate)
        case .inbox(let id):
            return store.board(id).map(inbox)
        }
    }

    /// A card's name in a subtitle: its Linear id when it has one (the title is in the body), else its title, short.
    static func cardName(_ card: Card) -> String {
        card.linearIssue?.identifier ?? short(card.title)
    }

    /// One line, at most `limit` characters.
    static func short(_ s: String, limit: Int = 40) -> String {
        let line = s.split(whereSeparator: \.isNewline).first.map(String.init) ?? s
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        return trimmed.count > limit ? String(trimmed.prefix(limit - 1)) + "…" : trimmed
    }
}

/// A Clawban notification the user clicked, read back from what it carried.
struct NotificationTap: Equatable {
    var link: DeepLink?
    /// "Your turn": the agent's T3 conversation, offered on the landing bar.
    var t3Link: String?
    var rexSession: String?
    var rexBlock: String?
    var origin: NotificationOrigin?
    var title: String

    init(link: DeepLink? = nil, t3Link: String? = nil, rexSession: String? = nil, rexBlock: String? = nil,
         origin: NotificationOrigin? = nil, title: String = "") {
        self.link = link
        self.t3Link = t3Link
        self.rexSession = rexSession
        self.rexBlock = rexBlock
        self.origin = origin
        self.title = title
    }

    init(userInfo: [AnyHashable: Any], title: String) {
        self.init(link: (userInfo["url"] as? String).flatMap(URL.init(string:)).flatMap(DeepLink.init(url:)),
                  t3Link: userInfo["t3url"] as? String,
                  rexSession: userInfo["rexSession"] as? String,
                  rexBlock: userInfo["rexBlock"] as? String,
                  origin: (userInfo["origin"] as? String).flatMap(NotificationTap.decodeOrigin),
                  title: title)
    }

    static func encodeOrigin(_ origin: NotificationOrigin) -> String? {
        (try? JSONEncoder().encode(origin)).flatMap { String(data: $0, encoding: .utf8) }
    }

    static func decodeOrigin(_ raw: String) -> NotificationOrigin? {
        raw.data(using: .utf8).flatMap { try? JSONDecoder().decode(NotificationOrigin.self, from: $0) }
    }
}

/// Where the user just arrived from a notification: the app shows a bar naming what it was and who asked, and
/// points at the card it's about, until the user dismisses it or leaves the board.
struct NotificationLanding: Equatable {
    var title: String
    var origin: NotificationOrigin?
    var boardID: UUID
    /// The card to point at on the board, if the notification is about one.
    var cardID: UUID?
    /// "Your turn": the agent's conversation in T3, for an "Open in T3" button.
    var t3Link: String?
    var at: Date = .now

    /// The bar's text: what it was, then who asked (the board is the one on show, so it's left out).
    var text: String {
        guard let who = origin?.speakerLabel, !who.isEmpty else { return title }
        return "\(title) — \(who)"
    }
}

/// A card the board should scroll to and pulse: a clicked notification's card, or one the user picked from the
/// "needs you" bar (a spotlight, which shows no notification bar).
struct CardSpotlight: Equatable {
    var cardID: UUID
    var boardID: UUID
    var at: Date = .now

    /// The card to point at: the landing's or the spotlight's, whichever came last.
    static func target(landing: NotificationLanding?, spotlight: CardSpotlight?) -> CardSpotlight? {
        let fromLanding = landing.flatMap { l in l.cardID.map { CardSpotlight(cardID: $0, boardID: l.boardID, at: l.at) } }
        guard let spotlight else { return fromLanding }
        guard let fromLanding else { return spotlight }
        return fromLanding.at > spotlight.at ? fromLanding : spotlight
    }
}

extension DeepLink {
    /// The board the link's target is on.
    @MainActor
    func boardID(in store: AppStore) -> UUID? {
        switch self {
        case .board(let id), .mate(let id), .inbox(let id): store.board(id)?.id
        case .card(let id), .agentChat(let id): store.card(id)?.boardID
        case .mission(let id): store.board(containingMission: id)?.id
        }
    }

    /// The card the link opens, if it opens one.
    var cardID: UUID? {
        switch self {
        case .card(let id), .agentChat(let id): id
        default: nil
        }
    }
}

extension Navigator {
    /// Opens what a clicked notification is about, in Clawban, and shows the bar that says why you're there.
    /// "Your turn" opens the agent's chat here (T3 is one click away on the bar) instead of leaving for T3.
    static func land(_ tap: NotificationTap) {
        guard let store, let link = destination(for: tap) else {
            if let t3 = tap.t3Link { AgentOpener.openT3Link(t3) }
            return
        }
        if openMainWindow == nil { pending = link }   // cold launch: applied again once the window shows
        guard open(link, store: store) else {
            if let t3 = tap.t3Link { AgentOpener.openT3Link(t3) }
            return
        }
        store.landing = landing(for: tap, at: link, in: store)
        if let sent = tap.link?.string { clearDelivered(url: sent) }
    }

    /// Where a click goes: the notification's link, except that "your turn" on a card opens its agent's chat.
    static func destination(for tap: NotificationTap) -> DeepLink? {
        if tap.t3Link != nil, case .card(let id)? = tap.link { return .agentChat(id) }
        return tap.link
    }

    /// The bar for a click that opened `link`; nil when its target is gone.
    static func landing(for tap: NotificationTap, at link: DeepLink, in store: AppStore) -> NotificationLanding? {
        guard let boardID = link.boardID(in: store) else { return nil }
        let origin = tap.origin ?? NotificationOrigin.of(link, in: store)
        return NotificationLanding(title: tap.title, origin: origin, boardID: boardID,
                                   cardID: origin?.cardID ?? link.cardID, t3Link: tap.t3Link)
    }

    /// Takes the other banners that open the same thing out of Notification Center: they've been seen to.
    private static func clearDelivered(url: String) {
        let center = UNUserNotificationCenter.current()
        center.getDeliveredNotifications { notes in
            let ids = notes.filter { ($0.request.content.userInfo["url"] as? String) == url }.map(\.request.identifier)
            if !ids.isEmpty { center.removeDeliveredNotifications(withIdentifiers: ids) }
        }
    }
}
