import Foundation
import Observation
import UserNotifications

/// Starts T3 Code threads for cards and keeps their status current by polling `t3 thread show`.
@MainActor
@Observable
final class AgentMonitor {
    private(set) var t3Reachable: Bool?
    private(set) var lastError: String?
    private(set) var startingCardIDs: Set<UUID> = []

    @ObservationIgnored private let store: AppStore
    @ObservationIgnored private var loop: Task<Void, Never>?
    @ObservationIgnored private var lastSlowPoll: [UUID: Date] = [:]

    init(store: AppStore) { self.store = store }

    func start() {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
        loop?.cancel()
        loop = Task { [weak self] in
            while !Task.isCancelled {
                await self?.pollOnce()
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }

    // MARK: Starting work

    static func branchName(for card: Card) -> String {
        let slug = card.title.lowercased()
            .replacingOccurrences(of: "[^a-z0-9]+", with: "-", options: .regularExpression)
            .trimmingCharacters(in: CharacterSet(charactersIn: "-"))
            .prefix(40)
        // Linear links a branch to its issue when the branch name contains the identifier.
        if let id = card.linear?.identifier { return "clawban/\(id.lowercased())-\(slug)" }
        return "clawban/\(slug)-\(card.id.uuidString.prefix(4).lowercased())"
    }

    static func prompt(for card: Card, board: Board, extra: String) -> String {
        var p = "# \(card.title)\n\n"
        if let l = card.linear { p += "Linear issue: \(l.identifier) (\(l.url))\n\n" }
        if !card.notes.isEmpty { p += card.notes + "\n\n" }
        if !extra.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { p += extra + "\n\n" }
        p += """
        ---
        You are working in your own git worktree on a fresh branch. Make the change, run the relevant \
        checks, commit, push the branch and open a pull request\
        \(card.linear.map { " whose title or description mentions \($0.identifier)" } ?? ""). \
        If something is ambiguous, ask before guessing.
        """
        return p
    }

    func startAgent(cardID: UUID, extraInstructions: String = "", useWorktree: Bool = true) async {
        guard let card = store.card(cardID), let board = store.board(card.boardID), let t3 = board.t3 else { return }
        startingCardIDs.insert(cardID)
        defer { startingCardIDs.remove(cardID) }
        let title = (card.linear.map { "\($0.identifier) " } ?? "") + card.title
        do {
            let result = try await T3Client.startThread(
                projectID: t3.projectID, title: title,
                prompt: Self.prompt(for: card, board: board, extra: extraInstructions),
                baseBranch: useWorktree ? t3.baseBranch : nil,
                branch: useWorktree ? Self.branchName(for: card) : nil)
            store.setAgent(CardAgent(threadID: result.id, link: result.link, status: .starting), for: cardID)
            lastError = nil
            if t3.autoMoveCards { advance(cardID, to: .inProgress) }
            await refresh(cardID: cardID)
        } catch {
            lastError = error.localizedDescription
        }
    }

    func send(cardID: UUID, message: String) async {
        guard let threadID = store.card(cardID)?.agent?.threadID else { return }
        do {
            try await T3Client.send(threadID: threadID, message: message)
            lastError = nil
            await refresh(cardID: cardID)
        } catch {
            lastError = error.localizedDescription
        }
    }

    func detach(cardID: UUID) {
        store.setAgent(nil, for: cardID)
    }

    // MARK: Polling

    private func shouldPoll(_ agent: CardAgent, cardID: UUID) -> Bool {
        if agent.status.isActive || agent.needsInput || agent.status == .unknown { return true }
        if agent.hasMergedPR || agent.status == .missing { return false }
        // Finished threads: check now and then for a PR being opened or merged, or a follow-up run.
        let last = lastSlowPoll[cardID] ?? .distantPast
        guard Date.now.timeIntervalSince(last) > 60 else { return false }
        lastSlowPoll[cardID] = .now
        return true
    }

    func pollOnce() async {
        let targets = store.cardsWithAgents.filter { c in c.agent.map { shouldPoll($0, cardID: c.id) } ?? false }
        for card in targets { await refresh(cardID: card.id) }
        if targets.isEmpty, t3Reachable == nil, T3Client.isInstalled {
            t3Reachable = FileManager.default.fileExists(atPath: T3Client.stateDBPath)
        }
    }

    func refresh(cardID: UUID) async {
        guard let card = store.card(cardID), let old = card.agent else { return }
        let snap: T3ThreadSnapshot
        do {
            snap = try await T3Client.show(threadID: old.threadID)
            t3Reachable = true
        } catch {
            t3Reachable = false
            lastError = error.localizedDescription
            return
        }
        guard var agent = store.card(cardID)?.agent, agent.threadID == old.threadID else { return }
        agent.status = snap.status
        agent.pendingRequestCount = snap.pendingRequestCount
        agent.link = snap.link ?? agent.link
        agent.branch = snap.branch ?? agent.branch
        agent.worktreePath = snap.worktreePath ?? agent.worktreePath
        agent.pullRequests = snap.pullRequests
        agent.lastMessage = snap.lastAssistantMessage ?? agent.lastMessage
        agent.updatedAt = snap.updatedAt
        if agent != old { store.setAgent(agent, for: cardID) }
        transitions(card: card, old: old, new: agent)
    }

    private func transitions(card: Card, old: CardAgent, new: CardAgent) {
        let autoMove = store.board(card.boardID)?.t3?.autoMoveCards == true
        let name = card.linear.map { "\($0.identifier) \(card.title)" } ?? card.title

        if new.needsInput && !old.needsInput {
            notify(title: "Agent needs your input", body: name, id: "input-\(card.id)")
        }
        if new.status.isActive, !old.status.isActive, autoMove { advance(card.id, to: .inProgress) }
        if !new.status.isActive && old.status.isActive {
            if new.status.isFinishedBadly {
                notify(title: "Agent stopped (\(new.status.rawValue))", body: name, id: "fail-\(card.id)")
            } else if !new.needsInput {
                notify(title: new.hasOpenPR ? "Agent opened a PR" : "Agent finished", body: name, id: "done-\(card.id)")
            }
        }
        if autoMove {
            if new.hasMergedPR && !old.hasMergedPR {
                advance(card.id, to: .done)
                notify(title: "PR merged", body: name, id: "merged-\(card.id)")
            } else if new.hasOpenPR && !old.hasOpenPR {
                advance(card.id, to: .review)
            }
        }
    }

    private static let roleRank: [ColumnRole: Int] = [
        .triage: 0, .backlog: 1, .todo: 2, .inProgress: 3, .review: 4, .done: 5, .canceled: 6,
    ]

    /// Move a card forward only: never pull a card back out of a column the user put it in.
    private func advance(_ cardID: UUID, to role: ColumnRole) {
        guard let card = store.card(cardID), let board = store.board(card.boardID),
              let current = board.columns.first(where: { $0.id == card.columnID }),
              (Self.roleRank[current.role] ?? 0) < (Self.roleRank[role] ?? 0) else { return }
        // Boards without a review column go straight on to the next one that exists.
        if board.column(for: role) == nil, role == .review { return }
        store.moveCard(cardID, toRole: role)
    }

    private func notify(title: String, body: String, id: String) {
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        content.sound = .default
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: id + "-\(Date.now.timeIntervalSince1970)",
                                                                     content: content, trigger: nil))
    }
}
