import XCTest
@testable import Clawban

/// Filtering, grouping, ordering and reference selection for `BoardCardRefsPopover`.
final class BoardCardRefsTests: XCTestCase {
    private func makeBoard() -> (Board, BoardColumn, BoardColumn, BoardColumn, BoardColumn, BoardColumn) {
        let cols = Board.projectColumns()
        var board = Board(name: "Work", columns: cols)
        let canceled = BoardColumn(name: "Canceled", role: .canceled, colorHex: "#666666")
        board.columns.append(canceled)
        return (board, cols[1], cols[2], cols[3], cols[4], canceled)
    }

    private func card(
        _ title: String,
        board: Board,
        column: BoardColumn,
        sort: Double = 0,
        status: AgentStatus? = nil,
        prs: [PullRequestRef] = [],
        linear: CardLinear? = nil,
        missionID: UUID? = nil
    ) -> Card {
        let agent = status.map { CardAgent(threadID: "t-\(title)", status: $0, pullRequests: prs) }
        return Card(
            boardID: board.id,
            columnID: column.id,
            title: title,
            sortOrder: sort,
            linear: linear,
            agent: agent,
            missionID: missionID
        )
    }

    func testCountsMatchNextBarAndMissionDefinitions() {
        let (board, todo, inProgress, review, done, canceled) = makeBoard()
        let starting = card("Starting task", board: board, column: todo, sort: 0)
        let running = card("Running task", board: board, column: inProgress, sort: 0, status: .running)
        let reviewCard = card("Review task", board: board, column: review, sort: 0, status: .completed)
        let doneCard = card("Done task", board: board, column: done, sort: 0, status: .completed)
        let canceledCard = card("Canceled task", board: board, column: canceled, sort: 0)

        let all = [starting, running, reviewCard, doneCard, canceledCard]
        let startingIDs: Set<UUID> = [starting.id]

        let summary = BoardSummary.Values(board: board, cards: all)
        let nextBarRunning = summary.activeIDs.union(startingIDs.intersection(summary.cardIDs)).count
        let counts = BoardCardRefsLogic.counts(in: all, board: board, startingCardIDs: startingIDs)

        XCTAssertEqual(counts[.working], nextBarRunning)
        XCTAssertEqual(counts[.working], 2)
        XCTAssertEqual(counts[.open], summary.openCount)
        XCTAssertEqual(counts[.open], 3, "Done and Canceled are excluded from open")
        XCTAssertEqual(counts[.done], 1, "Only Done role counts as done, not Canceled")
    }

    func testGroupsOrderByBoardColumnsAndSortOrder() {
        let (board, todo, inProgress, review, done, _) = makeBoard()
        let c1 = card("Later in progress", board: board, column: inProgress, sort: 2, status: .running)
        let c2 = card("First todo", board: board, column: todo, sort: 0)
        let c3 = card("Earlier in progress", board: board, column: inProgress, sort: 1, status: .queued)
        let c4 = card("In review", board: board, column: review, sort: 0)
        let c5 = card("Finished", board: board, column: done, sort: 0)

        let all = [c1, c2, c3, c4, c5]

        // Working: flat single group, sorted by column order then sortOrder.
        let workingGroups = BoardCardRefsLogic.groups(for: .working, in: all, board: board)
        XCTAssertEqual(workingGroups.count, 1)
        XCTAssertNil(workingGroups[0].column)
        XCTAssertEqual(workingGroups[0].cards.map(\.id), [c3.id, c1.id])

        // Open: grouped by board column order, skipping empty columns (Backlog).
        let openGroups = BoardCardRefsLogic.groups(for: .open, in: all, board: board)
        XCTAssertEqual(openGroups.map { $0.column?.id }, [todo.id, inProgress.id, review.id])
        XCTAssertEqual(openGroups[1].cards.map(\.id), [c3.id, c1.id])

        // Done: only Done column cards.
        let doneGroups = BoardCardRefsLogic.groups(for: .done, in: all, board: board)
        XCTAssertEqual(doneGroups.map { $0.column?.id }, [done.id])
        XCTAssertEqual(doneGroups[0].cards.map(\.id), [c5.id])
    }

