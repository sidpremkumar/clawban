import AppKit
import SwiftUI
import XCTest
@testable import Clawban

final class PRReviewTests: XCTestCase {
    // MARK: Keys and config

    func testKeyFromLinkAndShorthand() {
        XCTAssertEqual(PRKey("https://github.com/acme/web/pull/42"), PRKey(repo: "acme/web", number: 42))
        XCTAssertEqual(PRKey("acme/web#7")?.url, "https://github.com/acme/web/pull/7")
        XCTAssertNil(PRKey("web#7"), "a bare repo name has no owner to read from")
        XCTAssertNil(PRKey("https://github.com/acme/web/tree/main"))
    }

    func testBoardWithoutReviewDecodesAndRoundTrips() throws {
        let plain = Board(name: "Plain", columns: [])
        XCTAssertFalse(plain.isReviewBoard)
        var board = plain
        board.review = PRReviewConfig()
        board.review?.selected = PRKey(repo: "a/b", number: 1)
        board.review?.threads = ["a/b#1": MateLink(threadID: "t1")]
        let data = try JSONEncoder().encode(board)
        let back = try JSONDecoder().decode(Board.self, from: data)
        XCTAssertEqual(back.review?.selected, PRKey(repo: "a/b", number: 1))
        XCTAssertEqual(back.review?.thread(for: PRKey(repo: "a/b", number: 1))?.threadID, "t1")
        XCTAssertTrue(back.showsReview)
        // A store file from before review boards has no `review` key.
        let old = try JSONDecoder().decode(Board.self, from: try JSONEncoder().encode(plain))
        XCTAssertNil(old.review)
    }

    func testKanbanToggle() {
        var b = Board(name: "B", columns: [])
        b.review = PRReviewConfig()
        XCTAssertTrue(b.showsReview)
        b.review?.showsKanban = true
        XCTAssertFalse(b.showsReview)
        XCTAssertTrue(b.isReviewBoard, "the cards view is still a review board")
    }

    func testCardPRsSeedTheQueue() {
        let board = UUID(), col = UUID()
        func card(_ urls: [String], at t: TimeInterval) -> Card {
            var c = Card(boardID: board, columnID: col, title: "c")
            c.updatedAt = Date(timeIntervalSince1970: t)
            var a = CardAgent(threadID: "x")
            a.pullRequests = urls.map { PullRequestRef(number: Int($0.split(separator: "/").last!)!, url: $0) }
            c.agent = a
            return c
        }
        let keys = Board.cardPRKeys([
            card(["https://github.com/o/r/pull/1"], at: 1),
            card(["https://github.com/o/r/pull/2", "https://github.com/o/r/pull/1"], at: 2),
        ])
        XCTAssertEqual(keys.map(\.number), [2, 1], "newest card first, each PR once")
    }

    func testReviewActionQuotesPlaceholders() {
        let a = ReviewAction(title: "t", symbol: nil, command: "echo {repo} {number} {url}")
        let out = a.resolved(for: PRKey(repo: "o/it's", number: 5))
        XCTAssertEqual(out, "echo 'o/it'\\''s' '5' 'https://github.com/o/it'\\''s/pull/5'")
    }

    // MARK: Parsing

    private let detailJSON = """
    {"data":{"viewer":{"login":"me"},"repository":{"pullRequest":{
      "id":"PR_1","number":9,"title":"Add thing","url":"https://github.com/o/r/pull/9","body":"Body ![x](https://github.com/user-attachments/assets/abc)",
      "bodyHTML":"<p><a><img src=\\"https://private-user-images.githubusercontent.com/1/2.png?jwt=a&amp;b=c\\"></a></p>",
      "state":"OPEN","isDraft":false,"merged":false,"baseRefName":"main","headRefName":"feat","headRefOid":"abc123",
      "additions":10,"deletions":2,"changedFiles":3,"reviewDecision":"REVIEW_REQUIRED","mergeable":"MERGEABLE","mergeStateStatus":"BLOCKED",
      "viewerCanMergeAsAdmin":true,"updatedAt":"2026-12-18T10:00:00Z",
      "author":{"login":"sid","avatarUrl":"https://a/1"},
      "labels":{"nodes":[{"name":"datalake","color":"fbca04"}]},
      "reviewRequests":{"nodes":[{"requestedReviewer":{"__typename":"User","login":"rev","avatarUrl":"https://a/2"}},{"requestedReviewer":{"__typename":"Team","name":"core"}}]},
      "comments":{"totalCount":1,"nodes":[{"id":"C1","body":"hi","bodyHTML":"<p>hi</p>","createdAt":"2026-12-18T11:00:00Z","url":"u","author":{"login":"x","avatarUrl":null}}]},
      "latestReviews":{"nodes":[{"state":"APPROVED","author":{"login":"ann","avatarUrl":"https://a/3"}},{"state":"COMMENTED","author":{"login":"rev","avatarUrl":"https://a/2"}}]},
      "reviews":{"nodes":[
        {"id":"R1","state":"COMMENTED","body":"","submittedAt":"2026-12-18T11:30:00Z","author":{"login":"x"}},
        {"id":"R2","state":"APPROVED","body":"lgtm","submittedAt":"2026-12-18T09:00:00Z","author":{"login":"y"}},
        {"id":"R3","state":"PENDING","body":"draft","submittedAt":null,"author":{"login":"me"}}]},
      "reviewThreads":{"nodes":[{"id":"T1","isResolved":false,"isOutdated":false,"path":"a/b.swift","line":12,"startLine":null,"originalLine":12,"diffSide":"RIGHT",
        "comments":{"nodes":[{"id":"TC1","body":"nit","createdAt":"2026-12-18T12:00:00Z","author":{"login":"x","avatarUrl":"https://a/3"}}]}}]},
      "commits":{"nodes":[{"commit":{"oid":"abc123","statusCheckRollup":{"state":"FAILURE","contexts":{"nodes":[
        {"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/o/r/actions/runs/1/job/2","startedAt":"2026-12-18T10:00:00Z","completedAt":"2026-12-18T10:01:05Z","isRequired":true},
        {"__typename":"CheckRun","name":"lint","status":"IN_PROGRESS","conclusion":null,"detailsUrl":null,"isRequired":false},
        {"__typename":"CheckRun","name":"docs","status":"COMPLETED","conclusion":"SKIPPED","isRequired":false},
        {"__typename":"StatusContext","context":"buildkite/wip","state":"FAILURE","targetUrl":"https://bk","description":"Commit status","isRequired":false},
        {"__typename":"StatusContext","context":"rounds","state":"SUCCESS","targetUrl":null,"description":null,"isRequired":false}
      ]}}}}]}
    }}}}
    """

    func testDetailParsing() throws {
        let d = try XCTUnwrap(PRReviewParsing.detail(Data(detailJSON.utf8), key: PRKey(repo: "o/r", number: 9)))
        XCTAssertEqual(d.summary.title, "Add thing")
        XCTAssertEqual(d.viewer, "me")
        XCTAssertEqual(d.headSHA, "abc123")
        XCTAssertTrue(d.canMergeAsAdmin)
        XCTAssertEqual(d.labels.map(\.name), ["datalake"])
        XCTAssertEqual(d.reviewers.map(\.login), ["rev", "core"])
        // Asked people first; someone who reviewed and was asked again counts as asked.
        XCTAssertEqual(d.reviewerStates.map(\.person.login), ["rev", "core", "ann"])
        XCTAssertEqual(d.reviewerStates.map(\.state), ["REQUESTED", "REQUESTED", "APPROVED"])
        XCTAssertTrue(d.reviewerStates[1].isTeam)
        // Both kinds of check count (a legacy commit status is not a check run).
        XCTAssertEqual(d.checks.count, 5)
        XCTAssertEqual(d.failing, 2)
        XCTAssertEqual(d.pendingChecks, 1)
        XCTAssertEqual(d.passed, 1)
        XCTAssertEqual(d.skipped, 1)
        XCTAssertEqual(d.checks.first { $0.name == "build" }?.required, true)
        XCTAssertEqual(d.checks.first { $0.name == "build" }?.duration, 65)
        // The empty COMMENTED review and the pending one stay out; the rest is in date order.
        XCTAssertEqual(d.timeline.map(\.id), ["R2", "C1"])
        XCTAssertEqual(d.threads.first?.line, 12)
        XCTAssertEqual(d.threads.first?.comments.first?.author?.login, "x")
    }

