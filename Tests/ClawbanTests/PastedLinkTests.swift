import XCTest
@testable import Clawban

final class PastedLinkTests: XCTestCase {
    private func card(_ title: String, linear: String? = nil, prs: [Int] = [], link: String? = "https://app.t3.codes/threads/e/t") -> Card {
        var c = Card(boardID: UUID(), columnID: UUID(), title: title)
        if let linear { c.linear = CardLinear(issueID: "i", identifier: linear, url: "https://linear.app/x/issue/\(linear)") }
        var a = CardAgent(threadID: "t-\(title)", status: .completed)
        a.link = link
        a.pullRequests = prs.map { PullRequestRef(number: $0, url: "https://github.com/vitalizecare/web-app/pull/\($0)", state: "open") }
        c.agent = a
        return c
    }

    func testParsesPRLinksAndLinearReferences() {
        XCTAssertEqual(AgentSearch.PastedReference.parse("https://github.com/vitalizecare/web-app/pull/25699"),
                       .pullRequest(.url(owner: "vitalizecare", repo: "web-app", number: 25699)))
        XCTAssertEqual(AgentSearch.PastedReference.parse("  https://github.com/o/r/pull/7/files\n"),
                       .pullRequest(.url(owner: "o", repo: "r", number: 7)))
        XCTAssertEqual(AgentSearch.PastedReference.parse("https://linear.app/vitalize/issue/PLA-1745/some-slug"), .linear("PLA-1745"))
        XCTAssertEqual(AgentSearch.PastedReference.parse("pla-1745"), .linear("PLA-1745"))
    }

    func testOrdinaryTextIsNotALink() {
        for text in ["1745", "#1745", "hello world", "https://example.com/x", "see https://github.com/o/r/pull/7",
                     "PLA-1745 and more", "line one\nPLA-1", "https://github.com/o/r/issues/7", ""] {
            XCTAssertNil(AgentSearch.PastedReference.parse(text), text)
        }
    }

    func testOneMatchingSessionOpensItsThread() {
        let cards = [card("A", prs: [25699]), card("B", prs: [11])]
        XCTAssertEqual(PastedLinkRouter.action(for: "https://github.com/vitalizecare/web-app/pull/25699", cards: cards, target: .agentApp),
                       .openThread("https://app.t3.codes/threads/e/t"))
        let linear = [card("A", linear: "PLA-1745"), card("B", linear: "PLA-9")]
        XCTAssertEqual(PastedLinkRouter.action(for: "https://linear.app/v/issue/PLA-1745/x", cards: linear, target: .agentApp),
                       .openThread("https://app.t3.codes/threads/e/t"))
    }

    func testClawbanTargetOpensTheChatInstead() {
        let a = card("A", prs: [25699])
        let url = "https://github.com/vitalizecare/web-app/pull/25699"
        XCTAssertEqual(PastedLinkRouter.action(for: url, cards: [a, card("B", prs: [11])], target: .clawban), .openChat(a.id))
        XCTAssertEqual(PastedLinkRouter.action(for: url, cards: [a, card("B", prs: [11])], target: .agentApp), .openThread("https://app.t3.codes/threads/e/t"))
        // No chat to show (agent gone): the card itself, never a dead end.
        var gone = card("G", prs: [5], link: nil)
        gone.agent?.status = .missing
        XCTAssertEqual(PastedLinkRouter.action(for: "https://github.com/vitalizecare/web-app/pull/5", cards: [gone], target: .clawban), .showCard(gone.id))
        // Nothing matched: still ⌘K.
        XCTAssertEqual(PastedLinkRouter.action(for: url, cards: [], target: .clawban), .search(url))
    }

    func testOneMatchWithoutAThreadLinkShowsTheCard() {
        let c = card("A", prs: [5], link: nil)
        XCTAssertEqual(PastedLinkRouter.action(for: "https://github.com/vitalizecare/web-app/pull/5", cards: [c], target: .agentApp), .showCard(c.id))
    }