    func testMissionScopingFiltersCountsAndCards() {
        let (board, todo, inProgress, _, done, _) = makeBoard()
        let missionA = UUID()
        let missionB = UUID()

        let aOpen = card("A open", board: board, column: inProgress, status: .running, missionID: missionA)
        let aDone = card("A done", board: board, column: done, missionID: missionA)
        let bOpen = card("B open", board: board, column: todo, missionID: missionB)
        let all = [aOpen, aDone, bOpen]

        let countsA = BoardCardRefsLogic.counts(in: all, board: board, missionID: missionA)
        XCTAssertEqual(countsA[.working], 1)
        XCTAssertEqual(countsA[.open], 1)
        XCTAssertEqual(countsA[.done], 1)

        let openA = BoardCardRefsLogic.cards(for: .open, in: all, board: board, missionID: missionA)
        XCTAssertEqual(openA.map(\.id), [aOpen.id])
    }

    func testOrphanedColumnCardsStayVisibleInOpenGroup() {
        let (board, todo, _, _, _, _) = makeBoard()
        let normal = card("Normal", board: board, column: todo)
        let orphan = Card(boardID: board.id, columnID: UUID(), title: "Orphan")

        let groups = BoardCardRefsLogic.groups(for: .open, in: [normal, orphan], board: board)
        XCTAssertEqual(groups.count, 2)
        XCTAssertEqual(groups[0].column?.id, todo.id)
        XCTAssertNil(groups[1].column)
        XCTAssertEqual(groups[1].cards.map(\.id), [orphan.id])
    }

    func testDisplayPRsPutOpenFirst() {
        let (board, _, inProgress, _, _, _) = makeBoard()
        let merged = PullRequestRef(number: 10, url: "https://github.com/o/r/pull/10", state: "merged")
        let closed = PullRequestRef(number: 11, url: "https://github.com/o/r/pull/11", state: "closed")
        let open1 = PullRequestRef(number: 12, url: "https://github.com/o/r/pull/12", state: "open")
        let unknown = PullRequestRef(number: 13, url: "https://github.com/o/r/pull/13", state: nil)
        let open2 = PullRequestRef(number: 14, url: "https://github.com/o/r/pull/14", state: "open")

        let c = card("PR card", board: board, column: inProgress, status: .completed, prs: [merged, closed, open1, unknown, open2])
        XCTAssertEqual(BoardCardRefsLogic.displayPRs(for: c).map(\.number), [12, 14, 13, 10, 11])
    }

    func testCopyableReferencePrefersLinearThenPRThenDeepLink() {
        let (board, todo, _, _, _, _) = makeBoard()
        let linear = CardLinear(issueID: "i-1", identifier: "ENG-42", url: "https://linear.app/team/issue/ENG-42")
        let openPR = PullRequestRef(number: 99, url: "https://github.com/o/r/pull/99", state: "open")
        let mergedPR = PullRequestRef(number: 50, url: "https://github.com/o/r/pull/50", state: "merged")

        let withBoth = card("Both", board: board, column: todo, status: .completed, prs: [openPR], linear: linear)
        XCTAssertEqual(BoardCardRefsLogic.copyableReference(for: withBoth), linear.url)

        let withPRs = card("PRs", board: board, column: todo, status: .completed, prs: [mergedPR, openPR])
        XCTAssertEqual(BoardCardRefsLogic.copyableReference(for: withPRs), openPR.url)

        let localOnly = card("Local", board: board, column: todo)
        XCTAssertEqual(BoardCardRefsLogic.copyableReference(for: localOnly), DeepLink.card(localOnly.id).string)
    }

    func testStatusLineAndSummaryFormatting() {
        let (board, todo, inProgress, _, _, _) = makeBoard()
        let starting = card("Boot", board: board, column: inProgress)
        XCTAssertEqual(
            BoardCardRefsLogic.statusLine(for: starting, on: board, starting: true, includeColumn: true),
            "In Progress · Starting…"
        )
        XCTAssertEqual(
            BoardCardRefsLogic.statusLine(for: starting, on: board, starting: true, includeColumn: false),
            "Starting…"
        )

        let plain = card("Plain", board: board, column: todo)
        XCTAssertNil(BoardCardRefsLogic.statusLine(for: plain, on: board, starting: false, includeColumn: false))
        XCTAssertEqual(BoardCardRefsLogic.statusLine(for: plain, on: board, starting: false, includeColumn: true), "To Do")

        XCTAssertEqual(
            BoardCardRefsLogic.summaryLine(counts: [.working: 0, .open: 3, .done: 0]),
            "3 open"
        )
        XCTAssertEqual(
            BoardCardRefsLogic.summaryLine(counts: [.working: 1, .open: 3, .done: 2]),
            "1 working · 3 open · 2 done"
        )
    }
}
