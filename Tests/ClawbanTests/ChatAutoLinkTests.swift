import XCTest
@testable import Clawban

/// Issue and PR mentions in chat messages become links to Linear and GitHub.
final class ChatAutoLinkTests: XCTestCase {
    private static func card(_ identifier: String?, prs: [(Int, String)] = []) -> Card {
        var c = Card(boardID: UUID(), columnID: UUID(), title: "Card")
        if let identifier {
            c.linear = CardLinear(issueID: "i-\(identifier)", identifier: identifier, url: "https://linear.app/x/issue/\(identifier)")
        }
        if !prs.isEmpty {
            var agent = CardAgent(threadID: "t")
            agent.pullRequests = prs.map { PullRequestRef(number: $0.0, url: $0.1, state: "open") }
            c.agent = agent
        }
        return c
    }

    private let a = ChatAutoLinkTests.card("PLA-1868", prs: [(26209, "https://github.com/vitalizecare/web-app/pull/26209")])
    private let b = ChatAutoLinkTests.card("PLA-1900", prs: [(5312, "https://github.com/vitalizecare/internal-apps/pull/5312"),
                                           (5393, "https://github.com/vitalizecare/web-app/pull/5393")])
    private let c = ChatAutoLinkTests.card(nil, prs: [(5312, "https://github.com/vitalizecare/web-app/pull/5312"),
                                    (12, "https://github.com/vitalizecare/web-app/pull/12")])

    private var index: ChatLinkIndex { ChatLinkIndex(cards: [a, b, c]) }

    private func url(_ card: Card) -> String { card.linear!.url }

    func testLinearIdIsLinked() {
        XCTAssertEqual(ChatAutoLink.link("Working on PLA-1868 now.", index: index),
                       "Working on [PLA-1868](\(url(a))) now.")
        XCTAssertEqual(ChatAutoLink.link("see pla-1900.", index: index), "see [pla-1900](\(url(b))).")
    }

    func testIssueWithoutACardLinksWhenItsTeamIsKnown() {
        XCTAssertEqual(ChatAutoLink.link("I left PLA-9999 open", index: index),
                       "I left [PLA-9999](https://linear.app/x/issue/PLA-9999) open")
        let frn = ChatLinkIndex(cards: [a], workspaces: ["FRN": "acme"])
        XCTAssertEqual(ChatAutoLink.link("FRN-8786", index: frn), "[FRN-8786](https://linear.app/acme/issue/FRN-8786)")
    }

    func testThingsThatOnlyLookLikeIssuesAreUntouched() {
        for s in ["ABC-12, UTF-8, SHA-256 and GPT-5", "pla-9999 isn't how Linear writes it"] {
            XCTAssertEqual(ChatAutoLink.link(s, index: index), s)
        }
    }

    func testIssueWhoseURLIsNotLinearsOpensTheCard() {
        var odd = Self.card("ODD-1")
        odd.linear?.url = ""
        XCTAssertEqual(ChatAutoLink.link("ODD-1", index: ChatLinkIndex(cards: [odd])), "[ODD-1](\(DeepLink.card(odd.id).string))")
    }

    func testPlainNumberLinksToThePROnlyWhenUnique() {
        XCTAssertEqual(ChatAutoLink.link("PR #26209 is up", index: index), "PR [#26209](https://github.com/vitalizecare/web-app/pull/26209) is up")
        XCTAssertEqual(ChatAutoLink.link("#5393 merged", index: index), "[#5393](https://github.com/vitalizecare/web-app/pull/5393) merged")
        // 5312 is on two cards
        XCTAssertEqual(ChatAutoLink.link("#5312 is ambiguous", index: index), "#5312 is ambiguous")
    }

    func testShortNumbersNeedTheWordPR() {
        XCTAssertEqual(ChatAutoLink.link("item #12 and #1", index: index), "item #12 and #1")
        XCTAssertEqual(ChatAutoLink.link("PR #12 is up", index: index), "PR [#12](https://github.com/vitalizecare/web-app/pull/12) is up")
        XCTAssertEqual(ChatAutoLink.link("**PR #12**", index: index), "**PR [#12](https://github.com/vitalizecare/web-app/pull/12)**")
        XCTAssertEqual(ChatAutoLink.link("spr #12", index: index), "spr #12")
    }

    func testShortNumbersInAListOfPRs() {
        let one = ChatLinkIndex(cards: [a])
        func pr(_ n: Int) -> String { "[#\(n)](https://github.com/vitalizecare/web-app/pull/\(n))" }
        XCTAssertEqual(ChatAutoLink.link("PRs #36, #35 and #34 are up", index: one), "PRs \(pr(36)), \(pr(35)) and \(pr(34)) are up")
        XCTAssertEqual(ChatAutoLink.link("PR #36 fixes item #3", index: one), "PR \(pr(36)) fixes item #3")
    }

