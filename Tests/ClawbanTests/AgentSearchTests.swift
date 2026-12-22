import XCTest
@testable import Clawban

/// ⌘K agent search: fuzzy ranking, Linear ids, board names and PR lookups.
@MainActor
final class AgentSearchTests: XCTestCase {
    private var url: URL!
    private var store: AppStore!
    private var board: Board!

    override func setUp() async throws {
        url = FileManager.default.temporaryDirectory.appendingPathComponent("claw-search-\(UUID()).json")
        store = AppStore(fileURL: url)
        board = store.addBoard(Board(name: "Platform", columns: Board.projectColumns()))
    }

    override func tearDown() async throws {
        try? FileManager.default.removeItem(at: url)
    }

    @discardableResult
    private func card(_ title: String, agent: CardAgent? = CardAgent(threadID: UUID().uuidString, status: .completed),
                      prs: [PullRequestRef] = [], linearID: String? = nil, on board: Board? = nil) throws -> Card {
        let b = board ?? self.board!
        let col = try XCTUnwrap(b.column(for: .inProgress)).id
        var c = try XCTUnwrap(store.addCard(title: title, boardID: b.id, columnID: col))
        if let linearID {
            c.importedFrom = CardLinear(issueID: UUID().uuidString, identifier: linearID, url: "https://linear.app/x/issue/\(linearID)")
            store.updateCard(c)
        }
        if var agent {
            agent.pullRequests = prs
            store.setAgent(agent, for: c.id)
        }
        return try XCTUnwrap(store.card(c.id))
    }

    private func pr(_ n: Int, _ repo: String = "acme/web", state: String = "open") -> PullRequestRef {
        PullRequestRef(number: n, url: "https://github.com/\(repo)/pull/\(n)", state: state)
    }

    private func titles(_ q: String) -> [String] { store.searchAgents(q).map(\.title) }

    // MARK: Scoring

    func testRankingTiers() {
        let exact = AgentSearch.score("login", in: "Login")!
        let prefix = AgentSearch.score("login", in: "Login page redesign")!
        let wordStart = AgentSearch.score("login", in: "Fix login bug")!
        let inner = AgentSearch.score("login", in: "Relogin flow")!
        let words = AgentSearch.score("bug login", in: "Fix login bug")!
        let scattered = AgentSearch.score("lgn", in: "Login page")!
        XCTAssertGreaterThan(exact, prefix)
        XCTAssertGreaterThan(prefix, wordStart)
        XCTAssertGreaterThan(wordStart, inner)
        XCTAssertGreaterThan(inner, words)
        XCTAssertGreaterThan(words, scattered)
        XCTAssertNil(AgentSearch.score("xyz", in: "Login page"))
        XCTAssertNil(AgentSearch.score("ngl", in: "Login"), "Subsequence keeps order")
        XCTAssertNotNil(AgentSearch.score("LOGIN", in: "fix login"), "Case-insensitive")
    }

    func testScatteredMatchPrefersWordStarts() {
        let starts = AgentSearch.score("upr", in: "Update PR reviewers")!
        let buried = AgentSearch.score("upr", in: "lukewarm soup broth")!
        XCTAssertGreaterThan(starts, buried)
    }

    func testFuzzyResultsRankedAndNoAgentCardsExcluded() throws {
        try card("Clean up old migrations")
        try card("Migrate billing to Stripe")
        try card("Make it great")
        try card("Migration notes", agent: nil)
        XCTAssertEqual(titles("migrat"), ["Migrate billing to Stripe", "Clean up old migrations", "Make it great"])
        XCTAssertFalse(titles("").contains("Migration notes"), "Cards without an agent never show")
        XCTAssertEqual(titles("zzz"), [])
    }

    func testLinearIdentifierAndBoardName() throws {
        let other = store.addBoard(Board(name: "Infra", columns: Board.projectColumns()))
        try card("Rotate certificates", linearID: "PLA-1731")
        try card("Something else", linearID: "PLA-9")
        try card("Bump node", on: other)
        XCTAssertEqual(titles("PLA-1731"), ["Rotate certificates"])
        XCTAssertEqual(titles("pla-1731"), ["Rotate certificates"])
        XCTAssertEqual(titles("1731").first, "Rotate certificates")
        XCTAssertEqual(titles("infra"), ["Bump node"])
    }

    // MARK: PR queries

    func testPRQueryParsing() {
        XCTAssertEqual(AgentSearch.prQuery("25296"), .number(25296))
        XCTAssertEqual(AgentSearch.prQuery(" #25296 "), .number(25296))
        XCTAssertEqual(AgentSearch.prQuery("https://github.com/acme/web/pull/25296"),
                       .url(owner: "acme", repo: "web", number: 25296))
        XCTAssertEqual(AgentSearch.prQuery("https://github.com/acme/web/pull/25296/files?w=1#diff"),
                       .url(owner: "acme", repo: "web", number: 25296))
        XCTAssertEqual(AgentSearch.prQuery("github.com/acme/web/pull/7"), .url(owner: "acme", repo: "web", number: 7))
        XCTAssertNil(AgentSearch.prQuery("login"))
        XCTAssertNil(AgentSearch.prQuery("#"))
        XCTAssertNil(AgentSearch.prQuery("https://github.com/acme/web/issues/3"))
    }