    func testSearchParsing() {
        let json = """
        {"data":{"viewer":{"login":"me"},"search":{"nodes":[
          {"number":3,"title":"T","url":"https://github.com/o/r/pull/3","state":"OPEN","isDraft":true,"merged":false,"reviewDecision":null,
           "additions":1,"deletions":2,"changedFiles":1,"updatedAt":"2026-12-18T10:00:00Z","author":{"login":"a"},
           "repository":{"nameWithOwner":"o/r"},"comments":{"totalCount":4},
           "commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"PENDING"}}}]}},
          {}
        ]}}}
        """
        let r = PRReviewParsing.searchResults(Data(json.utf8))
        XCTAssertEqual(r.viewer, "me")
        XCTAssertEqual(r.prs.count, 1)
        XCTAssertEqual(r.prs[0].ci, "PENDING")
        XCTAssertEqual(r.prs[0].comments, 4)
        XCTAssertEqual(PRQueueSection.of(r.prs[0]), .drafts)
    }

    func testQueueSections() {
        func pr(_ state: String, draft: Bool = false, _ decision: String? = nil) -> PRSummary {
            PRSummary(key: PRKey(repo: "o/r", number: 1), title: "", author: nil, state: state, isDraft: draft,
                      reviewDecision: decision, ci: nil, additions: 0, deletions: 0, changedFiles: 0, comments: 0, updatedAt: nil)
        }
        XCTAssertEqual(PRQueueSection.of(pr("OPEN")), .toReview)
        XCTAssertEqual(PRQueueSection.of(pr("OPEN", "APPROVED")), .approved)
        XCTAssertEqual(PRQueueSection.of(pr("OPEN", "CHANGES_REQUESTED")), .changes)
        XCTAssertEqual(PRQueueSection.of(pr("MERGED", "APPROVED")), .done)
        XCTAssertEqual(PRQueueSection.of(pr("OPEN", draft: true)), .drafts)
    }

    func testFilesParsing() {
        let json = """
        [{"filename":"a/b.swift","status":"modified","additions":3,"deletions":1,"patch":"@@ -1 +1 @@\\n-a\\n+b"},
         {"filename":"img.png","status":"added","additions":0,"deletions":0},
         {"filename":"new/name.txt","previous_filename":"old.txt","status":"renamed","additions":0,"deletions":0}]
        """
        let files = PRReviewParsing.files(Data(json.utf8))
        XCTAssertEqual(files.map(\.statusLetter), ["M", "A", "R"])
        XCTAssertNil(files[1].patch)
        XCTAssertEqual(files[2].previousPath, "old.txt")
    }

    // MARK: Diff

    func testDiffNumbersAndAnchors() {
        let patch = "@@ -10,3 +20,4 @@ func f()\n keep\n-gone\n+new1\n+new2\n tail\n\\ No newline at end of file"
        let rows = PRDiff.parse(patch)
        XCTAssertEqual(rows.map(\.kind), [.hunk, .context, .removed, .added, .added, .context, .note])
        XCTAssertEqual(rows[1].old, 10); XCTAssertEqual(rows[1].new, 20)
        XCTAssertEqual(rows[2].old, 11); XCTAssertNil(rows[2].new)
        XCTAssertEqual(rows[3].new, 21); XCTAssertEqual(rows[4].new, 22)
        XCTAssertEqual(rows[5].old, 12); XCTAssertEqual(rows[5].new, 23)
        XCTAssertEqual(rows[2].anchor?.side, "LEFT"); XCTAssertEqual(rows[2].anchor?.line, 11)
        XCTAssertEqual(rows[3].anchor?.side, "RIGHT"); XCTAssertEqual(rows[3].anchor?.line, 21)
        XCTAssertNil(rows[0].anchor); XCTAssertNil(rows[6].anchor)
    }

    func testDiffTwoHunksAndTrailingNewline() {
        let rows = PRDiff.parse("@@ -1 +1 @@\n-a\n+b\n@@ -50,2 +50,2 @@\n x\n-y\n+z\n")
        XCTAssertEqual(rows.last?.kind, .added)
        XCTAssertEqual(rows.first { $0.kind == .removed && $0.text == "y" }?.old, 51)
        XCTAssertEqual(rows.last?.new, 51)
    }

    func testExcerpt() {
        let rows = PRDiff.parse("@@ -1,2 +1,2 @@\n a\n-b\n+c")
        XCTAssertEqual(PRDiff.excerpt(rows, side: "RIGHT", from: 1, to: 2), " a\n+c")
    }

    // MARK: File tree

    func testTreeCollapsesSingleFolderChains() {
        func f(_ p: String) -> PRFile { PRFile(path: p, previousPath: nil, status: "modified", additions: 1, deletions: 0, patch: nil) }
        let tree = PRFileTree.build([f("infra/env/prod/a.tf"), f("infra/env/prod/b.tf"), f("infra/projects/SPEC.md"), f("README.md")])
        // infra holds two folders, so it stays one row; env/prod runs together.
        XCTAssertEqual(tree.map(\.name), ["infra", "README.md"])
        XCTAssertEqual(tree[0].children.map(\.name), ["env/prod", "projects"])
        XCTAssertEqual(tree[0].children[0].children.map(\.name), ["a.tf", "b.tf"])
        XCTAssertEqual(tree[0].fileCount, 3)
        let rows = PRFileTree.rows(tree, folded: ["infra/env/prod"])
        XCTAssertEqual(rows.map(\.node.name), ["infra", "env/prod", "projects", "SPEC.md", "README.md"])
        XCTAssertEqual(rows.map(\.depth), [0, 1, 1, 2, 0])
    }

    func testLoneTopFolderMergesIntoOneRow() {
        func f(_ p: String) -> PRFile { PRFile(path: p, previousPath: nil, status: "added", additions: 1, deletions: 0, patch: nil) }
        let tree = PRFileTree.build([f("src/lib/a.ts"), f("src/lib/b.ts")])
        XCTAssertEqual(tree.map(\.name), ["src/lib"])
        XCTAssertEqual(tree[0].children.count, 2)
    }

    func testFilter() {
        func f(_ p: String) -> PRFile { PRFile(path: p, previousPath: nil, status: "added", additions: 0, deletions: 0, patch: nil) }
        XCTAssertEqual(PRFileTree.filtered([f("a/Readme.md"), f("b/x.swift")], "READ").map(\.path), ["a/Readme.md"])
        XCTAssertEqual(PRFileTree.filtered([f("a")], "  ").count, 1)
    }

    // MARK: Description

    func testBodyUsesSignedPictureAddresses() {
        let html = #"<p><a href="x"><img src="https://private-user-images.githubusercontent.com/1/2.png?jwt=a&amp;b=c" alt="x"></a></p>"#
        let blocks = PRBody.blocks(markdown: "Intro\n\n![x](https://github.com/user-attachments/assets/abc)\n\nOutro", html: html)
        XCTAssertEqual(blocks.count, 3)
        guard case .text(_, let intro) = blocks[0], case .image(_, let url, _) = blocks[1], case .text(_, let outro) = blocks[2] else {
            return XCTFail("expected text, image, text: \(blocks)")
        }
        XCTAssertEqual(intro, "Intro")
        XCTAssertEqual(outro, "Outro")
        XCTAssertEqual(url, "https://private-user-images.githubusercontent.com/1/2.png?jwt=a&b=c")
    }

