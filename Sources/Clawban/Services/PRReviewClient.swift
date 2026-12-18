import Foundation

struct PRReviewError: LocalizedError, Equatable {
    var message: String
    var errorDescription: String? { message }
    init(_ m: String) { message = m }
}

/// A line comment the user queued for the review they are building (sent together by `submitReview`).
struct PRDraftComment: Identifiable, Hashable {
    var id = UUID()
    var path: String
    var line: Int
    var startLine: Int?
    /// "LEFT" (a removed line) or "RIGHT" (an added or unchanged one).
    var side: String
    var body: String
}

enum PRMergeMethod: String, CaseIterable, Identifiable {
    case squash, merge, rebase
    var id: String { rawValue }
    var title: String {
        switch self {
        case .squash: return "Squash and merge"
        case .merge: return "Create a merge commit"
        case .rebase: return "Rebase and merge"
        }
    }
}

enum PRReviewVerdict: String {
    case comment = "COMMENT", approve = "APPROVE", requestChanges = "REQUEST_CHANGES"
}

/// Everything the review view asks of GitHub, through `gh` (signed in already, so no token of ours is involved):
/// GraphQL for the queue, the PR and its checks and threads; REST for the files, because only REST has the patches.
enum PRReviewClient {
    typealias GH = PRImages.GH

    static let live: GH = PRImages.liveGH

    // MARK: Queries

    static let summaryFields = """
        number title url state isDraft merged reviewDecision additions deletions changedFiles updatedAt
        author { login avatarUrl }
        repository { nameWithOwner }
        comments { totalCount }
        labels(first: 6) { nodes { name color } }
        viewerLatestReview { state }
        viewerLatestReviewRequest { id }
        commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
        reviewThreads(first: 50) { nodes { isResolved comments(first: 1) { nodes { author { login } } } } }
    """

    static let searchQuery = """
    query($q: String!) {
      viewer { login }
      search(query: $q, type: ISSUE, first: 50) { nodes { ... on PullRequest { \(summaryFields) } } }
    }
    """

    static let detailQuery = """
    query($owner: String!, $name: String!, $number: Int!) {
      viewer { login }
      repository(owner: $owner, name: $name) {
        pullRequest(number: $number) {
          id number title url body bodyHTML state isDraft merged
          baseRefName headRefName headRefOid additions deletions changedFiles
          reviewDecision mergeable mergeStateStatus viewerCanMergeAsAdmin createdAt updatedAt
          author { login avatarUrl }
          labels(first: 20) { nodes { name color } }
          reviewRequests(first: 20) { nodes { requestedReviewer { __typename ... on User { login avatarUrl } ... on Team { name } } } }
          viewerLatestReview { state }
          viewerLatestReviewRequest { id }
          latestReviews(first: 30) { nodes { state author { login avatarUrl } } }
          comments(first: 100) { totalCount nodes { id body bodyHTML createdAt url author { login avatarUrl } } }
          reviews(first: 100) { nodes { id state body bodyHTML submittedAt url author { login avatarUrl } } }
          reviewThreads(first: 100) {
            nodes { id isResolved isOutdated path line startLine originalLine diffSide
              comments(first: 50) { nodes { id body bodyHTML createdAt url author { login avatarUrl } } } }
          }
          commits(last: 1) { nodes { commit { oid statusCheckRollup { state contexts(first: 100) { nodes {
            __typename
            ... on CheckRun { name status conclusion detailsUrl startedAt completedAt isRequired(pullRequestNumber: $number) }
            ... on StatusContext { context state targetUrl description createdAt isRequired(pullRequestNumber: $number) }
          } } } } } }
        }
      }
    }
    """

    /// PRs by key in one request: an aliased field each.
    static func pinnedQuery(_ keys: [PRKey]) -> String {
        let safe = keys.filter { isSafe($0.owner) && isSafe($0.name) }
        let fields = safe.enumerated().map { i, k in
            "p\(i): repository(owner: \"\(k.owner)\", name: \"\(k.name)\") { pullRequest(number: \(k.number)) { \(summaryFields) } }"
        }.joined(separator: "\n")
        return "query { viewer { login }\n\(fields)\n}"
    }

