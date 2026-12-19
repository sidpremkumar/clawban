import SwiftUI

/// What fills the main area when no card is open.
enum Screen { case yard, board }

/// All mock state for the app. There is no networking or sync yet.
@MainActor @Observable
final class AppStore {
    var boards = MockData.boards
    var currentBoardID = "clawban"
    var messages: [String: [ChatMessage]] = ["clawban": MockData.opening]
    /// Each card's chat with its agent, keyed by card ID. Seeded with the agent's latest message.
    var cardChats: [String: [ChatMessage]] = [:]
    var screen: Screen = .yard
    /// The card shown full screen (CardDetailView), if any.
    var openCardID: String?
    var showSwitcher = false
    var showSettings = false
    var showCanvas = false

    init() {
        for board in boards {
            for item in board.items {
                if let latest = item.latest { cardChats[item.id] = [ChatMessage(fromUser: false, text: latest)] }
            }
        }
    }

    var board: Board { boards.first { $0.id == currentBoardID } ?? boards[0] }
    var totalWaiting: Int { boards.reduce(0) { $0 + $1.waitingCount } }
    var chat: [ChatMessage] { messages[currentBoardID] ?? [] }

    var openCard: WorkItem? {
        guard let openCardID else { return nil }
        return boards.lazy.flatMap(\.items).first { $0.id == openCardID }
    }

    func boardName(for cardID: String) -> String {
        boards.first { $0.items.contains { $0.id == cardID } }?.name ?? ""
    }

    func open(_ item: WorkItem) {
        withAnimation(.snappy) { openCardID = item.id }
    }

    func closeCard() {
        withAnimation(.snappy) { openCardID = nil }
    }

    /// Message the mate (the board-level chat on the Yard).
    func send(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let boardID = currentBoardID
        messages[boardID, default: []].append(ChatMessage(fromUser: true, text: trimmed))
        Task {
            try? await Task.sleep(for: .seconds(1))
            messages[boardID, default: []].append(ChatMessage(fromUser: false, text: MockData.replies.randomElement() ?? ""))
        }
    }

    /// Message the agent working a card.
    func send(_ text: String, toCard cardID: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        cardChats[cardID, default: []].append(ChatMessage(fromUser: true, text: trimmed))
        Task {
            try? await Task.sleep(for: .seconds(1))
            cardChats[cardID, default: []].append(
                ChatMessage(fromUser: false, text: MockData.cardReplies.randomElement() ?? ""))
        }
    }

    /// Answer the agent's question: the card goes back to Working.
    func answer(_ cardID: String, with choice: String) {
        update(cardID) {
            $0.question = nil
            $0.column = .working
            $0.summary = "Working on: \(choice)"
        }
        send(choice, toCard: cardID)
    }

    /// Approve a card in Review: it merges and moves to Done.
    func approve(_ cardID: String) {
        update(cardID) {
            $0.column = .done
            $0.summary = "Merged."
        }
        cardChats[cardID, default: []].append(ChatMessage(fromUser: false, text: "Approved. Merging now."))
    }

    private func update(_ cardID: String, _ change: (inout WorkItem) -> Void) {
        for b in boards.indices {
            if let i = boards[b].items.firstIndex(where: { $0.id == cardID }) {
                withAnimation(.snappy) { change(&boards[b].items[i]) }
            }
        }
    }
}

extension EnvironmentValues {
    /// True when the side rail is showing (a screen with a status-bar column, like the Duo's open screen). Views
    /// then leave navigation to the rail instead of drawing their own back bar / Yard-Board picker.
    @Entry var hasSideRail = false
}