    func testIssueFollowedByItsOwnURLIsOneLink() {
        let issue = "https://linear.app/x/issue/PLA-1868/some-title"
        XCTAssertEqual(ChatAutoLink.link("Linear issue: PLA-1868 (\(issue))\n", index: index), "Linear issue: [PLA-1868](\(issue))\n")
        let pr = "https://github.com/vitalizecare/web-app/pull/26209"
        XCTAssertEqual(ChatAutoLink.link("PLA-1868 (\(pr))", index: index), "[PLA-1868](\(url(a))) ([web-app#26209](\(pr)))")
    }

    func testPRWithoutACardLinksOnlyWhenTheBoardHasOneRepository() {
        XCTAssertEqual(ChatAutoLink.link("#777", index: ChatLinkIndex(cards: [a])), "[#777](https://github.com/vitalizecare/web-app/pull/777)")
        XCTAssertEqual(ChatAutoLink.link("#777", index: index), "#777", "two repositories: can't tell which")
        XCTAssertEqual(ChatAutoLink.link("web-app#777", index: index), "[web-app#777](https://github.com/vitalizecare/web-app/pull/777)")
        XCTAssertEqual(ChatAutoLink.link("acme/api#7", index: index), "[acme/api#7](https://github.com/acme/api/pull/7)")
    }

    func testBareIssueAndPRURLsAreShortened() {
        let pr = "https://github.com/vitalizecare/web-app/pull/26209", issue = "https://linear.app/x/issue/PLA-1868/some-title"
        XCTAssertEqual(ChatAutoLink.link("See \(pr). And (\(issue)), **\(pr)**", index: ChatLinkIndex()),
                       "See [web-app#26209](\(pr)). And ([PLA-1868](\(issue))), **[web-app#26209](\(pr))**")
        let other = "https://github.com/vitalizecare/web-app/issues/1 and https://example.com/PLA-1868#26209."
        XCTAssertEqual(ChatAutoLink.link(other, index: index), other)
    }

    func testRepoQualifiedNumbersLinkTheRightPR() {
        XCTAssertEqual(ChatAutoLink.link("internal-apps#5312", index: index), "[internal-apps#5312](https://github.com/vitalizecare/internal-apps/pull/5312)")
        XCTAssertEqual(ChatAutoLink.link("web-app#5312", index: index), "[web-app#5312](https://github.com/vitalizecare/web-app/pull/5312)")
        XCTAssertEqual(ChatAutoLink.link("vitalizecare/internal-apps#5312.", index: index),
                       "[vitalizecare/internal-apps#5312](https://github.com/vitalizecare/internal-apps/pull/5312).")
        XCTAssertEqual(ChatAutoLink.link("other-repo#5312", index: index), "other-repo#5312")
    }

    func testFencedCodeIsUntouched() {
        let s = "before PLA-1868\n```\nPLA-1868 #26209\n```\n~~~sh\nPLA-1900\n~~~\nafter #26209\n"
        XCTAssertEqual(ChatAutoLink.link(s, index: index),
                       "before [PLA-1868](\(url(a)))\n```\nPLA-1868 #26209\n```\n~~~sh\nPLA-1900\n~~~\nafter [#26209](https://github.com/vitalizecare/web-app/pull/26209)\n")
    }

    func testInlineCodeLinksAndURLsAreUntouched() {
        for s in ["run `PLA-1868` and `fix #26209`",
                  "[PLA-1868](https://linear.app/x/issue/PLA-1868)",
                  "[the PR #26209](https://example.com)",
                  "![PLA-1868](/tmp/PLA-1868/shot.png)",
                  #"<img src="https://github.com/vitalizecare/web-app/pull/26209" alt="PLA-1868">"#,
                  "<https://github.com/vitalizecare/web-app/pull/26209#issuecomment-123456>",
                  "[PLA-1868](clawban://card/\(UUID().uuidString))"] {
            XCTAssertEqual(ChatAutoLink.link(s, index: index), s, s)
        }
    }

    func testNoMatchesLeavesTextIdentical() {
        let s = "Nothing here — just words, a dash-ed thing and a # sign.\n\n- list\n"
        XCTAssertEqual(ChatAutoLink.link(s, index: index), s)
        XCTAssertEqual(ChatAutoLink.link("PLA-1868", index: ChatLinkIndex()), "PLA-1868")
    }

    func testBoldIsLinkedInside() {
        XCTAssertEqual(ChatAutoLink.link("**PLA-1868:** done", index: index), "**[PLA-1868](\(url(a))):** done")
    }

    func testBranchNamesAndEntitiesAreUntouched() {
        let s = "branch feature/PLA-1868-fix and &#26209; and PLA-1868-fix"
        XCTAssertEqual(ChatAutoLink.link(s, index: index), s)
    }

    func testSeveralMentionsInTablesAndLists() {
        let s = "| Card | PR |\n|---|---|\n| PLA-1900 | #5393 |\n- PLA-1868 (#26209)"
        XCTAssertEqual(ChatAutoLink.link(s, index: index),
                       "| Card | PR |\n|---|---|\n| [PLA-1900](\(url(b))) | [#5393](https://github.com/vitalizecare/web-app/pull/5393) |\n- [PLA-1868](\(url(a))) ([#26209](https://github.com/vitalizecare/web-app/pull/26209))")
    }
}