    private static func isSafe(_ s: String) -> Bool {
        !s.isEmpty && s.range(of: "^[A-Za-z0-9_.-]+$", options: .regularExpression) != nil
    }

    // MARK: Running

    private static func run(_ args: [String], stdin: Data? = nil, gh: GH) async throws -> Data {
        let out = await gh(args, stdin)
        guard out.status == 0 else {
            let why = out.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            throw PRReviewError(why.isEmpty ? "gh failed (\(out.status))." : String(why.prefix(400)))
        }
        return Data(out.stdout.utf8)
    }

    /// Runs a GraphQL document; a response that holds errors and no data is a failure.
    static func graphql(_ query: String, strings: [String: String] = [:], ints: [String: Int] = [:],
                                gh: GH) async throws -> Data {
        var args = ["api", "graphql"]
        for (k, v) in strings.sorted(by: { $0.key < $1.key }) { args += ["-f", "\(k)=\(v)"] }
        for (k, v) in ints.sorted(by: { $0.key < $1.key }) { args += ["-F", "\(k)=\(v)"] }
        args += ["-f", "query=\(query)"]
        let data = try await run(args, gh: gh)
        if let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let errors = root["errors"] as? [[String: Any]], root["data"] == nil || (root["data"] as? [String: Any])?.isEmpty == true {
            throw PRReviewError((errors.first?["message"] as? String) ?? "GitHub refused the request.")
        }
        return data
    }

    private static func json(_ object: [String: Any]) -> Data {
        (try? JSONSerialization.data(withJSONObject: object)) ?? Data()
    }

    // MARK: Reading

    /// The queue: every search's PRs (newest update first, each once) plus the pinned ones.
    static func queue(queries: [String], pinned: [PRKey], gh: GH = live) async throws -> (viewer: String, prs: [PRSummary]) {
        var viewer = ""
        var byKey: [String: PRSummary] = [:]
        var firstError: Error?
        for raw in queries {
            let q = normalized(raw)
            guard !q.isEmpty else { continue }
            do {
                let data = try await graphql(searchQuery, strings: ["q": q], gh: gh)
                let result = PRReviewParsing.searchResults(data)
                if !result.viewer.isEmpty { viewer = result.viewer }
                for pr in result.prs { byKey[pr.id] = pr }
            } catch {
                firstError = firstError ?? error
            }
        }
        let missing = pinned.filter { byKey[$0.id] == nil }
        if !missing.isEmpty {
            do {
                let data = try await graphql(pinnedQuery(missing), gh: gh)
                if let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                   let d = root["data"] as? [String: Any] {
                    if viewer.isEmpty { viewer = ((d["viewer"] as? [String: Any])?["login"] as? String) ?? "" }
                    for (k, v) in d where k.hasPrefix("p") {
                        guard let pr = ((v as? [String: Any])?["pullRequest"] as? [String: Any]).flatMap(PRReviewParsing.summary) else { continue }
                        byKey[pr.id] = pr
                    }
                }
            } catch {
                firstError = firstError ?? error
            }
        }
        // Everything failed: say why, instead of showing an empty queue.
        if byKey.isEmpty, let firstError { throw firstError }
        let prs = byKey.values.sorted { ($0.updatedAt ?? .distantPast) > ($1.updatedAt ?? .distantPast) }
        return (viewer, prs)
    }