    func testBodyKeepsAddressesWhenCountsDiffer() {
        let blocks = PRBody.blocks(markdown: "![a](https://x/a.png) ![b](https://x/b.png)", html: "<img src=\"https://s/only.png\">")
        let urls = blocks.compactMap { b -> String? in if case .image(_, let u, _) = b { return u } else { return nil } }
        XCTAssertEqual(urls, ["https://x/a.png", "https://x/b.png"])
    }

    func testBodyCleansHTMLAndComments() {
        let blocks = PRBody.blocks(markdown: "<!-- template -->\n<details><summary>More</summary>\n\nHidden **text**\n</details>\n[![badge](https://b/x.svg)](https://link)")
        guard case .text(_, let t)? = blocks.first else { return XCTFail() }
        XCTAssertFalse(t.contains("template"))
        XCTAssertFalse(t.contains("<details"))
        XCTAssertTrue(t.contains("**More**"))
        XCTAssertTrue(t.contains("Hidden **text**"))
        guard case .image(_, let url, _)? = blocks.last else { return XCTFail("the badge's link wrapper should go") }
        XCTAssertEqual(url, "https://b/x.svg")
    }

    func testBodyImgTagWithoutMarkdown() {
        let blocks = PRBody.blocks(markdown: #"<img width="400" alt="shot" src="https://user-images/x.png">"#)
        guard case .image(_, let url, let alt)? = blocks.first else { return XCTFail() }
        XCTAssertEqual(url, "https://user-images/x.png")
        XCTAssertEqual(alt, "shot")
    }

    // MARK: Chat context

    func testCitationParsing() {
        XCTAssertEqual(PRReviewChat.parseCitation("`src/a.swift:42`")?.line, 42)
        XCTAssertEqual(PRReviewChat.parseCitation("src/a.swift:42-50")?.path, "src/a.swift")
        XCTAssertNil(PRReviewChat.parseCitation("http://x"))
        XCTAssertNil(PRReviewChat.parseCitation("note: later"))
    }

    func testReferences() {
        XCTAssertEqual(PRReviewChat.lineReference(path: "a.swift", from: 5, to: 5), "`a.swift:5`")
        XCTAssertEqual(PRReviewChat.lineReference(path: "a.swift", from: 9, to: 5), "`a.swift:5-9`")
        XCTAssertTrue(PRReviewChat.commentReference(author: "bo", path: "a.swift", line: 3, body: "fix this").contains("@bo's comment on `a.swift:3`"))
    }

    // MARK: gh calls

    private actor Calls {
        var all: [(args: [String], stdin: String?)] = []
        func add(_ a: [String], _ s: Data?) { all.append((a, s.flatMap { String(data: $0, encoding: .utf8) })) }
        func first() -> (args: [String], stdin: String?)? { all.first }
        func count() -> Int { all.count }
        func queries() -> [String] { all.compactMap { $0.args.first { $0.hasPrefix("q=") } } }
    }

    func testSubmitReviewSendsOneReviewWithItsComments() async throws {
        let calls = Calls()
        let gh: PRReviewClient.GH = { args, stdin in
            await calls.add(args, stdin)
            return GHOutput(status: 0, stdout: "{}", stderr: "")
        }
        let c = PRDraftComment(path: "a.swift", line: 12, startLine: 10, side: "RIGHT", body: "why?")
        try await PRReviewClient.submitReview(PRKey(repo: "o/r", number: 4), headSHA: "sha", verdict: .requestChanges,
                                              body: "see below", comments: [c], gh: gh)
        let firstCall = await calls.first()
        let call = try XCTUnwrap(firstCall)
        XCTAssertEqual(call.args, ["api", "-X", "POST", "repos/o/r/pulls/4/reviews", "--input", "-"])
        let body = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(try XCTUnwrap(call.stdin).utf8)) as? [String: Any])
        XCTAssertEqual(body["event"] as? String, "REQUEST_CHANGES")
        XCTAssertEqual(body["commit_id"] as? String, "sha")
        let comments = try XCTUnwrap(body["comments"] as? [[String: Any]])
        XCTAssertEqual(comments.first?["line"] as? Int, 12)
        XCTAssertEqual(comments.first?["start_line"] as? Int, 10)
        XCTAssertEqual(comments.first?["side"] as? String, "RIGHT")
    }

    func testSingleLineCommentHasNoStartLine() async throws {
        let calls = Calls()
        let gh: PRReviewClient.GH = { args, stdin in await calls.add(args, stdin); return GHOutput(status: 0, stdout: "{}", stderr: "") }
        try await PRReviewClient.lineComment(PRKey(repo: "o/r", number: 4), headSHA: "sha",
                                             PRDraftComment(path: "a", line: 3, startLine: 3, side: "LEFT", body: "b"), gh: gh)
        let firstCall = await calls.first()
        let call = try XCTUnwrap(firstCall)
        XCTAssertEqual(call.args[3], "repos/o/r/pulls/4/comments")
        let body = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(try XCTUnwrap(call.stdin).utf8)) as? [String: Any])
        XCTAssertNil(body["start_line"])
        XCTAssertEqual(body["side"] as? String, "LEFT")
    }

    func testMergeArgs() async throws {
        let calls = Calls()
        let gh: PRReviewClient.GH = { args, stdin in await calls.add(args, stdin); return GHOutput(status: 0, stdout: "", stderr: "") }
        try await PRReviewClient.merge(PRKey(repo: "o/r", number: 4), method: .squash, admin: true, gh: gh)
        let firstCall = await calls.first()
        let args = try XCTUnwrap(firstCall).args
        XCTAssertEqual(args, ["pr", "merge", "https://github.com/o/r/pull/4", "--squash", "--admin"])
    }

    func testReviewerRequestArgs() async throws {
        let calls = Calls()
        let gh: PRReviewClient.GH = { args, stdin in await calls.add(args, stdin); return GHOutput(status: 0, stdout: "", stderr: "") }
        try await PRReviewClient.requestReviewers(PRKey(repo: "o/r", number: 4), logins: ["ann"], gh: gh)
        try await PRReviewClient.removeReviewers(PRKey(repo: "o/r", number: 4), logins: ["bob"], gh: gh)
        try await PRReviewClient.requestReviewers(PRKey(repo: "o/r", number: 4), logins: [], gh: gh)
        let first = await calls.first()
        XCTAssertEqual(try XCTUnwrap(first).args, ["api", "-X", "POST", "repos/o/r/pulls/4/requested_reviewers", "--input", "-"])
        XCTAssertTrue(try XCTUnwrap(first?.stdin).contains("\"ann\""))
        let all = await calls.count()
        XCTAssertEqual(all, 2, "asking nobody makes no call")
    }

    func testFailureCarriesGHsMessage() async {
        let gh: PRReviewClient.GH = { _, _ in GHOutput(status: 1, stdout: "", stderr: "HTTP 403: Resource not accessible\n") }
        do {
            try await PRReviewClient.comment(PRKey(repo: "o/r", number: 1), body: "x", gh: gh)
            XCTFail("should have thrown")
        } catch {
            XCTAssertEqual(error.localizedDescription, "HTTP 403: Resource not accessible")
        }
    }

    func testQueueNormalizesAndDedupes() async throws {
        let calls = Calls()
        let node = """
        {"number":1,"title":"A","url":"https://github.com/o/r/pull/1","state":"OPEN","isDraft":false,"updatedAt":"2026-12-18T10:00:00Z","repository":{"nameWithOwner":"o/r"}}
        """
        let gh: PRReviewClient.GH = { args, stdin in
            await calls.add(args, stdin)
            return GHOutput(status: 0, stdout: "{\"data\":{\"viewer\":{\"login\":\"me\"},\"search\":{\"nodes\":[\(node)]}}}", stderr: "")
        }
        let r = try await PRReviewClient.queue(queries: ["review-requested:@me", "is:pr author:@me"], pinned: [], gh: gh)
        XCTAssertEqual(r.prs.count, 1, "the same PR from two searches shows once")
        XCTAssertEqual(r.viewer, "me")
        let qs = await calls.queries()
        XCTAssertEqual(qs, ["q=is:pr review-requested:@me", "q=is:pr author:@me"])
    }

    func testPinnedQueryRefusesUnsafeNames() {
        let q = PRReviewClient.pinnedQuery([PRKey(repo: "o/r", number: 1), PRKey(repo: "o/\"; evil", number: 2)])
        XCTAssertTrue(q.contains("p0: repository(owner: \"o\", name: \"r\")"))
        XCTAssertFalse(q.contains("evil"))
    }

    @MainActor
    func testModelSubmitClearsDraftsOnlyOnSuccess() async throws {
        let model = PRReviewModel()
        let key = PRKey(repo: "o/r", number: 4)
        var fail = true
        model.gh = { args, _ in
            if args.contains("graphql") { return GHOutput(status: 1, stdout: "", stderr: "no detail") }
            return fail ? GHOutput(status: 1, stdout: "", stderr: "denied") : GHOutput(status: 0, stdout: "{}", stderr: "")
        }
        model.queueComment(key, PRDraftComment(path: "a", line: 1, side: "RIGHT", body: "x"))
        let first = await model.submitReview(key, verdict: .comment, body: "")
        XCTAssertFalse(first)
        XCTAssertEqual(model.drafts[key.id]?.count, 1, "a failed review keeps the queued comments")
        XCTAssertEqual(model.actionMessage[key.id]?.isError, true)
        fail = false
        let second = await model.submitReview(key, verdict: .comment, body: "")
        XCTAssertTrue(second)
        XCTAssertNil(model.drafts[key.id])
    }
}