/// The "Open in Clawban" line that ends many captain messages.
final class ChatFooterLinkTests: XCTestCase {
    private let board = UUID()

    private func split(_ text: String) -> (body: String, link: DeepLink?) { ChatFooterLink.split(text, boardID: board) }

    func testDroppedWhenTheTextLinksThereAlready() {
        let inbox = DeepLink.inbox(board)
        let s = split("Answer in the [inbox](\(inbox.string)).\n\n\(inbox.markdown)")
        XCTAssertEqual(s.body, "Answer in the [inbox](\(inbox.string)).")
        XCTAssertNil(s.link)
    }

    func testDroppedWhenItLeadsToThisChat() {
        XCTAssertEqual(split("Done.\n\n\(DeepLink.mate(board).markdown)").body, "Done.")
        XCTAssertNil(split("Done.\n\(DeepLink.board(board).markdown)").link)
    }

    func testOtherwiseBecomesAButton() {
        for link in [DeepLink.inbox(board), .card(UUID()), .board(UUID())] {
            let s = split("Done.\n\n\(link.markdown)\n")
            XCTAssertEqual(s.body, "Done.")
            XCTAssertEqual(s.link, link)
        }
    }

    func testOtherTextIsUntouched() {
        let link = DeepLink.inbox(board).markdown
        for text in ["Done.", link, "It's waiting: \(link)", "\(link)\n\nMore."] {
            XCTAssertEqual(split(text).body, text)
            XCTAssertNil(split(text).link)
        }
    }
}

@MainActor
final class ChatLinkStoreTests: XCTestCase {
    private func store(_ cards: (UUID) -> [Card], linear: LinearLink? = nil) -> AppStore {
        let s = AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("links-\(UUID().uuidString).json"))
        let b = Board(name: "B", columns: Board.projectColumns(), linear: linear)
        s.syncMutate { $0.boards = [b]; $0.cards = cards(b.id) }
        return s
    }

    private func card(_ board: UUID, _ id: String, workspace: String, pr: String? = nil) -> Card {
        var c = Card(boardID: board, columnID: UUID(), title: id,
                     linear: CardLinear(issueID: id, identifier: id, url: "https://linear.app/\(workspace)/issue/\(id)/slug"))
        if let pr {
            c.agent = CardAgent(threadID: "t")
            c.agent?.pullRequests = [PullRequestRef(number: 5, url: pr, state: "open")]
        }
        return c
    }

    func testTeamsFromCardsTheBoardAndLinear() {
        let s = store({ [self.card($0, "PLA-1", workspace: "acme")] }, linear: LinearLink(teamID: "t", teamKey: "ENG", teamName: "Eng"))
        XCTAssertEqual(s.linearWorkspaces(extraKeys: ["FRN"]), ["PLA": "acme", "ENG": "acme", "FRN": "acme"])
    }

    func testTeamsWithoutACardAreLeftOutWhenThereAreTwoWorkspaces() {
        let s = store { [self.card($0, "PLA-1", workspace: "acme"), self.card($0, "OPS-1", workspace: "other")] }
        XCTAssertEqual(s.linearWorkspaces(extraKeys: ["FRN"]), ["PLA": "acme", "OPS": "other"])
    }

    func testIssueAndPRLinksFindTheirCard() {
        let pr = "https://github.com/acme/web/pull/5"
        let s = store { [self.card($0, "PLA-1", workspace: "acme", pr: pr)] }
        let id = s.data.cards[0].id
        XCTAssertEqual(Navigator.card(for: URL(string: "https://linear.app/acme/issue/PLA-1")!, store: s)?.id, id)
        XCTAssertEqual(Navigator.card(for: URL(string: pr)!, store: s)?.id, id)
        XCTAssertNil(Navigator.card(for: URL(string: "https://linear.app/acme/issue/PLA-2")!, store: s))
        XCTAssertNil(Navigator.card(for: URL(string: "https://example.com")!, store: s))
    }
}

final class ChatAutoLinkDeepLinkTests: XCTestCase {
    func testBareDeepLinksBecomeNamedLinks() {
        let id = UUID()
        let text = "I left it in your inbox (clawban://board/\(id.uuidString)/inbox). Also clawban://card/\(id.uuidString)."
        let out = ChatAutoLink.link(text, index: ChatLinkIndex())
        XCTAssertTrue(out.contains("([Open inbox](clawban://board/\(id.uuidString)/inbox))"), out)
        XCTAssertTrue(out.contains("[Open card](clawban://card/\(id.uuidString))."), out)
    }

    func testExistingMarkdownLinkIsLeftAlone() {
        let text = "[Open in Clawban](clawban://board/\(UUID().uuidString)/inbox)"
        XCTAssertEqual(ChatAutoLink.link(text, index: ChatLinkIndex()), text)
    }
}