    /// `is:pr` is implied: a query without it would also find issues.
    static func normalized(_ query: String) -> String {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return "" }
        return q.contains("is:pr") || q.contains("type:pr") ? q : "is:pr " + q
    }

    static func detail(_ key: PRKey, gh: GH = live) async throws -> PRDetail {
        let data = try await graphql(detailQuery, strings: ["owner": key.owner, "name": key.name],
                                     ints: ["number": key.number], gh: gh)
        guard let d = PRReviewParsing.detail(data, key: key) else {
            throw PRReviewError("\(key.id) wasn't found, or you can't see it.")
        }
        return d
    }

    /// The changed files with their patches. GitHub lists at most 3000 files, 100 a page; five pages are read.
    static func files(_ key: PRKey, gh: GH = live) async throws -> (files: [PRFile], truncated: Bool) {
        var all: [PRFile] = []
        var truncated = false
        for page in 1...5 {
            let data = try await run(["api", "repos/\(key.repo)/pulls/\(key.number)/files?per_page=100&page=\(page)"], gh: gh)
            let batch = PRReviewParsing.files(data)
            all += batch
            if batch.count < 100 { break }
            if page == 5 { truncated = true }
        }
        return (all, truncated)
    }

    // MARK: Writing

    static func comment(_ key: PRKey, body: String, gh: GH = live) async throws {
        _ = try await run(["api", "-X", "POST", "repos/\(key.repo)/issues/\(key.number)/comments", "--input", "-"],
                          stdin: json(["body": body]), gh: gh)
    }

    /// A comment on a line (or a range of lines), posted at once as its own comment.
    static func lineComment(_ key: PRKey, headSHA: String, _ c: PRDraftComment, gh: GH = live) async throws {
        var o: [String: Any] = ["body": c.body, "commit_id": headSHA, "path": c.path, "line": c.line, "side": c.side]
        if let s = c.startLine, s != c.line { o["start_line"] = s; o["start_side"] = c.side }
        _ = try await run(["api", "-X", "POST", "repos/\(key.repo)/pulls/\(key.number)/comments", "--input", "-"],
                          stdin: json(o), gh: gh)
    }

    static func reply(threadID: String, body: String, gh: GH = live) async throws {
        _ = try await graphql("""
            mutation($id: ID!, $body: String!) {
              addPullRequestReviewThreadReply(input: {pullRequestReviewThreadId: $id, body: $body}) { comment { id } }
            }
            """, strings: ["id": threadID, "body": body], gh: gh)
    }

    static func setResolved(threadID: String, resolved: Bool, gh: GH = live) async throws {
        let field = resolved ? "resolveReviewThread" : "unresolveReviewThread"
        _ = try await graphql("mutation($id: ID!) { \(field)(input: {threadId: $id}) { thread { id } } }",
                              strings: ["id": threadID], gh: gh)
    }

    /// One review: the verdict, its summary, and every queued line comment.
    static func submitReview(_ key: PRKey, headSHA: String, verdict: PRReviewVerdict, body: String,
                             comments: [PRDraftComment], gh: GH = live) async throws {
        var o: [String: Any] = ["event": verdict.rawValue]
        if !headSHA.isEmpty { o["commit_id"] = headSHA }
        if !body.isEmpty { o["body"] = body }
        if !comments.isEmpty {
            o["comments"] = comments.map { c -> [String: Any] in
                var d: [String: Any] = ["path": c.path, "line": c.line, "side": c.side, "body": c.body]
                if let s = c.startLine, s != c.line { d["start_line"] = s; d["start_side"] = c.side }
                return d
            }
        }
        _ = try await run(["api", "-X", "POST", "repos/\(key.repo)/pulls/\(key.number)/reviews", "--input", "-"],
                          stdin: json(o), gh: gh)
    }

    static func merge(_ key: PRKey, method: PRMergeMethod, admin: Bool, gh: GH = live) async throws {
        var args = ["pr", "merge", key.url, "--\(method.rawValue)"]
        if admin { args.append("--admin") }
        _ = try await run(args, gh: gh)
    }

    /// Ask people to review, or ask again (GitHub's re-request is the same call for someone who already reviewed).
    static func requestReviewers(_ key: PRKey, logins: [String], gh: GH = live) async throws {
        guard !logins.isEmpty else { return }
        _ = try await run(["api", "-X", "POST", "repos/\(key.repo)/pulls/\(key.number)/requested_reviewers", "--input", "-"],
                          stdin: json(["reviewers": logins]), gh: gh)
    }

    static func removeReviewers(_ key: PRKey, logins: [String], gh: GH = live) async throws {
        guard !logins.isEmpty else { return }
        _ = try await run(["api", "-X", "DELETE", "repos/\(key.repo)/pulls/\(key.number)/requested_reviewers", "--input", "-"],
                          stdin: json(["reviewers": logins]), gh: gh)
    }

    /// People who can be asked to review in this repo (its collaborators and org members with access).
    static func assignableUsers(repo: String, gh: GH = live) async throws -> [PRPerson] {
        let k = PRKey(repo: repo, number: 1)
        guard isSafe(k.owner), isSafe(k.name) else { return [] }
        let data = try await graphql("""
            query($owner: String!, $name: String!) {
              repository(owner: $owner, name: $name) { assignableUsers(first: 100) { nodes { login avatarUrl } } }
            }
            """, strings: ["owner": k.owner, "name": k.name], gh: gh)
        guard let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let d = root["data"] as? [String: Any], let r = d["repository"] as? [String: Any],
              let a = r["assignableUsers"] as? [String: Any], let nodes = a["nodes"] as? [[String: Any]] else { return [] }
        return nodes.compactMap { n in (n["login"] as? String).map { PRPerson(login: $0, avatarURL: n["avatarUrl"] as? String) } }
    }

    static func rerunFailed(runURL: String, gh: GH = live) async throws {
        // https://github.com/o/r/actions/runs/123/job/456
        let fail = PRReviewError("That check has no workflow run to rerun.")
        guard let r = runURL.range(of: "/actions/runs/"), let host = URL(string: runURL), host.pathComponents.count > 2 else { throw fail }
        let id = runURL[r.upperBound...].prefix { $0.isNumber }
        guard !id.isEmpty else { throw fail }
        let repo = "\(host.pathComponents[1])/\(host.pathComponents[2])"
        _ = try await run(["run", "rerun", String(id), "--failed", "--repo", repo], gh: gh)
    }
}

