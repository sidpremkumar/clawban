import Foundation

/// Complete Board: which T3 threads it settles, what the confirmation says, and the check the sidebar shows
/// instead of the board's icon while it's completed.
enum BoardCompletion {
    /// Whether the sidebar's Completed section is folded up (it is until the user opens it).
    static let collapsedKey = "completedBoards.collapsed"
    static let checkIcon = BoardIcon.emoji("✅")

    /// The icon the sidebar row draws: a green check while the board is completed, else its own (which is kept).
    static func sidebarIcon(for board: Board) -> BoardIcon? {
        board.isCompleted ? checkIcon : board.icon
    }

    struct Plan: Equatable {
        /// The board's captain and minion threads, settled whatever they're doing.
        var coordinatorThreads: [String] = []
        /// The own mates (T3) of the board's open missions, settled with the board's captain. Reopening unsettles them.
        var missionMateThreads: [String] = []
        /// Cards whose finished agent thread gets settled.
        var cardIDs: [UUID] = []
        /// Unsettled card threads left alone: running, waiting on the user, failed, or with a PR still open.
        var skipped = 0

        var settleCount: Int { coordinatorThreads.count + missionMateThreads.count + cardIDs.count }
    }

    /// The agent is done with its work: not running or holding for background work, not waiting on the user,
    /// completed or idle, and every PR (if any) merged or closed.
    static func isFinished(_ agent: CardAgent) -> Bool {
        guard !agent.isWorking, !agent.needsInput, agent.status == .completed || agent.status == .idle else { return false }
        return agent.pullRequests.allSatisfy { $0.state == "merged" || $0.state == "closed" }
    }

    /// The T3 threads of the open missions' own mates that Clawban hasn't settled: settled when the board is
    /// completed, unsettled when it's reopened (a finished mission's mate is settled on its own, and stays so).
    static func missionMateThreads(of board: Board) -> [String] {
        board.allMissions.filter(\.isOpen).compactMap(\.mate)
            .filter { !$0.isSettled && $0.effectiveRuntime == .t3 }
            .map(\.threadID)
    }

    /// What completing `board` settles. Already-settled threads and threads T3 no longer has aren't counted.
    static func plan(board: Board, cards: [Card]) -> Plan {
        let t3Coordinators = [board.mate, board.minion]
            .compactMap { $0 }
            .filter { $0.effectiveRuntime == .t3 }
            .map(\.threadID)
        var plan = Plan(coordinatorThreads: t3Coordinators, missionMateThreads: missionMateThreads(of: board))
        for card in cards where card.boardID == board.id {
            guard let agent = card.agent, !agent.isSettled, agent.status != .missing,
                  !board.isCoordinator(agent.threadID) else { continue }
            if isFinished(agent) { plan.cardIDs.append(card.id) } else { plan.skipped += 1 }
        }
        return plan
    }

    /// The confirmation's text for completing a board.
    static func completeMessage(_ plan: Plan, runtime: AgentRuntimeKind = .t3) -> String {
        let noun = runtime == .rex ? "Rex pane" : "T3 thread"
        var parts: [String] = []
        if plan.settleCount > 0 {
            var what: [String] = []
            if !plan.coordinatorThreads.isEmpty {
                what.append(plan.coordinatorThreads.count == 1 ? "the captain" : "the captain and minion")
            }
            if !plan.missionMateThreads.isEmpty {
                let n = plan.missionMateThreads.count
                what.append(n == 1 ? "1 mission's mate" : "\(n) missions' mates")
            }
            if !plan.cardIDs.isEmpty { what.append("\(plan.cardIDs.count) finished agent\(plan.cardIDs.count == 1 ? "" : "s")") }
            parts.append("Settles \(plan.settleCount) \(noun)\(plan.settleCount == 1 ? "" : "s") (\(what.joined(separator: " and "))).")
        } else {
            parts.append("No \(noun)s to settle.")
        }
        if plan.skipped > 0 {
            parts.append("Skips \(plan.skipped) agent\(plan.skipped == 1 ? "" : "s") still running, waiting on you, failed, or with an open PR.")
        }
        parts.append("The board's captain and minion get no more updates until you reopen it. Cards stay editable.")
        return parts.joined(separator: " ")
    }
}
