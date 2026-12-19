import AppKit
import Foundation

/// `clawban://board/<id>`, `clawban://board/<id>/mate`, `clawban://board/<id>/inbox`, `clawban://card/<id>`,
/// `clawban://card/<id>/chat` and `clawban://mission/<id>`.
enum DeepLink: Equatable {
    case board(UUID)
    case mate(UUID)
    /// The board's captain panel with its inbox tray open.
    case inbox(UUID)
    case card(UUID)
    /// A card's agent chat in its board's captain panel (the card itself when the agent has no chat to show).
    case agentChat(UUID)
    /// A mission: opens its board's captain panel on the mission.
    case mission(UUID)

    static let scheme = "clawban"

    init?(url: URL) {
        guard url.scheme?.lowercased() == Self.scheme else { return nil }
        // clawban://board/<id> parses as host "board", path "/<id>".
        var parts = url.pathComponents.filter { $0 != "/" }
        if let host = url.host, !host.isEmpty { parts.insert(host, at: 0) }
        guard parts.count >= 2, let id = UUID(uuidString: parts[1]) else { return nil }
        switch parts[0].lowercased() {
        case "board":
            switch parts.count >= 3 ? parts[2].lowercased() : "" {
            case "mate", "captain", "master": self = .mate(id)  // master, mate: links from before the renames
            case "inbox": self = .inbox(id)
            default: self = .board(id)
            }
        case "card": self = parts.count >= 3 && parts[2].lowercased() == "chat" ? .agentChat(id) : .card(id)
        case "mission": self = .mission(id)
        // clawban://canvas/<board id>/<canvas id>: a canvas of a board; opening it opens the board.
        case "canvas": self = .board(id)
        default: return nil
        }
    }

    var url: URL {
        switch self {
        case .board(let id): URL(string: "clawban://board/\(id.uuidString)")!
        case .mate(let id): URL(string: "clawban://board/\(id.uuidString)/mate")!
        case .inbox(let id): URL(string: "clawban://board/\(id.uuidString)/inbox")!
        case .card(let id): URL(string: "clawban://card/\(id.uuidString)")!
        case .agentChat(let id): URL(string: "clawban://card/\(id.uuidString)/chat")!
        case .mission(let id): URL(string: "clawban://mission/\(id.uuidString)")!
        }
    }

    var string: String { url.absoluteString }

    /// What a bare link to it reads as in chat.
    var label: String {
        switch self {
        case .board: "Open board"
        case .mate: "Open captain"
        case .inbox: "Open inbox"
        case .card: "Open card"
        case .agentChat: "Open agent chat"
        case .mission: "Open mission"
        }
    }

    /// Markdown link for agents to hand back to the user.
    var markdown: String { "[Open in Clawban](\(string))" }
}

/// Applies deep links to the UI: selects the board or card and brings the main window forward.
@MainActor
enum Navigator {
    /// Set by the main window so code outside views can reopen it after it was closed.
    static var openMainWindow: (() -> Void)?
    /// The app's store, for URLs that arrive through the app delegate.
    static weak var store: AppStore?

    /// Opens a clawban:// URL. A link that arrives before the main window exists is applied once it appears.
    @discardableResult
    static func handle(_ url: URL) -> Bool {
        guard let link = DeepLink(url: url), let store else { return false }
        if openMainWindow == nil {
            // Cold launch: the window hasn't appeared yet. Select now; bring it forward when it shows.
            pending = link
        }
        return open(link, store: store)
    }

    /// A link to re-apply when the main window first appears.
    static var pending: DeepLink?

    static func mainWindowAppeared() {
        guard let link = pending, let store else { return }
        pending = nil
        open(link, store: store)
    }

    @discardableResult
    static func open(_ link: DeepLink, store: AppStore) -> Bool {
        switch link {
        case .board(let id):
            guard store.board(id) != nil else { return false }
            store.selectedBoardID = id
            store.selectedCardID = nil
        case .mate(let id):
            guard store.board(id) != nil else { return false }
            store.selectedBoardID = id
            store.selectedCardID = nil
            store.updateMatePanel(for: id) { $0.isOpen = true; $0.agentCardID = nil }
        case .inbox(let id):
            guard store.board(id) != nil else { return false }
            store.selectedBoardID = id
            store.selectedCardID = nil
            store.openMatePanel(for: id, tab: .inbox)
        case .card(let id):
            guard let card = store.card(id) else { return false }
            store.selectedBoardID = card.boardID
            store.selectedCardID = id
        case .agentChat(let id):
            guard let card = store.card(id) else { return false }
            if !store.openAgentChat(cardID: id) {
                store.selectedBoardID = card.boardID
                store.selectedCardID = id
            }
        case .mission(let id):
            // Open the mission's chat tab; the captain hears about the switch only when the user picks the tab themself.
            guard let board = store.board(containingMission: id) else { return false }
            store.selectedBoardID = board.id
            store.selectedCardID = nil
            store.openMatePanel(for: board.id, tab: .chat)
            store.updateMatePanel(for: board.id) { $0.select(missionID: id) }
        }
        bringForward()
        return true
    }

    static func bringForward() {
        let hasMain = NSApp.windows.contains { $0.isVisible && $0.canBecomeMain }
        if !hasMain { openMainWindow?() }
        NSApp.activate()
        NSApp.windows.first { $0.canBecomeMain && $0.isVisible }?.makeKeyAndOrderFront(nil)
        // openWindow presents asynchronously: raise it once it exists.
        if !hasMain {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                NSApp.activate()
                NSApp.windows.first { $0.canBecomeMain && $0.isVisible }?.makeKeyAndOrderFront(nil)
            }
        }
    }
}
