import Foundation

/// Importing one Linear issue as a card, on any board.
///
/// On a Linear board of the issue's team the card links through `Card.linear` and syncs like a pulled issue.
/// On a personal board it links through `Card.importedFrom`, which nothing syncs: edits stay local and
/// deleting the card never archives the issue.
enum LinearImport {
    enum Outcome {
        case added(Card)
        /// The issue was already on the board; nothing was added.
        case existing(Card)

        var card: Card {
            switch self {
            case .added(let c), .existing(let c): c
            }
        }
    }

    /// Notes on a personal board are cut to this many characters; the full text stays in Linear.
    static let notesLimit = 4000

    /// An issue identifier ("ENG-123", any case) from an identifier or a Linear issue URL; nil for anything
    /// else (treated as search text).
    static func parseReference(_ input: String) -> String? {
        let raw = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty else { return nil }
        if let id = identifier(raw) { return id }
        // https://linear.app/<workspace>/issue/ENG-123/optional-slug (scheme optional).
        let withScheme = raw.contains("://") ? raw : "https://" + raw
        guard let url = URL(string: withScheme), let host = url.host?.lowercased(),
              host == "linear.app" || host.hasSuffix(".linear.app") else { return nil }
        let parts = url.pathComponents.filter { $0 != "/" }
        guard let i = parts.firstIndex(of: "issue"), i + 1 < parts.count else { return nil }
        return identifier(parts[i + 1])
    }

    private static func identifier(_ s: String) -> String? {
        guard s.range(of: #"^[A-Za-z][A-Za-z0-9_]{0,9}-[0-9]+$"#, options: .regularExpression) != nil else { return nil }
        return s.uppercased()
    }

    /// The issue's description as card notes, cut to `limit` characters (at a line or word break) with a pointer
    /// to the full text.
    static func notes(_ description: String?, url: String, limit: Int = notesLimit) -> String {
        let text = (description ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard text.count > limit else { return text }
        let head = text.prefix(limit)
        let cut = head.lastIndex(of: "\n") ?? head.lastIndex(of: " ")
        let kept = cut.map { head[..<$0] }.flatMap { $0.count > limit / 2 ? $0 : nil } ?? head
        return kept.trimmingCharacters(in: .whitespacesAndNewlines) + "\n\n… (cut short; the full description is in Linear: \(url))"
    }

    /// A new card for `issue` on `board`, in `columnID` (else the board's To Do column). On a Linear board the issue
    /// must be in the board's team (and project, if it has one), and the card goes to the column of the issue's state.
    static func card(from issue: LinearIssueDetail, board: Board, columnID: UUID?, sortOrder: Double) throws -> Card {
        let link = CardLinear(issueID: issue.id, identifier: issue.identifier, url: issue.url,
                              remoteUpdatedAt: LinearDates.parse(issue.updatedAt))
        let requested = columnID.flatMap { id in board.columns.first { $0.id == id }?.id }
        let fallback = requested ?? board.column(for: .todo)?.id ?? board.columns.first(where: { !$0.hidden })?.id
            ?? board.columns.first?.id
        var card: Card
        if let team = board.linear {
            guard team.teamID == issue.team.id else {
                throw LinearError(message: "\(issue.identifier) is in team \(issue.team.name), but this board syncs \(team.teamName). "
                                  + "Import it onto a \(issue.team.name) board or a personal board.")
            }
            if let projectID = team.projectID, issue.project?.id != projectID {
                throw LinearError(message: "\(issue.identifier) isn't in this board's project (\(team.projectName ?? "its project")), "
                                  + "so the next sync would drop it. Add it to the project in Linear, or import it onto a personal board.")
            }
            let stateColumn = board.columns.first { $0.linearStateID == issue.state.id }?.id
            guard let column = stateColumn ?? fallback else { throw noColumns(board) }
            // Full description: a later push sends the notes back to Linear, so they must not be cut.
            card = Card(boardID: board.id, columnID: column, title: issue.title, notes: issue.description ?? "")
            card.linear = link
        } else {
            guard let column = fallback else { throw noColumns(board) }
            card = Card(boardID: board.id, columnID: column, title: issue.title, notes: notes(issue.description, url: issue.url))
            card.importedFrom = link
        }
        card.priority = Priority(rawValue: issue.priority) ?? .none
        card.labels = issue.labelNames
        card.sortOrder = sortOrder
        return card
    }

    private static func noColumns(_ board: Board) -> LinearError {
        LinearError(message: "Board \"\(board.name)\" has no columns yet.")
    }
}