    func testNoMatchOrSeveralOpenSearchWithTheText() {
        let url = "https://github.com/vitalizecare/web-app/pull/25699"
        XCTAssertEqual(PastedLinkRouter.action(for: " \(url) ", cards: []), .search(url))
        XCTAssertEqual(PastedLinkRouter.action(for: url, cards: [card("A", prs: [25699]), card("B", prs: [25699])]), .search(url))
        // The same PR number in another repo isn't a match.
        XCTAssertEqual(PastedLinkRouter.action(for: "https://github.com/other/repo/pull/25699", cards: [card("A", prs: [25699])]),
                       .search("https://github.com/other/repo/pull/25699"))
        XCTAssertNil(PastedLinkRouter.action(for: "just some text", cards: []))
    }

    func testSearchFindsCardsForALinearLink() {
        let cards = [card("A", linear: "PLA-1745"), card("B", linear: "PLA-9")]
        let hits = AgentSearch.results(query: "https://linear.app/v/issue/PLA-1745/x", cards: cards) { _ in nil }
        XCTAssertEqual(hits.map(\.title), ["A"])
    }

    @MainActor
    func testClickOutsideTextInputsReleasesFocus() {
        let plain = NSView()
        let inner = NSView(); plain.addSubview(inner)
        XCTAssertTrue(PastedLinkRouter.clickReleasesTextFocus(hit: inner))
        XCTAssertTrue(PastedLinkRouter.clickReleasesTextFocus(hit: nil))
        let scroll = NSScrollView(); let tv = NSTextView(); scroll.documentView = tv
        XCTAssertFalse(PastedLinkRouter.clickReleasesTextFocus(hit: tv))
        XCTAssertFalse(PastedLinkRouter.clickReleasesTextFocus(hit: scroll))
        let field = NSTextField(); let child = NSView(); field.addSubview(child)
        XCTAssertFalse(PastedLinkRouter.clickReleasesTextFocus(hit: child))
    }
}

final class SettingsCatalogTests: XCTestCase {
    func testSearchFindsSectionsByTitleBlurbAndKeyword() {
        XCTAssertEqual(SettingsSection.search("theme").first, .appearance)
        XCTAssertEqual(SettingsSection.search("paste pr links").first, .links)
        XCTAssertTrue(SettingsSection.search("pull request t3").contains(.links))
        XCTAssertEqual(SettingsSection.search("beta").first, .updates)
        XCTAssertEqual(SettingsSection.search("stages in parallel").first, .missions)
        XCTAssertTrue(SettingsSection.search("   ").isEmpty)
        XCTAssertTrue(SettingsSection.search("zzzz nothing").isEmpty)
    }

    func testEveryIntegrationHasASection() {
        for kind in IntegrationStatus.Kind.allCases {
            XCTAssertEqual(SettingsSection(kind).rawValue, kind.rawValue == "t3" ? "t3" : kind.rawValue)
        }
    }

    func testParsesClaudesReplyEvenWrappedInProse() {
        let reply = "Sure!\n```json\n{\"sections\": [\"links\", \"bogus\", \"links\", \"t3\"], \"note\": \" Change it under Links. \"}\n```"
        XCTAssertEqual(SettingsAsk.parse(reply), SettingsAsk.Answer(sections: [.links, .t3], note: "Change it under Links."))
        XCTAssertEqual(SettingsAsk.parse("{\"sections\": [], \"note\": \"No such setting\"}")?.sections, [])
        XCTAssertNil(SettingsAsk.parse("I could not tell"))
    }

    func testPromptListsEverySectionAndTheQuestion() {
        let prompt = SettingsAsk.prompt(for: "where do PR links open")
        for section in SettingsSection.allCases { XCTAssertTrue(prompt.contains("- \(section.rawValue):")) }
        XCTAssertTrue(prompt.contains("where do PR links open"))
    }
}
