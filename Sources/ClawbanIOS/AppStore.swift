import SwiftUI

/// The three top-level places. Missions is home: what's being built and where each stands. Inbox: everything
/// waiting on you. Board: every card in kanban columns.
enum Screen { case missions, inbox, board }

/// A screen pushed on top of the current Screen. Back pops one.
enum Route: Hashable {
    case mission(String)
    case card(String)
    case boardChat
}

/// One thing waiting on you: a card's question or review, or a mission's planning decision.
enum InboxItem: Identifiable {
    case card(WorkItem)
    case decision(Mission, AgentQuestion)

    var id: String {
        switch self {
        case .card(let item): "card-\(item.id)"
        case .decision(let mission, _): "mission-\(mission.id)"
        }
    }
}

/// All mock state for the app. There is no networking or sync yet.
@MainActor @Observable
final class AppStore {
    var boards = MockData.boards
    var missions = MockData.missions
    var currentBoardID = "clawban"
    /// The board-wide chat with the mate (not about one mission).
    var messages: [String: [ChatMessage]] = ["clawban": MockData.opening]
    /// Each mission's thread with the mate, keyed by mission ID. Seeded with its status.
    var missionChats: [String: [ChatMessage]] = [:]
    /// Each card's chat with its agent, keyed by card ID. Seeded with the agent's latest message.
    var cardChats: [String: [ChatMessage]] = [:]
    var screen: Screen = .missions
    var path: [Route] = []
    var showSwitcher = false
    var showSettings = false
    var showCanvas = false

    init() {
        for board in boards {
            for item in board.items {
                if let latest = item.latest { cardChats[item.id] = [ChatMessage(fromUser: false, text: latest)] }
            }
        }
        for mission in missions {
            missionChats[mission.id] = [ChatMessage(fromUser: false, text: mission.status)]
        }
    }

    // MARK: Reading

    var board: Board { boards.first { $0.id == currentBoardID } ?? boards[0] }
    var chat: [ChatMessage] { messages[currentBoardID] ?? [] }
    var boardMissions: [Mission] { missions.filter { $0.boardID == currentBoardID } }

    func card(_ id: String) -> WorkItem? { boards.lazy.flatMap(\.items).first { $0.id == id } }
    func mission(_ id: String) -> Mission? { missions.first { $0.id == id } }
    func mission(forCard cardID: String) -> Mission? { missions.first { $0.cardIDs.contains(cardID) } }
    func cards(of mission: Mission) -> [WorkItem] { mission.cardIDs.compactMap(card) }

    /// Cards on the current board that aren't part of any mission.
    var looseCards: [WorkItem] {
        board.items.filter { mission(forCard: $0.id) == nil }
    }

    /// Everything waiting on you on the current board: mission decisions first, then cards.
    var inbox: [InboxItem] {
        let decisions = boardMissions.compactMap { m in m.question.map { InboxItem.decision(m, $0) } }
        let cards = board.items.filter { $0.state == .waiting }.map(InboxItem.card)
        return decisions + cards
    }

    func waitingCount(of mission: Mission) -> Int {
        cards(of: mission).filter { $0.state == .waiting }.count + (mission.question == nil ? 0 : 1)
    }

    func boardName(for cardID: String) -> String {
        boards.first { $0.items.contains { $0.id == cardID } }?.name ?? ""
    }

    // MARK: Navigation

    var top: Route? { path.last }

    var openCard: WorkItem? {
        if case .card(let id) = top { return card(id) }
        return nil
    }

    var openMission: Mission? {
        if case .mission(let id) = top { return mission(id) }
        return nil
    }

    func push(_ route: Route) { withAnimation(.snappy) { path.append(route) } }
    func back() { withAnimation(.snappy) { _ = path.popLast() } }
    func open(_ item: WorkItem) { push(.card(item.id)) }
    func open(_ mission: Mission) { push(.mission(mission.id)) }

    func go(_ screen: Screen) {
        withAnimation(.snappy) {
            path = []
            self.screen = screen
        }
    }

    // MARK: Actions

    /// Message the mate in the board chat.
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

    /// Message the mate in a mission's thread.
    func send(_ text: String, toMission missionID: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        missionChats[missionID, default: []].append(ChatMessage(fromUser: true, text: trimmed))
        Task {
            try? await Task.sleep(for: .seconds(1))
            missionChats[missionID, default: []].append(
                ChatMessage(fromUser: false, text: MockData.replies.randomElement() ?? ""))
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

    /// Answer a card agent's question: the card goes back to Working.
    func answer(_ cardID: String, with choice: String) {
        update(cardID) {
            $0.question = nil
            $0.column = .working
            $0.summary = "Working on: \(choice)"
        }
        send(choice, toCard: cardID)
    }

    /// Answer the mate's planning decision for a mission: it's recorded as the next owner decision.
    func decide(_ missionID: String, with choice: String) {
        guard let i = missions.firstIndex(where: { $0.id == missionID }) else { return }
        withAnimation(.snappy) {
            missions[i].question = nil
            missions[i].decisions.append(Decision(id: "D\(missions[i].decisions.count + 1)", text: choice, byOwner: true))
            missions[i].status = "Got it. Writing the stages now; you'll approve the plan before anything is built."
        }
        missionChats[missionID, default: []].append(ChatMessage(fromUser: true, text: choice))
        missionChats[missionID, default: []].append(ChatMessage(fromUser: false, text: missions[i].status))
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
    /// then leave navigation to the rail instead of drawing their own back bar / tab picker.
    @Entry var hasSideRail = false
}
