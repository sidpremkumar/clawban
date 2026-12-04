import Foundation

/// Staged boards for `-demo` runs: every card state the board can show.
@MainActor
enum DemoData {
    static func load(into store: AppStore) {
        var project = Board(name: "Trailhead", symbol: "leaf", columns: Board.projectColumns())
        project.t3 = T3Link(projectID: "demo", projectTitle: "trailhead", workspaceRoot: "~/code/trailhead", baseBranch: "main")
        let col = Dictionary(uniqueKeysWithValues: project.columns.map { ($0.role, $0.id) })

        func card(_ title: String, _ role: ColumnRole, id: Int, priority: Priority = .none, labels: [String] = [],
                  notes: String = "", due: Int? = nil, agent: CardAgent? = nil) -> Card {
            Card(boardID: project.id, columnID: col[role]!, title: title, notes: notes, priority: priority,
                 dueDate: due.map { Calendar.current.date(byAdding: .day, value: $0, to: .now)! }, labels: labels,
                 sortOrder: Double(id),
                 linear: CardLinear(issueID: "demo-\(id)", identifier: "TRL-\(id)", url: "https://linear.app/demo/issue/TRL-\(id)"),
                 agent: agent)
        }
        func agent(_ status: AgentStatus, ago: TimeInterval, pending: Int = 0, prs: [PullRequestRef] = []) -> CardAgent {
            CardAgent(threadID: UUID().uuidString, link: nil, status: status, pendingRequestCount: pending,
                      branch: "clawban/trl", pullRequests: prs, startedAt: .now.addingTimeInterval(-ago),
                      updatedAt: .now.addingTimeInterval(-ago / 3))
        }
        let pr = { (n: Int, s: String) in PullRequestRef(number: n, url: "https://github.com/demo/trailhead/pull/\(n)", state: s) }

        var chores = Board(name: "Chores", symbol: "house", columns: Board.personalColumns())
        let cc = chores.columns.map(\.id)
        chores.sortOrder = 0
        project.sortOrder = 1

        store.syncMutate { data in
            data.boards = [chores, project]
            data.cards = [
                card("Share a trip by read-only link", .backlog, id: 11, priority: .medium, labels: ["feature"]),
                card("Offline mode for saved trails", .backlog, id: 12, priority: .low, labels: ["feature", "large"]),
                card("Write the setup guide", .backlog, id: 13, labels: ["docs"]),
                card("Trip planner: dates, group and route", .todo, id: 9, priority: .high, labels: ["feature"],
                     notes: "Let people plan a trip with dates, a group and a route.", due: 3),
                card("Packing checklist per trip", .todo, id: 10, priority: .medium, labels: ["feature"]),
                card("Weather forecast for the trip dates", .inProgress, id: 7, priority: .medium, labels: ["feature"],
                     agent: agent(.running, ago: 74)),
                card("Ask before deleting a trip", .inProgress, id: 14, labels: ["feature", "small"],
                     agent: agent(.waiting, ago: 300, pending: 1, prs: [pr(37, "open"), pr(38, "open")])),
                card("Trail page with an elevation chart", .review, id: 4, priority: .medium, labels: ["feature"],
                     agent: agent(.completed, ago: 900, prs: [pr(31, "open")])),
                card("Trail search with filters and saved queries", .review, id: 15, priority: .high, labels: ["feature", "large"],
                     agent: agent(.completed, ago: 2400, prs: [pr(36, "open"), pr(35, "open"), pr(34, "open"), pr(32, "merged")])),
                card("Save trails to a wishlist", .review, id: 8, labels: ["feature"], due: -1,
                     agent: agent(.failed, ago: 1200)),
                card("Fix map tiles flickering on zoom", .done, id: 6, priority: .urgent, labels: ["bug"],
                     agent: agent(.completed, ago: 3600, prs: [pr(27, "merged")])),
                card("Sign in with email links", .done, id: 5, labels: ["feature"],
                     agent: agent(.completed, ago: 5400, prs: [pr(25, "merged")])),
                Card(boardID: chores.id, columnID: cc[0], title: "Take out recycling", sortOrder: 0),
                Card(boardID: chores.id, columnID: cc[0], title: "Renew car registration", priority: .high,
                     dueDate: Calendar.current.date(byAdding: .day, value: 2, to: .now), sortOrder: 1),
                Card(boardID: chores.id, columnID: cc[1], title: "Fix the leaky kitchen tap", notes: "Washer size?", sortOrder: 0),
                Card(boardID: chores.id, columnID: cc[2], title: "Book dentist", sortOrder: 0),
            ]
        }
        store.selectedBoardID = project.id
    }

    /// What `gh pr view` would say about the demo PRs, so `-demo` shows titles, checks and reviews.
    static var pullRequestDetails: [PRDetails] {
        func d(_ n: Int, _ title: String, state: String = "open", draft: Bool = false, review: PRReview = .reviewRequired,
               checks: PRChecks = .passing, _ adds: Int, _ dels: Int) -> PRDetails {
            PRDetails(url: "https://github.com/demo/trailhead/pull/\(n)", number: n, title: title, state: state, isDraft: draft,
                      review: review, checks: checks, additions: adds, deletions: dels, headRefName: "clawban/trl-\(n)",
                      mergedAt: state == "merged" ? .now.addingTimeInterval(-3600) : nil)
        }
        return [
            d(25, "Sign in with email magic links", state: "merged", review: .approved, 412, 38),
            d(27, "Stop map tiles flickering on zoom", state: "merged", review: .approved, 57, 21),
            d(31, "Trail page: elevation chart", review: .approved, 288, 14),
            d(32, "Search: index trails by name and region", state: "merged", review: .approved, 190, 12),
            d(34, "Search: filter by distance and difficulty", checks: .failing, 342, 51),
            d(35, "Search: save and rename queries", 156, 9),
            d(36, "Search: empty and loading states", draft: true, review: .none, checks: .pending, 74, 3),
            d(37, "Confirm before deleting a trip", review: .changesRequested, 96, 18),
            d(38, "Undo toast after deleting a trip", draft: true, review: .none, checks: .none, 41, 2),
        ]
    }
}