final class PRReviewBuddyTests: XCTestCase {
    func testBuddyRoundTripAndAttachment() throws {
        let a = PRKey("o/r#1")!, b = PRKey("o/r#2")!
        var buddy = PRReviewBuddy(name: "Reviewer", emoji: "🦉", thread: MateLink(threadID: "t1", link: nil))
        buddy.prs = [a.id, b.id]
        var cfg = PRReviewConfig()
        cfg.buddies = [buddy]
        cfg.activeBuddy = buddy.id
        let back = try JSONDecoder().decode(PRReviewConfig.self, from: JSONEncoder().encode(cfg))
        XCTAssertEqual(back, cfg)
        XCTAssertEqual(back.shownBuddy?.name, "Reviewer")
        XCTAssertEqual(back.buddies(attachedTo: a).count, 1)
        XCTAssertTrue(back.buddies(attachedTo: PRKey("o/r#3")!).isEmpty)
    }

    func testOlderConfigWithoutBuddiesDecodes() throws {
        let cfg = try JSONDecoder().decode(PRReviewConfig.self, from: Data("{\"queries\":[],\"pinned\":[]}".utf8))
        XCTAssertTrue(cfg.allBuddies.isEmpty)
        XCTAssertNil(cfg.shownBuddy)
    }

    func testBuddyOpeningNamesTheBuddyAndStartsNoReview() {
        let p = PRReviewChat.buddyOpening(name: "Owl", repo: "o/r")
        XCTAssertTrue(p.contains("\"Owl\""))
        XCTAssertTrue(p.contains("Don't start reviewing"))
    }
}

final class PRReviewQueueRulesTests: XCTestCase {
    private func pr(_ n: Int, by: String) -> PRSummary {
        PRSummary(key: PRKey(repo: "o/r", number: n), title: "t", author: PRPerson(login: by, avatarURL: nil), state: "OPEN",
                  isDraft: false, reviewDecision: nil, ci: nil, additions: 0, deletions: 0, changedFiles: 0, comments: 0, updatedAt: nil)
    }

    @MainActor func testOwnPRsStayOutUnlessPinnedOrAsked() {
        let all = [pr(1, by: "me"), pr(2, by: "Other"), pr(3, by: "ME")]
        let pinned = [PRKey(repo: "o/r", number: 3)]
        XCTAssertEqual(PRReviewModel.withoutOwn(all, viewer: "me", pinned: pinned, showsOwn: false).map(\.key.number), [2, 3])
        XCTAssertEqual(PRReviewModel.withoutOwn(all, viewer: "me", pinned: [], showsOwn: true).count, 3)
    }

    @MainActor func testHiddenReposLeaveTheQueue() {
        let model = PRReviewModel()
        var cfg = PRReviewConfig()
        cfg.hiddenRepos = ["o/r"]
        XCTAssertTrue(model.visibleQueue(config: cfg).isEmpty)
    }

    func testDefaultQueryIsReviewRequestsOnlyAndSummaryReadsLabels() {
        XCTAssertEqual(PRReviewConfig.defaultQueries, ["is:pr is:open review-requested:@me"])
        let d: [String: Any] = ["number": 4, "title": "x", "url": "https://github.com/o/r/pull/4",
                                "labels": ["nodes": [["name": "bug", "color": "d73a4a"]]]]
        XCTAssertEqual(PRReviewParsing.summary(d)?.labels, [PRLabel(name: "bug", colorHex: "d73a4a")])
    }

    func testReviewedByMeNeedsAReviewAndNoOpenRequest() {
        func pr(_ extra: [String: Any]) -> PRSummary? {
            PRReviewParsing.summary(["number": 1, "title": "x", "url": "https://github.com/o/r/pull/1"].merging(extra) { $1 })
        }
        XCTAssertEqual(pr([:])?.viewerReviewed, false)
        XCTAssertEqual(pr(["viewerLatestReview": ["state": "APPROVED"]])?.viewerReviewed, true)
        XCTAssertEqual(pr(["viewerLatestReview": ["state": "PENDING"]])?.viewerReviewed, false)
        XCTAssertEqual(pr(["viewerLatestReview": ["state": "COMMENTED"], "viewerLatestReviewRequest": ["id": "r"]])?.viewerReviewed, false)
    }
}

final class PRPresetTests: XCTestCase {
    func testPresetQueriesAndNames() {
        XCTAssertEqual(PRPreset.needsReview.queries, ["is:pr is:open review-requested:@me"])
        XCTAssertEqual(PRPreset.mine.queries, ["is:pr is:open author:@me"])
        var cfg = PRReviewConfig()
        cfg.preset = .mine
        let back = try? JSONDecoder().decode(PRReviewConfig.self, from: JSONEncoder().encode(cfg))
        XCTAssertEqual(back?.preset, .mine)
    }
}

@MainActor final class PRAdoptTests: XCTestCase {
    func testOldReviewBoardMovesIntoThePRSection() {
        let store = AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("adopt-\(UUID()).json"))
        var a = Board(name: "Reviews", symbol: "eye", columns: Board.personalColumns())
        a.review = PRReviewConfig()
        var b = Board(name: "Second", symbol: "eye", columns: Board.personalColumns())
        b.review = PRReviewConfig()
        var mine = Board(name: "Mine", symbol: "eye", columns: Board.personalColumns())
        var mr = PRReviewConfig(); mr.queries = ["is:pr is:open author:@me"]; mine.review = mr
        for x in [a, b, mine] { store.addBoardQuietly(x) }
        store.adoptExistingReviewBoards()
        XCTAssertEqual(store.board(a.id)?.review?.preset, .needsReview)
        XCTAssertNil(store.board(b.id)?.review?.preset, "only one board per slot")
        XCTAssertEqual(store.board(mine.id)?.review?.preset, .mine)
        XCTAssertEqual(store.board(a.id)?.name, "Reviews")
        store.adoptExistingReviewBoards()
        XCTAssertNil(store.board(b.id)?.review?.preset, "stable on a second run")
    }
}

