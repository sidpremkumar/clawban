import AppKit
import SwiftUI

/// ⌘V on the board (no text field focused) with a GitHub PR link or a Linear issue on the clipboard: opens the one
/// T3 session that has it, else opens ⌘K with the link filled in. Anything else pastes as usual.
struct PastedLinkRouter: NSViewRepresentable {
    var store: AppStore
    /// Opens ⌘K with this text in it.
    var openSearch: (String) -> Void

    func makeNSView(context: Context) -> RouterView { RouterView() }

    func updateNSView(_ view: RouterView, context: Context) {
        view.store = store
        view.openSearch = openSearch
    }

    static func dismantleNSView(_ view: RouterView, coordinator: ()) { view.removeMonitor() }

    /// What a paste does: the T3 thread to open, the card to show (no thread link), or ⌘K with the text.
    enum Action: Equatable {
        case openThread(String)
        case showCard(UUID)
        case search(String)
    }

    /// Pure, so it's testable: nil when the clipboard isn't a PR or Linear link (paste as usual).
    static func action(for text: String, cards: [Card]) -> Action? {
        guard let ref = AgentSearch.PastedReference.parse(text) else { return nil }
        let matches = AgentSearch.agentCards(for: ref, in: cards)
        if matches.count == 1, let card = matches.first {
            if let link = card.agent?.link { return .openThread(link) }
            return .showCard(card.id)
        }
        return .search(text.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    @MainActor
    final class RouterView: NSView {
        var store: AppStore?
        var openSearch: ((String) -> Void)?
        private var monitor: Any?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            removeMonitor()
            guard window != nil else { return }
            monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard let self, MainActor.assumeIsolated({ self.handle(event) }) else { return event }
                return nil
            }
        }

        func removeMonitor() {
            if let monitor { NSEvent.removeMonitor(monitor) }
            monitor = nil
        }

        /// True when the paste was handled here.
        private func handle(_ event: NSEvent) -> Bool {
            guard event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command,
                  event.charactersIgnoringModifiers?.lowercased() == "v",
                  let window, event.window === window, window.isKeyWindow, window.attachedSheet == nil,
                  !(window.firstResponder is NSText),
                  let store, let text = NSPasteboard.general.string(forType: .string),
                  let action = PastedLinkRouter.action(for: text, cards: store.cardsWithAgents) else { return false }
            switch action {
            case .openThread(let link):
                T3Client.open(link: link)
            case .showCard(let id):
                if let card = store.card(id) {
                    store.selectedBoardID = card.boardID
                    store.selectedCardID = card.id
                }
            case .search(let query):
                openSearch?(query)
            }
            return true
        }
    }
}
