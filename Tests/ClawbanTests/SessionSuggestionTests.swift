import XCTest
@testable import Clawban

/// New T3 Session: suggesting an in-progress session the prompt seems to duplicate.
@MainActor
final class SessionSuggestionTests: XCTestCase {
    private var url: URL!
    private var store: AppStore!
    private var board: Board!

    override func setUp() async throws {
        url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-suggest-\(UUID()).json")
        store = AppStore(fileURL: url)
        board = store.addBoard(Board(name: "Work", columns: Board.projectColumns()))
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: url)
    }

    /// A card with an agent (unless `agent` is nil), linked to `linear` (synced) or `imported` (reference only).
    @discardableResult
    private func card(_ title: String, linear: String? = nil, imported: String? = nil,
                      agent: CardAgent? = CardAgent(threadID: UUID().uuidString, status: .running),
                      column: ColumnRole = .inProgress, pendingArchive: Bool = false) throws -> Card {
        let col = try XCTUnwrap(board.column(for: column)).id
        let c = try XCTUnwrap(store.addCard(title: title, boardID: board.id, columnID: col))
        if let agent { store.setAgent(agent, for: c.id) }
        store.syncMutate { data in
            for i in data.cards.indices where data.cards[i].id == c.id {
                if let linear {
                    data.cards[i].linear = CardLinear(issueID: "id-\(linear)", identifier: linear,
                                                      url: "https://linear.app/acme/issue/\(linear)")
                }
                if let imported {
                    data.cards[i].importedFrom = CardLinear(issueID: "id-\(imported)", identifier: imported,
                                                            url: "https://linear.app/acme/issue/\(imported)")
                }
                data.cards[i].pendingArchive = pendingArchive
            }
        }
        return try XCTUnwrap(store.card(c.id))
    }

    private func ids(_ prompt: String) -> [UUID] { store.existingSessions(forPrompt: prompt).map(\.cardID) }

    func testIdentifierInTextMatchesAnyCase() throws {
        let c = try card("Fix the export", linear: "PLA-1234")
        try card("Something else", linear: "PLA-12")

        XCTAssertEqual(store.existingSessions(forPrompt: "PLA-1234"), [SessionSuggestion(cardID: c.id, kind: .ticket)])
        XCTAssertEqual(ids("pla-1234"), [c.id], "Case-insensitive")
        XCTAssertEqual(ids("Can you pick up pla-1234, it's blocking the release."), [c.id], "Inside a sentence")
        XCTAssertEqual(ids("(PLA-1234)"), [c.id])
        XCTAssertEqual(ids("PLA-12345 and XPLA-1234x"), [], "Whole identifiers only")
        XCTAssertEqual(ids(""), [])
    }

    func testIdentifierMatchesAcrossBoards() throws {
        let other = store.addBoard(Board(name: "Other", columns: Board.projectColumns()))
        let col = try XCTUnwrap(other.column(for: .inProgress)).id
        let c = try XCTUnwrap(store.addCard(title: "Elsewhere", boardID: other.id, columnID: col))
        store.setAgent(CardAgent(threadID: "t-x", status: .waiting), for: c.id)
        store.syncMutate { data in
            for i in data.cards.indices where data.cards[i].id == c.id {
                data.cards[i].linear = CardLinear(issueID: "x", identifier: "ENG-7", url: "https://linear.app/a/issue/ENG-7")
            }
        }
        XCTAssertEqual(ids("eng-7"), [c.id])
    }

    func testLinearURLMatches() throws {
        let c = try card("Fix the export", linear: "PLA-1234")
        XCTAssertEqual(ids("https://linear.app/acme/issue/PLA-1234/fix-the-export"), [c.id])
        XCTAssertEqual(ids("see linear.app/acme/issue/pla-1234 please"), [c.id], "Scheme optional, any case")
        XCTAssertEqual(AgentSearch.linearReferences(in: "linear.app/acme/issue/PLA-5 and pla-5, then ENG-6"),
                       ["PLA-5", "ENG-6"], "Uppercased, no duplicates, in order")
        XCTAssertEqual(AgentSearch.linearReferences(in: "https://linear.app/acme/issue/EN2-5/slug"), ["EN2-5"],
                       "URLs accept team keys the bare pattern doesn't")
    }

    func testOnlyInProgressSessionsMatch() throws {
        var settled = CardAgent(threadID: "t-s", status: .completed)
        settled.settled = true
        try card("Settled", linear: "PLA-1", agent: settled)
        try card("Missing", linear: "PLA-2", agent: CardAgent(threadID: "t-m", status: .missing))
        try card("No agent", linear: "PLA-3", agent: nil)
        try card("Deleting", linear: "PLA-4", pendingArchive: true)
        let done = try card("Finished, unsettled", linear: "PLA-5",
                            agent: CardAgent(threadID: "t-d", status: .completed), column: .done)

        XCTAssertEqual(ids("PLA-1 PLA-2 PLA-3 PLA-4"), [])
        XCTAssertEqual(ids("PLA-5"), [done.id], "Done-column cards count until settled")
    }

    func testReferenceOnlyLinkMatches() throws {
        let c = try card("Imported issue", imported: "OPS-42")
        XCTAssertEqual(store.existingSessions(forPrompt: "follow up on ops-42"), [SessionSuggestion(cardID: c.id, kind: .ticket)])
    }

    func testSimilarTitlesNeedAStrongMatch() throws {
        let exact = try card("Refactor the billing export")
        let longer = try card("Refactor the billing export pipeline for invoices")
        try card("Rename settings toggles")
        try card("Bump dependencies")

        XCTAssertEqual(ids("billing export"), [], "Similar matching starts at three words")
        let found = store.existingSessions(forPrompt: "refactor the billing export")
        XCTAssertEqual(found.map(\.cardID), [exact.id, longer.id], "Exact first, then prefix")
        XCTAssertTrue(found.allSatisfy { $0.kind == .similar })

        // Scattered letters (a subsequence match) aren't strong enough.
        XCTAssertNil(AgentSearch.similarity(prompt: "rf th bllng xprt", title: "Refactor the billing export"))
        XCTAssertEqual(ids("rf th bllng xprt"), [])
        XCTAssertEqual(ids("write some docs please"), [])

        // The user pasted the ticket's title into a longer prompt.
        let renamed = try XCTUnwrap(store.data.cards.first { $0.title == "Rename settings toggles" })
        XCTAssertEqual(ids("Please work on: Rename settings toggles. Keep it small."), [renamed.id])
    }

    func testSimilarCappedAtThree() throws {
        for i in 1...5 { try card("Update onboarding copy \(i)") }
        let found = store.existingSessions(forPrompt: "update onboarding copy")
        XCTAssertEqual(found.count, AgentSearch.maxSimilarSessions)
    }

    func testTicketMatchIsNotRepeatedAsSimilar() throws {
        let ticket = try card("Refactor the billing export", linear: "PLA-9")
        let other = try card("Refactor the billing export again")

        let found = store.existingSessions(forPrompt: "PLA-9 refactor the billing export")
        XCTAssertEqual(found.first, SessionSuggestion(cardID: ticket.id, kind: .ticket), "Ticket matches come first")
        XCTAssertEqual(found.filter { $0.cardID == ticket.id }.count, 1, "No duplicate as similar")
        XCTAssertEqual(Set(found.map(\.cardID)).count, found.count)

        let plain = store.existingSessions(forPrompt: "refactor the billing export")
        XCTAssertEqual(plain, [SessionSuggestion(cardID: ticket.id, kind: .similar),
                               SessionSuggestion(cardID: other.id, kind: .similar)])
    }

    // MARK: - A pasted PR link

    private func prCard(_ title: String, pr: Int, repo: String = "acme/web", status: AgentStatus = .running,
                        column: ColumnRole = .inProgress, pendingArchive: Bool = false) throws -> Card {
        var agent = CardAgent(threadID: UUID().uuidString, status: status)
        agent.pullRequests = [PullRequestRef(number: pr, url: "https://github.com/\(repo)/pull/\(pr)", state: "open")]
        return try card(title, agent: agent, column: column, pendingArchive: pendingArchive)
    }

    func testPastedPRLinkSuggestsTheSessionThatOpenedIt() throws {
        let c = try prCard("Fix the export", pr: 42)
        try prCard("Other", pr: 7)
        let url = "https://github.com/acme/web/pull/42"

        XCTAssertEqual(store.existingSessions(forPrompt: url), [SessionSuggestion(cardID: c.id, kind: .pullRequest)])
        XCTAssertEqual(store.existingSessions(forPrompt: "  \(url)/files\n"), [SessionSuggestion(cardID: c.id, kind: .pullRequest)])
        XCTAssertEqual(store.sessionForPastedPR(url)?.id, c.id)
    }

    func testPastedPRLinkFindsFinishedSessionsToo() throws {
        let c = try prCard("Shipped", pr: 9, status: .completed, column: .done)
        XCTAssertEqual(store.sessionForPastedPR("https://github.com/acme/web/pull/9")?.id, c.id)
    }

    func testPastedPRLinkIgnoresOtherReposArchivedCardsAndPlainText() throws {
        try prCard("Elsewhere", pr: 42, repo: "acme/api")
        try prCard("Going away", pr: 5, pendingArchive: true)
        XCTAssertNil(store.sessionForPastedPR("https://github.com/acme/web/pull/42"))
        XCTAssertNil(store.sessionForPastedPR("https://github.com/acme/web/pull/5"))
        XCTAssertNil(store.sessionForPastedPR("https://github.com/acme/web/pull/404"), "No session: start a new one")
        XCTAssertNil(store.sessionForPastedPR("see https://github.com/acme/web/pull/42 please"))
        XCTAssertNil(store.sessionForPastedPR("refactor the billing export"))
    }

    func testSessionLinkTargetDefaultsToClawban() {
        let key = SessionLinkTarget.key
        let saved = UserDefaults.standard.object(forKey: key)
        defer { UserDefaults.standard.set(saved, forKey: key) }
        UserDefaults.standard.removeObject(forKey: key)
        XCTAssertEqual(SessionLinkTarget.current, .clawban)
        UserDefaults.standard.set("agentApp", forKey: key)
        XCTAssertEqual(SessionLinkTarget.current, .agentApp)
        UserDefaults.standard.set("nonsense", forKey: key)
        XCTAssertEqual(SessionLinkTarget.current, .clawban)
    }
}
