import SwiftUI

/// All mock state for the app. There is no networking or sync yet.
@MainActor @Observable
final class AppStore {
    var boards = MockData.boards
    var currentBoardID = "clawban"
    var messages: [String: [ChatMessage]] = ["clawban": MockData.opening]
    var showSwitcher = false
    var showSettings = false
    var showCanvas = false
    var selectedItem: WorkItem?

    var board: Board { boards.first { $0.id == currentBoardID } ?? boards[0] }
    var totalWaiting: Int { boards.reduce(0) { $0 + $1.waitingCount } }
    var chat: [ChatMessage] { messages[currentBoardID] ?? [] }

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

    func answer(_ item: WorkItem) {
        for i in boards.indices {
            boards[i].items.removeAll { $0.id == item.id }
        }
        selectedItem = nil
    }
}