    func testPRNumberFindsCard() throws {
        try card("Has the PR", prs: [pr(25296), pr(12, state: "merged")])
        try card("Other PR", prs: [pr(25297)])
        try card("No PRs")
        XCTAssertEqual(titles("25296"), ["Has the PR"])
        XCTAssertEqual(titles("#25296"), ["Has the PR"])
        XCTAssertEqual(titles("#12"), ["Has the PR"])
    }

    func testPRNumberRanksAboveTitleDigits() throws {
        try card("Fix 404 page")
        try card("Agent with PR", prs: [pr(404)])
        XCTAssertEqual(titles("404"), ["Agent with PR", "Fix 404 page"])
    }

    func testLinearNumberParsing() {
        XCTAssertEqual(AgentSearch.linearNumber("PLA-1745"), 1745)
        XCTAssertEqual(AgentSearch.linearNumber("ENG2-7"), 7)
        XCTAssertNil(AgentSearch.linearNumber("PLA-"))
        XCTAssertNil(AgentSearch.linearNumber("-12"))
        XCTAssertNil(AgentSearch.linearNumber("PLA1745"))
        XCTAssertNil(AgentSearch.linearNumber("PLA-17a"))
    }

    func testBareNumberMatchesLinearIdentifierNumber() throws {
        try card("Ticket card", linearID: "PLA-1745")
        try card("Other ticket", linearID: "PLA-17450")
        try card("Unrelated")
        XCTAssertEqual(titles("1745").first, "Ticket card")
        XCTAssertEqual(titles("#1745").first, "Ticket card")
        XCTAssertFalse(titles("1745").contains("Unrelated"))
    }

    func testLinearNumberRanksWithPRHitsAboveFuzzy() throws {
        try card("Fix 1745 crash")
        try card("Ticket card", linearID: "PLA-1745")
        try card("Agent with PR", prs: [pr(1745)])
        let found = titles("1745")
        XCTAssertEqual(Set(found.prefix(2)), ["Ticket card", "Agent with PR"], "Exact Linear number ranks with PR hits")
        XCTAssertEqual(found.last, "Fix 1745 crash")
        // A partial number is only a fuzzy match: below a PR hit.
        try card("Partial ticket", linearID: "PLA-990")
        try card("PR 99", prs: [pr(99)])
        XCTAssertEqual(titles("99"), ["PR 99", "Partial ticket"])
    }

    func testPRURLMatchesOwnerAndRepo() throws {
        try card("Web PR", prs: [pr(25296, "acme/web")])
        try card("API PR", prs: [pr(25296, "acme/api")])
        XCTAssertEqual(titles("https://github.com/acme/web/pull/25296"), ["Web PR"])
        XCTAssertEqual(titles("https://github.com/Acme/Web/pull/25296/files"), ["Web PR"])
        XCTAssertEqual(titles("https://github.com/acme/api/pull/25296/commits/abc"), ["API PR"])
        XCTAssertEqual(titles("https://github.com/other/repo/pull/25296"), [], "A different repo doesn't match")
        XCTAssertEqual(titles("https://github.com/acme/web/pull/1"), [])
    }

    // MARK: Empty query

    func testEmptyQueryListsInFlightFirstThenRecent() throws {
        var older = CardAgent(threadID: "t-old", status: .completed)
        older.updatedAt = Date(timeIntervalSinceNow: -3600)
        older.settled = true
        var newer = CardAgent(threadID: "t-new", status: .completed)
        newer.updatedAt = Date(timeIntervalSinceNow: -60)
        newer.settled = true
        try card("Older", agent: older)
        try card("Running", agent: CardAgent(threadID: "t-run", status: .running))
        try card("Newer", agent: newer)
        try card("Asking", agent: CardAgent(threadID: "t-ask", status: .waiting, pendingRequestCount: 1))
        try card("Plain card", agent: nil)
        let all = titles("")
        XCTAssertEqual(Array(all.prefix(2)), ["Asking", "Running"], "Sidebar order: needs input, then running")
        XCTAssertEqual(all.count, 4)
        XCTAssertLessThan(all.firstIndex(of: "Newer")!, all.firstIndex(of: "Older")!)
    }

    func testUnattachedLinearReference() throws {
        let attached = try card("Has ticket", linearID: "PLA-7")
        let cards = [attached]
        let ref = { (text: String) in AgentSearch.unattachedLinearReference(in: text, cards: cards) }
        XCTAssertEqual(ref("Fix PLA-1806 please"), "PLA-1806", "A bare id in the text")
        XCTAssertEqual(ref("see https://linear.app/acme/issue/ENG-42/some-title"), "ENG-42", "An issue URL")
        XCTAssertEqual(ref("pla-1806 is broken"), "PLA-1806", "Lowercase, normalised")
        XCTAssertNil(ref("Continue PLA-7"), "Already on a card")
        XCTAssertNil(ref("continue pla-7"), "Already on a card, any case")
        XCTAssertEqual(ref("PLA-7 then PLA-8"), "PLA-8", "The first one nothing has")
        XCTAssertNil(ref("no ticket here"))
        XCTAssertNil(AgentSearch.unattachedLinearReference(in: "", cards: []))
    }
}
