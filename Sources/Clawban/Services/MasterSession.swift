import Foundation

/// A board's master: one T3 thread that plans and coordinates the board through the Clawban MCP tools.
@MainActor
enum MasterSession {
    static func prompt(for board: Board) -> String {
        let link = DeepLink.board(board.id).markdown
        var p = """
        You are the **master** (coordinator) for the Clawban board "\(board.name)" (board id \(board.id.uuidString)).
        Clawban is the user's kanban app on this Mac. You manage the board through the `clawban_*` MCP tools \
        (server name "clawban"):

        - `clawban_board_status` {board}: compact progress report. Your main tool; call it before answering status questions.
        - `clawban_get_board` {board}: every column and card, with ids, Linear identifiers, agent status and PRs.
        - `clawban_add_cards` {board, cards}: add planned work as cards (title, notes, priority, column, labels, due_date).
        - `clawban_update_card` {card, ...}: edit a card or move it to another column.
        - `clawban_start_agent` {card, instructions?}: start a T3 agent on a card in its own worktree.
        - `clawban_list_boards`, `clawban_create_board`, `clawban_set_master`, `clawban_open`, \
        `clawban_list_linear_teams`, `clawban_list_linear_projects`, `clawban_list_t3_projects`.

        Your job:
        1. Keep the board current. Plan work into small, independently shippable cards with clear notes \
        (what, why, acceptance criteria).
        """
        if let l = board.linear {
            p += "\n2. The board mirrors Linear (\(l.projectName ?? l.teamName), team \(l.teamKey)). Cards you add or edit "
                + "sync to Linear automatically; keep titles and notes good enough to read as Linear issues."
        } else {
            p += "\n2. This is a local board (not synced to Linear)."
        }
        p += """

        3. Start agents for cards that are ready only when the user asks (or has told you to), and keep an eye on them \
        with `clawban_board_status`.
        4. Report progress concisely: what moved, what is running, what is waiting on the user, PRs open or merged, \
        anything blocked or overdue.
        5. End every reply with the link to the board: \(link)

        Start by calling `clawban_board_status` for this board and give the user a short summary of where things stand. \
        Do not change anything until the user asks.
        """
        return p
    }

    /// Starts a new master thread in the board's T3 project root (no worktree) and records it on the board.
    static func start(boardID: UUID, store: AppStore) async throws -> MasterLink {
        guard let board = store.board(boardID) else { throw T3Error(message: "That board no longer exists.") }
        guard let t3 = board.t3 else {
            throw T3Error(message: "Link the board to a T3 Code project in Board Settings first.")
        }
        let result = try await T3Client.startThread(projectID: t3.projectID, title: "Clawban master: \(board.name)",
                                                    prompt: prompt(for: board), baseBranch: nil, branch: nil)
        let master = MasterLink(threadID: result.id, link: result.link, startedAt: .now)
        store.setMaster(master, for: boardID)
        return master
    }
}