final class PRChatBubbleTests: XCTestCase {
    func testHasChatForOwnThreadOrBuddy() {
        let a = PRKey(repo: "o/r", number: 1), b = PRKey(repo: "o/r", number: 2), c = PRKey(repo: "o/r", number: 3)
        var cfg = PRReviewConfig()
        cfg.threads = [a.id: MateLink(threadID: "t", link: nil)]
        var buddy = PRReviewBuddy(name: "x", emoji: "🦉", thread: MateLink(threadID: "u", link: nil))
        buddy.prs = [b.id]
        cfg.buddies = [buddy]
        XCTAssertTrue(cfg.hasChat(a)); XCTAssertTrue(cfg.hasChat(b)); XCTAssertFalse(cfg.hasChat(c))
    }
}

final class PRReviewBoardPolishTests: XCTestCase {
    private func pr(_ repo: String, _ n: Int, state: String = "OPEN", updated: TimeInterval = 100) -> PRSummary {
        PRSummary(key: PRKey(repo: repo, number: n), title: "t\(n)", author: nil, state: state, isDraft: false, reviewDecision: nil,
                  ci: nil, additions: 0, deletions: 0, changedFiles: 0, comments: 0, updatedAt: Date(timeIntervalSince1970: updated))
    }

    func testMergedAndClosedNeverShow() {
        let kept = PRReviewModel.openOnly([pr("a/b", 1), pr("a/b", 2, state: "MERGED"), pr("a/b", 3, state: "CLOSED")])
        XCTAssertEqual(kept.map(\.key.number), [1])
    }

    func testRepoOrderPutsMineFirstThenAtoZ() {
        var c = PRReviewConfig()
        c.repoOrder = ["z/last", "gone/repo", "m/mid"]
        XCTAssertEqual(c.orderedRepos(["b/b", "m/mid", "a/a", "z/last"]), ["z/last", "m/mid", "a/a", "b/b"])
    }

    func testDraggingARepoLandsItAboveTheTarget() {
        let order = ["a", "b", "c", "d"]
        XCTAssertEqual(PRReviewConfig.moving("d", before: "b", in: order), ["a", "d", "b", "c"])
        XCTAssertEqual(PRReviewConfig.moving("a", before: "d", in: order), ["b", "c", "a", "d"])
        XCTAssertEqual(PRReviewConfig.moving("b", before: "zzz", in: order), ["a", "c", "d", "b"])
    }

    func testUpdatedFlag() {
        var c = PRReviewConfig()
        XCTAssertFalse(c.isUpdated(pr("a/b", 1)), "nothing is flagged before the first read")
        c.seen = ["a/b#1": Date(timeIntervalSince1970: 100)]
        XCTAssertFalse(c.isUpdated(pr("a/b", 1, updated: 100)))
        XCTAssertTrue(c.isUpdated(pr("a/b", 1, updated: 200)))
        XCTAssertTrue(c.isUpdated(pr("a/b", 2)), "a PR never seen is new")
    }

    func testRetireHidesBuddyButKeepsIt() {
        var c = PRReviewConfig()
        var b = PRReviewBuddy(name: "x", emoji: "🐙", thread: MateLink(threadID: "t"))
        c.buddies = [b]
        XCTAssertEqual(c.liveBuddies.count, 1)
        b.retiredAt = .now
        c.buddies = [b]
        XCTAssertTrue(c.liveBuddies.isEmpty)
        XCTAssertEqual(c.retiredBuddies.count, 1)
        XCTAssertEqual(c.allBuddies.count, 1)
    }

    func testCollapsedAndOrderRoundTrip() throws {
        var c = PRReviewConfig()
        c.collapsedRepos = ["a/b"]; c.repoOrder = ["c/d"]; c.seen = ["a/b#1": Date(timeIntervalSince1970: 5)]
        let back = try JSONDecoder().decode(PRReviewConfig.self, from: JSONEncoder().encode(c))
        XCTAssertEqual(back, c)
    }

    func testQueueCacheRoundTrip() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("prq-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        let id = UUID()
        XCTAssertNil(PRQueueCache.load(board: id, in: dir))
        PRQueueCache.save([pr("a/b", 1)], board: id, in: dir)
        XCTAssertEqual(PRQueueCache.load(board: id, in: dir)?.map(\.key.number), [1])
    }

    func testActionPlaceholdersBothStyles() {
        var ctx = ReviewAction.Context(key: PRKey(repo: "o/r", number: 7))
        ctx.head = "feat/x"; ctx.base = "main"; ctx.title = "it's"
        let out = ReviewAction.expand("a {repo} $REPO_NAME ${PR_NUMBER} {head} $BASE_BRANCH {title} {owner}", context: ctx)
        XCTAssertEqual(out, "a 'o/r' 'r' '7' 'feat/x' 'main' 'it'\\''s' 'o'")
    }

    func testActionOutcomeReportsStatusAndTail() {
        let a = ReviewAction(title: "Go", symbol: nil, command: "x")
        let bad = ReviewActionRunner.outcome(a, prID: "o/r#1", result: ProcessOutput(status: 2, stdout: "", stderr: "boom"))
        XCTAssertFalse(bad.succeeded); XCTAssertEqual(bad.failure, "exited with status 2"); XCTAssertEqual(bad.output, "boom")
        let ok = ReviewActionRunner.outcome(a, prID: "o/r#1", result: ProcessOutput(status: 0, stdout: "done", stderr: ""))
        XCTAssertTrue(ok.succeeded); XCTAssertNil(ok.failure)
    }

    func testSharedActionsFallBackToBoardList() {
        let d = UserDefaults(suiteName: "prq-\(UUID().uuidString)")!
        let old = [ReviewAction(title: "Old", symbol: nil, command: "x")]
        XCTAssertEqual(ReviewAction.effective(boardActions: old, d).map(\.title), ["Old"])
        ReviewAction.save([ReviewAction(title: "New", symbol: nil, command: "y")], d)
        XCTAssertEqual(ReviewAction.effective(boardActions: old, d).map(\.title), ["New"])
        ReviewAction.save([], d)
        XCTAssertTrue(ReviewAction.effective(boardActions: old, d).isEmpty)
    }
}

final class LinearReviewLinkTests: XCTestCase {
    private let url = "https://linear.app/vitalize/review/fixci-run-the-argo-cd-render-check-as-its-own-step-when-k8s-changes-0e69d18e2464"

    func testParsesTheSlugWithoutItsId() {
        XCTAssertEqual(LinearReviewRef.slug(url), "fixci-run-the-argo-cd-render-check-as-its-own-step-when-k8s-changes")
        XCTAssertNil(LinearReviewRef.slug("https://linear.app/vitalize/issue/ABC-12/something"))
        XCTAssertNil(LinearReviewRef.slug("https://github.com/o/r/pull/1"))
    }

    func testMatchesATitleBySlug() {
        let slug = LinearReviewRef.slug(url)!
        XCTAssertTrue(LinearReviewRef.matches(title: "FixCI: run the Argo CD render check as its own step when k8s changes", slug: slug))
        XCTAssertFalse(LinearReviewRef.matches(title: "Something else entirely", slug: slug))
    }

