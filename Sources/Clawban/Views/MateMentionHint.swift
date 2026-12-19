import AppKit
import SwiftUI

/// A card or mission ⌘-clicked, for the open captain chat to mention at its cursor.
struct MateMentionRequest: Equatable {
    var id = UUID()
    var cardID: UUID?
    var missionID: UUID?
    /// A GitHub PR link no card holds: the chat gets the link itself.
    var pullRequestURL: String?
    /// Words to put in as they are: a file, a line or a comment ⌘-clicked in a PR review board.
    var text: String?
    /// A ⌘-clicked part of a canvas or page, as a quote line (`CanvasPicker.quote`).
    var quote: String?
    /// The one chat that should take it (the chat the page sits in); nil for whichever chat of the board is showing.
    var chat: ObjectIdentifier?

    init(pullRequestURL: String) { self.pullRequestURL = pullRequestURL }
    init(text: String) { self.text = text }
    init(quote: String, chat: ObjectIdentifier? = nil) { self.quote = quote; self.chat = chat }
    init(cardID: UUID) { self.cardID = cardID }
    init(missionID: UUID) { self.missionID = missionID }
}

/// Whether ⌘ is held, app-wide. One monitor for the whole board; only a hovered card reads it.
@MainActor @Observable
final class CommandKey {
    static let shared = CommandKey()
    private(set) var isDown = false
    @ObservationIgnored private var monitor: Any?

    private init() {
        isDown = NSEvent.modifierFlags.contains(.command)
        monitor = NSEvent.addLocalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
            let down = event.modifierFlags.contains(.command)
            if self?.isDown != down { self?.isDown = down }
            return event
        }
        // ⌘ released while another app was in front never sends us a flagsChanged.
        NotificationCenter.default.addObserver(forName: NSApplication.didResignActiveNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { CommandKey.shared.isDown = false }
        }
    }
}

/// Holding ⌘ over a card while the captain panel is open fades in "Click to add to the chat".
struct MateMentionHint: ViewModifier {
    var active: Bool
    var cornerRadius: CGFloat = 9
    /// Lets a view that also wants to know about hover share this one tracker instead of adding a second.
    var onHoverChange: ((Bool) -> Void)? = nil
    @State private var hovering = false

    func body(content: Content) -> some View {
        // `hovering` first: cards the pointer isn't on never read the ⌘ state, so pressing ⌘ redraws one card.
        let show = active && hovering && CommandKey.shared.isDown
        return content
            .onHover { h in
                onHoverChange?(h)
                if active || !h { hovering = h }
            }
            .overlay {
                if show {
                    ZStack {
                        RoundedRectangle(cornerRadius: cornerRadius).fill(Theme.card.opacity(0.88))
                        RoundedRectangle(cornerRadius: cornerRadius).strokeBorder(Theme.accent.opacity(0.7), lineWidth: 1.5)
                        Label("Click to add to the chat", systemImage: "at")
                            .uiFont(size: 12.5, weight: .semibold)
                            .foregroundStyle(Theme.accent)
                    }
                    .allowsHitTesting(false)
                    .transition(.opacity)
                }
            }
            .animation(.easeOut(duration: 0.15), value: show)
    }
}

extension Navigator {
    /// ⌘-click on a card, mission, Linear issue or PR link (in the chat, a canvas or the inbox) with the captain panel open: mention it in
    /// the composer instead of opening it. Returns true when it did.
    @discardableResult
    static func mentionIfCommandHeld(_ url: URL, store: AppStore? = nil) -> Bool {
        guard let store = store ?? Self.store, store.matePanelOpen,
              NSEvent.modifierFlags.contains(.command) else { return false }
        guard let link = DeepLink(url: url) else {
            if let card = card(for: url, store: store) {
                mention(card.id, boardID: card.boardID, store: store)
                return true
            }
            // A PR with no card on any board: put its link in the chat so the captain can read it.
            guard PROpener.parse(url.absoluteString) != nil, let boardID = store.selectedBoardID else { return false }
            showChat(boardID: boardID, store: store)
            store.mateMentionRequest = MateMentionRequest(pullRequestURL: url.absoluteString)
            return true
        }
        switch link {
        case .card(let id), .agentChat(let id):
            guard let card = store.card(id) else { return false }
            mention(card.id, boardID: card.boardID, store: store)
        case .mission(let id):
            guard let board = store.board(containingMission: id) else { return false }
            mention(missionID: id, boardID: board.id, store: store)
        default: return false
        }
        return true
    }

    /// The card a Linear issue or GitHub PR link is about: the chat links straight to those.
    static func card(for url: URL, store: AppStore) -> Card? {
        if let issue = LinearOpener.identifier(fromURL: url.absoluteString) {
            let matches = store.data.cards.filter {
                !$0.pendingArchive && $0.linearIssue?.identifier.caseInsensitiveCompare(issue) == .orderedSame
            }
            return matches.first { $0.boardID == store.selectedBoardID } ?? matches.first
        }
        return PROpener.parse(url.absoluteString) == nil ? nil : store.cardWithPR(url.absoluteString)
    }

    /// Asks the open chat to mention the card at its cursor; the Canvas tab has no composer, so it shows the chat.
    static func mention(_ cardID: UUID, boardID: UUID, store: AppStore) {
        showChat(boardID: boardID, store: store)
        store.mateMentionRequest = MateMentionRequest(cardID: cardID)
    }

    /// The same for a mission (a ⌘-clicked mission tab or link). Missions belong to one board's captain.
    static func mention(missionID: UUID, boardID: UUID, store: AppStore) {
        showChat(boardID: boardID, store: store)
        store.mateMentionRequest = MateMentionRequest(missionID: missionID)
    }

    /// A ⌘-clicked part of a canvas shown outside a chat (the Canvas tab, a mission's blueprint): quote it in the
    /// board's captain chat.
    static func ask(quote: String, boardID: UUID, store: AppStore) {
        showChat(boardID: boardID, store: store)
        store.mateMentionRequest = MateMentionRequest(quote: quote)
    }

    /// Words ⌘-clicked outside a composer (a board link from a mission's header), put in as they are at the chat's cursor.
    static func mention(text: String, boardID: UUID, store: AppStore) {
        showChat(boardID: boardID, store: store)
        store.mateMentionRequest = MateMentionRequest(text: text)
    }

    private static func showChat(boardID: UUID, store: AppStore) {
        store.updateMatePanel(for: boardID) { $0.showComposerForMention() }
    }
}

extension AppStore {
    /// The board a mission belongs to. Reads every board, so call it from an action, not from a view body.
    func board(containingMission id: UUID) -> Board? {
        data.boards.first { $0.allMissions.contains { $0.id == id } }
    }
}