/// A Linear review link (`linear.app/<workspace>/review/<title-slug>-<12 hex>`). Linear builds the slug from the PR's
/// title, so the GitHub PR is found by searching for those words and keeping the one whose title makes the same slug.
enum LinearReviewRef {
    static func slug(_ text: String) -> String? {
        guard let u = URL(string: text.trimmingCharacters(in: .whitespacesAndNewlines)), let host = u.host?.lowercased(),
              host == "linear.app" || host == "www.linear.app" else { return nil }
        let c = u.pathComponents.filter { $0 != "/" }
        guard c.count >= 3, c[1] == "review" else { return nil }
        let s = c[2].replacingOccurrences(of: #"-[0-9a-f]{12}$"#, with: "", options: .regularExpression)
        return s.isEmpty ? nil : s
    }

    static func slugify(_ title: String) -> String {
        title.lowercased().replacingOccurrences(of: #"[^a-z0-9]+"#, with: "-", options: .regularExpression)
            .trimmingCharacters(in: CharacterSet(charactersIn: "-"))
    }

    /// Equal slugs, or one a cut-off of the other (Linear shortens long titles).
    static func matches(title: String, slug: String) -> Bool {
        let t = slugify(title)
        if t == slug { return true }
        let short = min(t.count, slug.count)
        return short >= 24 && (t.hasPrefix(slug) || slug.hasPrefix(t))
    }
}

extension PRReviewClient {
    /// The GitHub PR behind a Linear review link: searched among the PRs you are involved in, then everywhere you can see.
    static func resolveLinearReview(url: String, gh: GH = live) async throws -> PRKey {
        guard let slug = LinearReviewRef.slug(url) else { throw PRReviewError("That isn't a Linear review link.") }
        let words = slug.split(separator: "-").prefix(8).joined(separator: " ")
        for scope in ["involves:@me ", ""] {
            let data = try await graphql(searchQuery, strings: ["q": "is:pr \(scope)\(words) in:title"], gh: gh)
            if let hit = PRReviewParsing.searchResults(data).prs.first(where: { LinearReviewRef.matches(title: $0.title, slug: slug) }) {
                return hit.key
            }
        }
        throw PRReviewError("Couldn't find the GitHub PR for that Linear review. Paste its GitHub link instead.")
    }
}