    func testResolvesThroughASearch() async throws {
        let json = """
        {"data":{"viewer":{"login":"me"},"search":{"nodes":[
          {"number":9,"title":"Unrelated","state":"OPEN","isDraft":false,"url":"https://github.com/o/x/pull/9","repository":{"nameWithOwner":"o/x"}},
          {"number":42,"title":"FixCI: run the Argo CD render check as its own step when k8s changes","state":"OPEN","isDraft":false,"url":"https://github.com/o/infra/pull/42","repository":{"nameWithOwner":"o/infra"}}]}}}
        """
        let key = try await PRReviewClient.resolveLinearReview(url: url, gh: { _, _ in GHOutput(status: 0, stdout: json, stderr: "") })
        XCTAssertEqual(key, PRKey(repo: "o/infra", number: 42))
    }
}


final class PRQueueRowFlagTests: XCTestCase {
    func testOpenThreadsCountsOnlyUnresolvedByOpener() {
        func thread(_ resolved: Bool, _ login: String) -> [String: Any] {
            ["isResolved": resolved, "comments": ["nodes": [["author": ["login": login]]]]]
        }
        let d: [String: Any] = ["reviewThreads": ["nodes": [thread(false, "cursor"), thread(false, "cursor"), thread(true, "cursor"), thread(false, "Alice")]]]
        let counts = PRReviewParsing.openThreads(d)
        XCTAssertEqual(counts["cursor"], 2)
        XCTAssertEqual(counts["alice"], 1)
        var pr = PRSummary(key: PRKey(repo: "o/r", number: 1), title: "t", state: "OPEN", isDraft: false, additions: 0, deletions: 0, changedFiles: 0, comments: 0)
        pr.openThreads = counts
        XCTAssertEqual(ReviewBots.unresolved(pr, bots: ["cursor"]), 2)
        XCTAssertEqual(ReviewBots.unresolved(pr, bots: ["coderabbitai"]), 0)
    }

    func testShortAgo() {
        let now = Date()
        XCTAssertEqual(PRTimeAgo.short(now.addingTimeInterval(-300), now: now), "5m ago")
        XCTAssertEqual(PRTimeAgo.short(now.addingTimeInterval(-7200), now: now), "2h ago")
        XCTAssertEqual(PRTimeAgo.short(now.addingTimeInterval(-3 * 86400), now: now), "3d ago")
    }

    func testCompactAgo() {
        let now = Date()
        XCTAssertEqual(PRTimeAgo.compact(now.addingTimeInterval(-20), now: now), "now")
        XCTAssertEqual(PRTimeAgo.compact(now.addingTimeInterval(-300), now: now), "5m")
        XCTAssertEqual(PRTimeAgo.compact(now.addingTimeInterval(-7200), now: now), "2h")
        XCTAssertEqual(PRTimeAgo.compact(now.addingTimeInterval(-3 * 86400), now: now), "3d")
    }

    func testPrimaryCTAResolution() {
        func detail(
            state: String = "OPEN",
            decision: String? = "REVIEW_REQUIRED",
            mergeable: String = "MERGEABLE",
            mergeState: String = "CLEAN",
            checks: [PRCheck] = []
        ) -> PRDetail {
            let summary = PRSummary(
                key: PRKey(repo: "o/r", number: 12),
                title: "Refactor",
                author: PRPerson(login: "alice", avatarURL: nil),
                state: state,
                isDraft: false,
                reviewDecision: decision,
                ci: nil,
                additions: 10,
                deletions: 4,
                changedFiles: 2,
                comments: 0,
                updatedAt: nil
            )
            return PRDetail(
                nodeID: "PR_12",
                summary: summary,
                body: "",
                bodyHTML: "",
                baseRef: "main",
                headRef: "feat",
                headSHA: "abc",
                mergeable: mergeable,
                mergeState: mergeState,
                canMergeAsAdmin: true,
                labels: [],
                reviewers: [],
                timeline: [],
                threads: [],
                checks: checks,
                viewer: "me"
            )
        }

        let passing = [PRCheck(id: "1", name: "test", source: "Check", outcome: .passed, url: nil, required: true, duration: 10)]
        let failing = [PRCheck(id: "2", name: "lint", source: "Check", outcome: .failed, url: nil, required: true, duration: 5)]

        // Closed/merged PRs have no primary CTA.
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(state: "MERGED", decision: "APPROVED"), reviewFormOpen: false, pendingDraftCount: 0), .none)
        // Open review form or pending drafts ALWAYS promote Submit Review as sole primary CTA, even when approved and mergeable.
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(decision: "APPROVED", checks: passing), reviewFormOpen: true, pendingDraftCount: 0), .submitReview)
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(decision: "APPROVED", checks: passing), reviewFormOpen: false, pendingDraftCount: 2), .submitReview)
        // Approved + passing + mergeable -> Merge is primary.
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(decision: "APPROVED", checks: passing), reviewFormOpen: false, pendingDraftCount: 0), .merge)
        // Approved but failing CI or blocked/conflicting -> Review stays primary.
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(decision: "APPROVED", checks: failing), reviewFormOpen: false, pendingDraftCount: 0), .review)
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(decision: "APPROVED", mergeState: "BLOCKED", checks: passing), reviewFormOpen: false, pendingDraftCount: 0), .review)
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(decision: "APPROVED", mergeable: "CONFLICTING", checks: passing), reviewFormOpen: false, pendingDraftCount: 0), .review)
        // Unapproved open PR -> Review is primary.
        XCTAssertEqual(PRReviewPrimaryCTA.resolve(detail: detail(decision: "REVIEW_REQUIRED", checks: passing), reviewFormOpen: false, pendingDraftCount: 0), .review)
    }

    func testReviewerCountsAndPRStateMapping() {
        let states = [
            PRReviewerState(person: PRPerson(login: "a", avatarURL: nil), state: "APPROVED"),
            PRReviewerState(person: PRPerson(login: "b", avatarURL: nil), state: "CHANGES_REQUESTED"),
            PRReviewerState(person: PRPerson(login: "c", avatarURL: nil), state: "REQUESTED"),
            PRReviewerState(person: PRPerson(login: "d", avatarURL: nil), state: "REQUESTED"),
            PRReviewerState(person: PRPerson(login: "e", avatarURL: nil), state: "COMMENTED"),
        ]
        let counts = PRReviewerCounts.of(states)
        XCTAssertEqual(counts, PRReviewerCounts(approved: 1, changesRequested: 1, requested: 2, commented: 1))
        XCTAssertEqual(counts.total, 5)

        func summary(_ state: String, draft: Bool = false) -> PRSummary {
            PRSummary(key: PRKey(repo: "o/r", number: 1), title: "t", state: state, isDraft: draft,
                      additions: 0, deletions: 0, changedFiles: 0, comments: 0)
        }
        XCTAssertEqual(PRStyle.prState(summary("OPEN")), .open)
        XCTAssertEqual(PRStyle.prState(summary("OPEN", draft: true)), .draft)
        XCTAssertEqual(PRStyle.prState(summary("MERGED")), .merged)
        XCTAssertEqual(PRStyle.prState(summary("CLOSED")), .closed)
    }
}

@MainActor
final class PRReviewWorkspaceLayoutTests: XCTestCase {
    private var dir: URL!
    private var windows: [NSWindow] = []

    override func setUpWithError() throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("pr-review-layout-\(UUID())")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        for w in windows {
            w.orderOut(nil)
            w.contentView = nil
        }
        windows.removeAll()
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    private func spin(_ seconds: TimeInterval) {
        let end = Date().addingTimeInterval(seconds)
        while Date() < end { RunLoop.main.run(mode: .default, before: end) }
    }

    private func saveSnapshot(of window: NSWindow, to path: String) throws {
        guard let contentView = window.contentView else { XCTFail("missing contentView"); return }
        contentView.layoutSubtreeIfNeeded()
        let bounds = contentView.bounds
        let scale = Int(max(window.backingScaleFactor, 2))
        let rep = try XCTUnwrap(NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: Int(bounds.width) * scale,
            pixelsHigh: Int(bounds.height) * scale,
            bitsPerSample: 8,
            samplesPerPixel: 4,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: .deviceRGB,
            bytesPerRow: 0,
            bitsPerPixel: 0
        ))
        rep.size = bounds.size
        contentView.cacheDisplay(in: bounds, to: rep)
        let png = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
        try png.write(to: URL(fileURLWithPath: path))
    }

    private func mockGH(approvedReady: Bool) -> PRReviewClient.GH {
        let iso = ISO8601DateFormatter()
        let t2m = iso.string(from: Date().addingTimeInterval(-120))
        let t18m = iso.string(from: Date().addingTimeInterval(-1080))
        let t3h = iso.string(from: Date().addingTimeInterval(-10800))
        let t1d = iso.string(from: Date().addingTimeInterval(-86400))

        let queueJSON = """
        {"data":{"viewer":{"login":"tanner"},"search":{"nodes":[
          {"number":214,"title":"S5: PR Review workspace 2-band header, Maple CI strip & Review Bar","url":"https://github.com/sidpremkumar/clawban/pull/214","state":"OPEN","isDraft":false,"merged":false,"reviewDecision":"\(approvedReady ? "APPROVED" : "REVIEW_REQUIRED")","additions":184,"deletions":62,"changedFiles":4,"updatedAt":"\(t2m)","author":{"login":"sidpremkumar"},"repository":{"nameWithOwner":"sidpremkumar/clawban"},"comments":{"totalCount":3},"labels":{"nodes":[{"name":"ui","color":"0e8a16"},{"name":"design-system","color":"5319e7"}]},"reviewThreads":{"nodes":[{"isResolved":false,"comments":{"nodes":[{"author":{"login":"cursor"}}]}}]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"\(approvedReady ? "SUCCESS" : "FAILURE")"}}}]}},
          {"number":215,"title":"S6: Settings, Board Settings & Quick Task SheetChrome polish","url":"https://github.com/sidpremkumar/clawban/pull/215","state":"OPEN","isDraft":false,"merged":false,"reviewDecision":"APPROVED","additions":92,"deletions":28,"changedFiles":3,"updatedAt":"\(t18m)","author":{"login":"alex"},"repository":{"nameWithOwner":"sidpremkumar/clawban"},"comments":{"totalCount":1},"labels":{"nodes":[{"name":"polish","color":"1d76db"}]},"reviewThreads":{"nodes":[]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]}},
          {"number":88,"title":"Cache CI build artifacts across runner pools","url":"https://github.com/acme/infra/pull/88","state":"OPEN","isDraft":true,"merged":false,"reviewDecision":null,"additions":41,"deletions":12,"changedFiles":2,"updatedAt":"\(t3h)","author":{"login":"maya"},"repository":{"nameWithOwner":"acme/infra"},"comments":{"totalCount":0},"labels":{"nodes":[{"name":"infra","color":"fbca04"}]},"reviewThreads":{"nodes":[]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"PENDING"}}}]}},
          {"number":84,"title":"Harden webhook HMAC validation for Linear retries","url":"https://github.com/acme/infra/pull/84","state":"OPEN","isDraft":false,"merged":false,"reviewDecision":"CHANGES_REQUESTED","additions":55,"deletions":19,"changedFiles":2,"updatedAt":"\(t1d)","author":{"login":"devon"},"repository":{"nameWithOwner":"acme/infra"},"comments":{"totalCount":4},"labels":{"nodes":[{"name":"security","color":"d73a4a"}]},"reviewThreads":{"nodes":[]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]}}
        ]}}}
        """

        let checksJSON = approvedReady
            ? """
              {"__typename":"CheckRun","name":"xcodebuild test","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://github.com/sidpremkumar/clawban/actions/runs/100/job/1","startedAt":"2026-12-21T10:00:00Z","completedAt":"2026-12-21T10:02:14Z","isRequired":true},
              {"__typename":"CheckRun","name":"SwiftLint","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://github.com/sidpremkumar/clawban/actions/runs/100/job/2","startedAt":"2026-12-21T10:00:00Z","completedAt":"2026-12-21T10:00:22Z","isRequired":true},
              {"__typename":"CheckRun","name":"No LazyVStack guard","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":null,"startedAt":"2026-12-21T10:00:00Z","completedAt":"2026-12-21T10:00:08Z","isRequired":true}
              """
            : """
              {"__typename":"CheckRun","name":"xcodebuild test","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/sidpremkumar/clawban/actions/runs/100/job/1","startedAt":"2026-12-21T10:00:00Z","completedAt":"2026-12-21T10:02:14Z","isRequired":true},
              {"__typename":"CheckRun","name":"SwiftLint","status":"IN_PROGRESS","conclusion":null,"detailsUrl":null,"isRequired":false},
              {"__typename":"CheckRun","name":"No LazyVStack guard","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":null,"startedAt":"2026-12-21T10:00:00Z","completedAt":"2026-12-21T10:00:08Z","isRequired":true},
              {"__typename":"CheckRun","name":"macOS Universal build","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":null,"startedAt":"2026-12-21T10:00:00Z","completedAt":"2026-12-21T10:01:40Z","isRequired":true},
              {"__typename":"StatusContext","context":"docs/preview","state":"SUCCESS","targetUrl":"https://example.com","description":"Preview deployed","isRequired":false},
              {"__typename":"StatusContext","context":"perf/column-window","state":"SUCCESS","targetUrl":null,"description":"0ms stall","isRequired":false}
              """

        let detailJSON = """
        {"data":{"viewer":{"login":"tanner"},"repository":{"pullRequest":{
          "id":"PR_214","number":214,"title":"S5: PR Review workspace 2-band header, Maple CI strip & Review Bar","url":"https://github.com/sidpremkumar/clawban/pull/214",
          "body":"Collapses the 6 stacked PR header bands into 2 compact bands + a single-line collapsible Maple CI/meta strip, and enforces strictly ONE state-smart filled primary CTA in `PRReviewBar`.\\n\\n- Band 1: 36pt `WorkspaceHeader` with `PRStateIcon`, title, `#214`, and icon actions\\n- Band 2: compact state, author, `head -> base` refs, and right-aligned `[Conversation | Files +add -del]` toggle\\n- Strip: single 28pt tabular mono row (`CI`, `Rev`, labels), expands on click\\n- Bar: strictly one filled primary CTA (`Submit Review`, `Merge`, or `Review`)",
          "bodyHTML":"",
          "state":"OPEN","isDraft":false,"merged":false,"baseRefName":"main","headRefName":"feat/pr-review-workspace","headRefOid":"deadbeef01",
          "additions":184,"deletions":62,"changedFiles":4,"reviewDecision":"\(approvedReady ? "APPROVED" : "REVIEW_REQUIRED")","mergeable":"MERGEABLE","mergeStateStatus":"\(approvedReady ? "CLEAN" : "BLOCKED")",
          "viewerCanMergeAsAdmin":true,"updatedAt":"\(t2m)",
          "author":{"login":"sidpremkumar","avatarUrl":null},
          "labels":{"nodes":[{"name":"ui","color":"0e8a16"},{"name":"design-system","color":"5319e7"}]},
          "reviewRequests":{"nodes":[{"requestedReviewer":{"__typename":"User","login":"alex","avatarUrl":null}}]},
          "comments":{"totalCount":2,"nodes":[
            {"id":"C1","body":"Collapsed header saves ~190pt above the fold even when a check is failing.","bodyHTML":"","createdAt":"\(t18m)","url":"https://github.com/sidpremkumar/clawban/pull/214#issuecomment-1","author":{"login":"maya","avatarUrl":null}}
          ]},
          "latestReviews":{"nodes":[{"state":"APPROVED","author":{"login":"tanner","avatarUrl":null}}]},
          "reviews":{"nodes":[
            {"id":"R1","state":"APPROVED","body":"Header density and single-CTA hierarchy look super crisp.","submittedAt":"\(t18m)","author":{"login":"tanner","avatarUrl":null}}
          ]},
          "reviewThreads":{"nodes":[
            {"id":"T1","isResolved":false,"isOutdated":false,"path":"Sources/Clawban/Views/PRDetailView.swift","line":14,"startLine":null,"originalLine":14,"diffSide":"RIGHT",
             "comments":{"nodes":[{"id":"TC1","body":"Confirm `Merge` downgrades to secondary hairline while `reviewForm` is open.","createdAt":"\(t18m)","author":{"login":"cursor","avatarUrl":null}}]}}
          ]},
          "commits":{"nodes":[{"commit":{"oid":"deadbeef01","statusCheckRollup":{"state":"\(approvedReady ? "SUCCESS" : "FAILURE")","contexts":{"nodes":[\(checksJSON)]}}}}]}
        }}}}
        """

        let filesJSON = """
        [
          {"filename":"Sources/Clawban/Views/PRDetailView.swift","status":"modified","additions":112,"deletions":34,
           "patch":"@@ -10,8 +10,12 @@ struct PRDetailView: View {\\n     var key: PRKey\\n     var model: PRReviewModel\\n-    @State private var checksOpen: Bool?\\n+    @State private var stripOpen = false\\n+    @State private var copiedLink = false\\n \\n     var body: some View {\\n         VStack(spacing: 0) {\\n-            header(d)\\n+            headerBandOne(d)\\n+            headerBandTwo(d)\\n+            mapleCIStrip(d)\\n             Rectangle().fill(Theme.hairline).frame(height: 1)"},
          {"filename":"Sources/Clawban/Views/PRFilesView.swift","status":"modified","additions":42,"deletions":16,
           "patch":"@@ -570,7 +570,7 @@ private struct PRLineComposer: View {\\n                 Button(\\"Add to Review\\") { queue(text) }\\n-                    .disabled(trimmed.isEmpty)\\n+                    .buttonStyle(ActionButtonStyle(tier: .secondary))\\n                 Button(\\"Comment Now\\") { post() }\\n-                    .buttonStyle(.borderedProminent)\\n+                    .buttonStyle(ActionButtonStyle(tier: .primary))"},
          {"filename":"Sources/Clawban/Views/PRReviewBoardView.swift","status":"modified","additions":20,"deletions":8,"patch":"@@ -1,3 +1,3 @@\\n-struct PRStatusPill\\n+struct PRQueueRow"},
          {"filename":"Sources/Clawban/Views/PRChatPane.swift","status":"modified","additions":10,"deletions":4,"patch":"@@ -45,3 +45,3 @@\\n-HStack(spacing: 8)\\n+WorkspaceHeader"}
        ]
        """

        return { args, _ in
            if args.contains(where: { $0.contains("/files") }) {
                return GHOutput(status: 0, stdout: filesJSON, stderr: "")
            }
            if args.contains(where: { $0.contains("pullRequest(number:") }) {
                return GHOutput(status: 0, stdout: detailJSON, stderr: "")
            }
            return GHOutput(status: 0, stdout: queueJSON, stderr: "")
        }
    }

    private func mountWorkspace(
        approvedReady: Bool = false,
        initialTab: PRDetailView.Tab = .conversation,
        initialStripOpen: Bool = false,
        initialReviewOpen: Bool = false,
        initialComposingLine: Int? = nil,
        addDraft: Bool = false,
        chatHidden: Bool = false
    ) async -> NSWindow {
        let store = AppStore(fileURL: dir.appendingPathComponent("store-\(UUID()).json"))
        var board = Board(name: "Needs My Review", symbol: "eye", columns: Board.personalColumns())
        var cfg = PRReviewConfig()
        cfg.selected = PRKey(repo: "sidpremkumar/clawban", number: 214)
        cfg.chatHidden = chatHidden ? true : nil
        cfg.actions = [
            ReviewAction(title: "Checkout", symbol: "arrow.triangle.branch", command: "gh pr checkout {number}"),
            ReviewAction(title: "Run CI", symbol: "play.fill", command: "gh pr checks {number}"),
        ]
        board.review = cfg
        board.t3 = T3Link(projectID: "demo-proj", projectTitle: "clawban", workspaceRoot: "/tmp/clawban")
        store.addBoardQuietly(board)
        let agents = AgentMonitor(store: store)

        let model = PRReviewModel.forBoard(board.id)
        model.gh = mockGH(approvedReady: approvedReady)
        await model.refreshQueue(config: cfg, force: true)
        let key = PRKey(repo: "sidpremkumar/clawban", number: 214)
        await model.loadDetail(key, force: true)
        await model.loadFiles(key, force: true)
        if addDraft {
            model.queueComment(key, PRDraftComment(path: "Sources/Clawban/Views/PRDetailView.swift", line: 16, side: "RIGHT", body: "Love the 28pt collapsed strip."))
        }

        let view = PRReviewBoardView(
            board: board,
            initialTab: initialTab,
            initialStripOpen: initialStripOpen,
            initialReviewOpen: initialReviewOpen,
            initialComposingLine: initialComposingLine
        )
        .environment(store)
        .environment(agents)
        .environment(ThemeStore.shared)

        let window = NSWindow.forTest(NSRect(x: 40, y: 40, width: 1380, height: 820))
        window.contentView = NSHostingView(rootView: view)
        window.orderFrontRegardless()
        windows.append(window)
        // Yield @MainActor so SwiftUI .task and Task.detached diff parsing complete cleanly before snapshotting.
        try? await Task.sleep(for: .milliseconds(350))
        spin(0.15)
        try? await Task.sleep(for: .milliseconds(150))
        spin(0.1)
        return window
    }

    func testPRReviewWorkspaceRendersAllStatesAndCapturesProof() async throws {
        let capture = ProcessInfo.processInfo.environment["CLAWBAN_CAPTURE_S5_PROOF"] == "1"

        let convWindow = await mountWorkspace(
            approvedReady: false,
            initialTab: .conversation,
            initialStripOpen: false,
            initialReviewOpen: false
        )
        XCTAssertNotNil(convWindow.contentView)
        if capture {
            try saveSnapshot(of: convWindow, to: "/tmp/proof-s5-pr-conversation.png")
        }

        let filesWindow = await mountWorkspace(
            approvedReady: false,
            initialTab: .files,
            initialStripOpen: true,
            initialReviewOpen: false,
            initialComposingLine: 16,
            chatHidden: true
        )
        XCTAssertNotNil(filesWindow.contentView)
        if capture {
            try saveSnapshot(of: filesWindow, to: "/tmp/proof-s5-pr-files.png")
        }

        let reviewFormWindow = await mountWorkspace(
            approvedReady: true,
            initialTab: .conversation,
            initialStripOpen: false,
            initialReviewOpen: true,
            addDraft: true
        )
        XCTAssertNotNil(reviewFormWindow.contentView)
        if capture {
            try saveSnapshot(of: reviewFormWindow, to: "/tmp/proof-s5-pr-review-form.png")
        }

        if capture {
            let mergePrimaryWindow = await mountWorkspace(
                approvedReady: true,
                initialTab: .conversation,
                initialStripOpen: false,
                initialReviewOpen: false
            )
            try saveSnapshot(of: mergePrimaryWindow, to: "/tmp/proof-s5-pr-merge-primary.png")
        }
    }
}
