import AppKit
import Foundation

/// A pull request on GitHub: "owner/repo" and its number.
struct PRKey: Codable, Hashable, Identifiable {
    var repo: String
    var number: Int

    var id: String { "\(repo)#\(number)" }
    var owner: String { String(repo.split(separator: "/").first ?? "") }
    var name: String { String(repo.split(separator: "/").last ?? "") }
    var url: String { "https://github.com/\(repo)/pull/\(number)" }

    init(repo: String, number: Int) {
        self.repo = repo
        self.number = number
    }

    /// From a PR URL or `owner/repo#12`; nil for anything else (a bare number or repo name has no repo to read).
    init?(_ raw: String) {
        guard case .pullRequest(let repo?, let n)? = GitHubRef.parse(raw), repo.split(separator: "/").count == 2 else { return nil }
        self.init(repo: repo, number: n)
    }
}

/// A button in the review footer that runs a shell command for the open PR (e.g. "Admin Approve").
/// Placeholders in the command stand for the PR's values: `{url}` `{number}` `{repo}` `{owner}` `{name}` `{head}`
/// `{base}` `{title}`, or the same as `$PR_URL` `$PR_NUMBER` `$REPO` `$OWNER` `$REPO_NAME` `$HEAD_BRANCH`
/// `$BASE_BRANCH` `$PR_TITLE` (the names Donzo uses, so a command moves across unchanged). The values go to the shell
/// as environment variables and each placeholder becomes a quoted reference to one, so a value is never shell code.
struct ReviewAction: Codable, Hashable, Identifiable {
    var id = UUID()
    var title: String
    var symbol: String?
    var command: String

    /// What a command can mention. Branch names and the title need the loaded PR; without it they expand to "".
    struct Context {
        var key: PRKey
        var head = ""
        var base = ""
        var title = ""

        init(key: PRKey, detail: PRDetail? = nil) {
            self.key = key
            head = detail?.headRef ?? ""
            base = detail?.baseRef ?? ""
            title = detail?.summary.title ?? ""
        }

        /// (brace name, dollar name, value). Longest dollar name first so `$REPO_NAME` is never read as `$REPO` + `_NAME`.
        var tokens: [(brace: String, dollar: String, value: String)] {
            [("url", "PR_URL", key.url), ("number", "PR_NUMBER", String(key.number)), ("repo", "REPO", key.repo),
             ("owner", "OWNER", key.owner), ("name", "REPO_NAME", key.name), ("head", "HEAD_BRANCH", head),
             ("base", "BASE_BRANCH", base), ("title", "PR_TITLE", title)]
                .sorted { $0.1.count > $1.1.count }
        }

        /// The values as the shell sees them: `CLAWBAN_` + the dollar name (so a login profile's own `REPO` can't
        /// replace one), each on one line.
        var environment: [String: String] {
            Dictionary(uniqueKeysWithValues: tokens.map { (ReviewAction.variable($0.dollar), ReviewAction.oneLine($0.value)) })
        }
    }

    static func variable(_ dollarName: String) -> String { "CLAWBAN_" + dollarName }

    enum Expansion { case reference, preview }

    static let placeholderHelp: [(token: String, meaning: String)] = [
        ("{url}", "the PR's web address"), ("{number}", "its number"), ("{repo}", "owner/name"), ("{owner}", "the owner"),
        ("{name}", "the repo's name"), ("{head}", "the PR's branch"), ("{base}", "the branch it merges into"), ("{title}", "its title"),
    ]

    /// The command as `zsh -lc` runs it, with the environment it needs (the current one plus the PR's values).
    func invocation(for key: PRKey, detail: PRDetail? = nil,
                    base: [String: String] = ProcessInfo.processInfo.environment) -> (command: String, environment: [String: String]) {
        let context = Context(key: key, detail: detail)
        return (Self.expand(command, context: context), base.merging(context.environment) { _, pr in pr })
    }

    /// The command with the PR's values written in (single-quoted), for showing to the user; never run.
    func preview(for key: PRKey, detail: PRDetail? = nil) -> String {
        Self.expand(command, context: Context(key: key, detail: detail), as: .preview)
    }

    /// Fills the placeholders in one left-to-right pass over `template`; the text put in is never scanned again. Each
    /// placeholder becomes a quoted reference to the environment variable holding its value (`"${CLAWBAN_PR_TITLE}"`),
    /// written to suit the quotes the user put around it: as is outside quotes, `${…}` inside `"…"`, and `'"${…}"'`
    /// inside `'…'`. The value itself never reaches the shell's parser, so even a wrong guess about the quotes can only
    /// change how the reference reads. `.preview` writes the single-quoted value instead, for display. A bare `$NAME`
    /// counts only when the next character can't continue a name (`$REPOSITORY` is left alone).
    static func expand(_ template: String, context: Context, as mode: Expansion = .reference) -> String {
        var spellings: [(spelling: String, needsBoundary: Bool, dollar: String, value: String)] = []
        for t in context.tokens {
            spellings.append(("{\(t.brace)}", false, t.dollar, t.value))
            spellings.append(("${\(t.dollar)}", false, t.dollar, t.value))
            spellings.append(("$\(t.dollar)", true, t.dollar, t.value))
        }
        enum Quote { case none, single, double }
        var quote = Quote.none
        var out = ""
        var rest = Substring(template)
        scan: while let c = rest.first {
            for s in spellings where rest.hasPrefix(s.spelling) {
                let after = rest.dropFirst(s.spelling.count)
                if s.needsBoundary, let next = after.first, isNameCharacter(next) { continue }
                let ref = "${\(variable(s.dollar))}"
                switch (mode, quote) {
                case (.preview, _): out += quoted(s.value)
                case (.reference, .none): out += "\"\(ref)\""
                case (.reference, .double): out += ref
                case (.reference, .single): out += "'\"\(ref)\"'"
                }
                rest = after
                continue scan
            }
            rest = rest.dropFirst()
            out.append(c)
            switch (quote, c) {
            case (.none, "'"): quote = .single
            case (.single, "'"): quote = .none
            case (.none, "\""): quote = .double
            case (.double, "\""): quote = .none
            case (.none, "\\"), (.double, "\\"):
                // A backslash keeps the next character as typed (an escaped quote or `$`).
                if let next = rest.first { out.append(next); rest = rest.dropFirst() }
            default: break
            }
        }
        return out
    }

    /// `s` on one line: NULs dropped, line breaks made spaces.
    static func oneLine(_ s: String) -> String {
        var line = String.UnicodeScalarView()
        for u in s.unicodeScalars where u != "\0" { line.append(u == "\n" || u == "\r" ? " " : u) }
        return String(line)
    }

    /// `s` as one single-quoted shell word on one line.
    static func quoted(_ s: String) -> String {
        "'" + oneLine(s).replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    private static func isNameCharacter(_ c: Character) -> Bool {
        c == "_" || (c.isASCII && (c.isLetter || c.isNumber))
    }

    /// Icons the settings menu offers; any other SF Symbol name can be typed.
    static let iconChoices = ["terminal", "checkmark.circle", "checkmark.seal", "hand.thumbsup", "paperplane", "play.fill",
                              "arrow.triangle.merge", "arrow.triangle.branch", "arrow.clockwise", "ladybug", "wand.and.stars",
                              "sparkles", "bolt.fill", "flag", "star", "tag", "bell", "eye", "doc.text", "hammer"]

    /// A symbol name that exists on this Mac, else the terminal glyph.
    static func symbol(_ name: String?) -> String {
        let n = (name ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        return !n.isEmpty && NSImage(systemSymbolName: n, accessibilityDescription: nil) != nil ? n : "terminal"
    }

    /// The buttons are kept once for the Mac, so "My PRs" and "Needs My Review" show the same ones. Until they're saved
    /// there, a board's own list (from before) is used.
    static let storageKey = "review.actions"

    static func stored(_ defaults: UserDefaults = .standard) -> [ReviewAction]? {
        guard let raw = defaults.string(forKey: storageKey), let data = raw.data(using: .utf8) else { return nil }
        return try? JSONDecoder().decode([ReviewAction].self, from: data)
    }

    static func save(_ list: [ReviewAction], _ defaults: UserDefaults = .standard) {
        guard let data = try? JSONEncoder().encode(list) else { return }
        defaults.set(String(decoding: data, as: UTF8.self), forKey: storageKey)
    }

    /// What the footer shows: the shared list, else this board's old one.
    static func effective(boardActions: [ReviewAction]?, _ defaults: UserDefaults = .standard) -> [ReviewAction] {
        stored(defaults) ?? boardActions ?? []
    }
}

/// The two boards the sidebar offers: PRs waiting on me, and my own open PRs.
enum PRPreset: String, Codable, CaseIterable {
    case needsReview, mine

    var boardName: String { self == .needsReview ? "Needs My Review" : "My PRs" }
    var symbol: String { self == .needsReview ? "eye" : "person.crop.circle" }
    var queries: [String] {
        self == .needsReview ? ["is:pr is:open review-requested:@me"] : ["is:pr is:open author:@me"]
    }
    var buttonTitle: String { self == .needsReview ? "Create a PR review board" : "Create My PRs board" }
}

/// What makes a board a PR review board: where its PRs come from and how the user left it. Optional on `Board`, so
/// older store files decode; setting it is how a board becomes one, and clearing it gives the board back.
struct PRReviewConfig: Codable, Hashable {
    /// GitHub search queries that fill the queue (the PR search syntax; `is:pr` is added when missing).
    var queries: [String] = PRReviewConfig.defaultQueries
    /// PRs added by link, or from the board's cards, on top of the searches.
    var pinned: [PRKey] = []
    /// Repos (`owner/name`) the user hid from the queue.
    var hiddenRepos: [String]?
    /// Keep PRs the viewer wrote when a search finds them. nil: they stay out (only PRs added by hand, or review requests, show).
    var showsOwn: Bool?
    /// PRs the user hid from the queue (they stay out even when a search finds them).
    var hidden: [PRKey]?
    /// The PR on show.
    var selected: PRKey?
    /// The board shows its kanban cards instead of the review view.
    var showsKanban: Bool?
    /// The chat column is hidden. nil means shown.
    var chatHidden: Bool?
    /// One T3 thread per PR (keyed by `PRKey.id`), started on the first message.
    var threads: [String: MateLink]?
    var actions: [ReviewAction]?
    /// Set on the boards made from the sidebar's PR Review section; they sit there instead of under Boards.
    var preset: PRPreset?
    /// Long-lived review buddies: one T3 thread that follows several PRs (a whole project's reviews).
    var buddies: [PRReviewBuddy]?
    /// The buddy the chat column shows; nil shows the PR's own thread.
    var activeBuddy: UUID?
    /// Files marked viewed, per PR (`PRKey.id`).
    var viewed: [String: [String]]?
    /// Repos the user put at the top of the queue, in order; the rest follow A to Z.
    var repoOrder: [String]?
    /// Repos folded in the queue (kept, so they stay folded next time).
    var collapsedRepos: [String]?
    /// When each PR was last looked at: the `updatedAt` it had then. A PR updated since (or never seen) is flagged.
    var seen: [String: Date]?

    static let defaultQueries = ["is:pr is:open review-requested:@me"]

    var isShowingKanban: Bool { showsKanban == true }
    var showsChat: Bool { chatHidden != true }
    func thread(for key: PRKey) -> MateLink? { threads?[key.id] }
    var allBuddies: [PRReviewBuddy] { buddies ?? [] }
    /// The buddies still in use; retired ones are kept (their threads aren't deleted) but out of the way.
    var liveBuddies: [PRReviewBuddy] { allBuddies.filter { $0.retiredAt == nil } }
    var retiredBuddies: [PRReviewBuddy] { allBuddies.filter { $0.retiredAt != nil } }
    /// Updated since I last looked: its `updatedAt` is newer than what I saw, or I never saw it. Before the first read
    /// nothing is flagged (`seen` is nil).
    func isUpdated(_ pr: PRSummary) -> Bool {
        guard let seen else { return false }
        guard let at = seen[pr.id] else { return true }
        return (pr.updatedAt ?? .distantPast) > at
    }
    /// `repo` taken out of `order` and put just above `target` (at the end when `target` isn't there).
    static func moving(_ repo: String, before target: String, in order: [String]) -> [String] {
        var list = order.filter { $0 != repo }
        list.insert(repo, at: list.firstIndex(of: target) ?? list.endIndex)
        return list
    }

    /// The repos in the order the queue shows them: the user's first, then the rest A to Z.
    func orderedRepos(_ repos: [String]) -> [String] {
        let mine = (repoOrder ?? []).filter { repos.contains($0) }
        let rest = repos.filter { !mine.contains($0) }.sorted { $0.lowercased() < $1.lowercased() }
        return mine + rest
    }
    func buddy(_ id: UUID?) -> PRReviewBuddy? { id.flatMap { id in allBuddies.first { $0.id == id } } }
    /// The buddy on show, if it still exists.
    var shownBuddy: PRReviewBuddy? { buddy(activeBuddy) }
    /// I have a chat about this PR: its own thread, or a buddy it was brought into.
    func hasChat(_ key: PRKey) -> Bool { threads?[key.id] != nil || allBuddies.contains { $0.prs.contains(key.id) } }
    func buddies(attachedTo key: PRKey) -> [PRReviewBuddy] { allBuddies.filter { $0.prs.contains(key.id) } }
}

/// A review buddy: a named T3 thread kept around across PRs. It can be attached to many PRs at once, and a PR can have
/// several buddies; attaching tells the thread about the PR once, then it keeps its memory of it.
struct PRReviewBuddy: Codable, Hashable, Identifiable {
    var id = UUID()
    var name: String
    var emoji: String
    var thread: MateLink
    /// `PRKey.id` of every PR it has been told about.
    var prs: [String] = []
    var createdAt: Date = .now
    /// Set when the buddy is retired: hidden from the lists and pickers until restored.
    var retiredAt: Date?

    var title: String { "\(emoji) \(name)" }
}

extension Board {
    /// The board is a PR review board (showing its review view, or its kanban for now).
    var isReviewBoard: Bool { review != nil }
    /// The review view is what the board shows.
    var showsReview: Bool { review.map { !$0.isShowingKanban } ?? false }

    /// PR URLs of the cards' agents on this board, newest first: what "Add PRs from Cards" would pin.
    static func cardPRKeys(_ cards: [Card]) -> [PRKey] {
        var seen = Set<String>()
        var out: [PRKey] = []
        for card in cards.sorted(by: { $0.updatedAt > $1.updatedAt }) {
            for pr in card.agent?.pullRequests ?? [] {
                guard let key = PRKey(pr.url), seen.insert(key.id).inserted else { continue }
                out.append(key)
            }
        }
        return out
    }
}

// MARK: Data read from GitHub

/// The author of a PR, comment or review.
struct PRPerson: Codable, Hashable {
    var login: String
    var avatarURL: String?
}

/// One row of the review queue.
struct PRSummary: Codable, Identifiable, Hashable {
    var key: PRKey
    var title: String
    var author: PRPerson?
    var state: String
    var isDraft: Bool
    var reviewDecision: String?
    var ci: String?
    var additions: Int
    var deletions: Int
    var changedFiles: Int
    var comments: Int
    var updatedAt: Date?
    var labels: [PRLabel] = []
    /// I already reviewed it and nobody has asked me again: it can drop to the bottom and go grey.
    var viewerReviewed = false
    /// Unresolved review threads by who opened them (lowercased login, no `[bot]`): lets the list flag bot findings.
    var openThreads: [String: Int]? = nil

    var id: String { key.id }
}

/// The review bots whose unresolved threads the queue flags. The choice is shared across boards, in UserDefaults.
enum ReviewBots {
    static let storageKey = "review.bots"
    static let defaultRaw = "cursor"
    static let known: [(login: String, name: String)] = [
        ("cursor", "Bugbot"), ("coderabbitai", "CodeRabbit"), ("copilot-pull-request-reviewer", "Copilot"),
        ("chatgpt-codex-connector", "Codex"), ("claude", "Claude"), ("greptile-apps", "Greptile"),
        ("gemini-code-assist", "Gemini"), ("sourcery-ai", "Sourcery"), ("graphite-app", "Graphite"),
    ]

    static func normalize(_ login: String?) -> String {
        var l = (login ?? "").lowercased().trimmingCharacters(in: .whitespaces)
        if l.hasSuffix("[bot]") { l.removeLast(5) }
        return l
    }
    static func decode(_ raw: String) -> Set<String> { Set(raw.split(separator: ",").map { normalize(String($0)) }.filter { !$0.isEmpty }) }
    static func toggled(_ raw: String, _ login: String) -> String {
        var set = decode(raw)
        if set.contains(login) { set.remove(login) } else { set.insert(login) }
        return set.sorted().joined(separator: ",")
    }
    static func name(_ login: String) -> String { known.first { $0.login == login }?.name ?? login }
    /// Unresolved threads the chosen bots opened on this PR.
    static func unresolved(_ pr: PRSummary, bots: Set<String>) -> Int {
        bots.reduce(0) { $0 + (pr.openThreads?[$1] ?? 0) }
    }
}

/// Where a PR sits in the queue.
enum PRQueueSection: String, CaseIterable, Identifiable {
    case toReview = "To review", changes = "Changes requested", approved = "Approved", drafts = "Drafts", done = "Done"
    var id: String { rawValue }

    static func of(_ pr: PRSummary) -> PRQueueSection {
        if pr.state != "OPEN" { return .done }
        if pr.isDraft { return .drafts }
        switch pr.reviewDecision {
        case "CHANGES_REQUESTED": return .changes
        case "APPROVED": return .approved
        default: return .toReview
        }
    }
}

struct PRCheck: Identifiable, Hashable {
    enum Outcome { case passed, failed, pending, skipped }
    var id: String
    var name: String
    var source: String
    var outcome: Outcome
    var url: String?
    var required: Bool
    var duration: TimeInterval?
}

/// One reviewer on a PR: still asked (`REQUESTED`), or what their latest review said (`APPROVED`, `CHANGES_REQUESTED`,
/// `COMMENTED`, `DISMISSED`).
struct PRReviewerState: Hashable, Identifiable {
    var person: PRPerson
    var state: String
    var isTeam = false
    var id: String { (isTeam ? "team:" : "") + person.login }
    var isRequested: Bool { state == "REQUESTED" }
}

struct PRLabel: Codable, Hashable {
    var name: String
    var colorHex: String
}

/// A conversation comment, or a review with its summary.
struct PRTimelineItem: Identifiable, Hashable {
    enum Kind: Hashable { case comment, review(state: String) }
    var id: String
    var kind: Kind
    var author: PRPerson?
    var body: String
    var bodyHTML: String
    var date: Date?
    var url: String?
}

struct PRThreadComment: Identifiable, Hashable {
    var id: String
    var author: PRPerson?
    var body: String
    var date: Date?
    var url: String?
}

/// A review thread on a line of a file.
struct PRThread: Identifiable, Hashable {
    var id: String
    var path: String
    var line: Int?
    var startLine: Int?
    var side: String
    var resolved: Bool
    var outdated: Bool
    var comments: [PRThreadComment]
}

struct PRDetail: Hashable {
    var nodeID: String
    var summary: PRSummary
    var body: String
    var bodyHTML: String
    var baseRef: String
    var headRef: String
    var headSHA: String
    var mergeable: String
    var mergeState: String
    var canMergeAsAdmin: Bool
    var labels: [PRLabel]
    var reviewers: [PRPerson]
    var timeline: [PRTimelineItem]
    var threads: [PRThread]
    var checks: [PRCheck]
    var viewer: String
    /// Everyone asked to review or who has: a pending request, else their latest verdict.
    var reviewerStates: [PRReviewerState] = []
    var fetchedAt: Date = .now

    var failing: Int { checks.filter { $0.outcome == .failed }.count }
    var passed: Int { checks.filter { $0.outcome == .passed }.count }
    var pendingChecks: Int { checks.filter { $0.outcome == .pending }.count }
    var skipped: Int { checks.filter { $0.outcome == .skipped }.count }
    var isOpen: Bool { summary.state == "OPEN" }
}

struct PRFile: Identifiable, Hashable {
    var path: String
    var previousPath: String?
    var status: String
    var additions: Int
    var deletions: Int
    var patch: String?

    var id: String { path }
    var statusLetter: String {
        switch status {
        case "added": return "A"
        case "removed": return "D"
        case "renamed": return "R"
        default: return "M"
        }
    }
}

// MARK: Parsing GitHub's JSON

enum PRReviewParsing {
    static func date(_ s: Any?) -> Date? {
        guard let s = s as? String else { return nil }
        return ISO8601DateFormatter().date(from: s)
    }

    static func person(_ v: Any?) -> PRPerson? {
        guard let d = v as? [String: Any], let login = d["login"] as? String else { return nil }
        return PRPerson(login: login, avatarURL: d["avatarUrl"] as? String)
    }

    static func nodes(_ v: Any?) -> [[String: Any]] {
        ((v as? [String: Any])?["nodes"] as? [[String: Any]]) ?? []
    }

    /// One PR from a search or detail query.
    static func summary(_ d: [String: Any]) -> PRSummary? {
        guard let number = d["number"] as? Int, let title = d["title"] as? String else { return nil }
        let repo = ((d["repository"] as? [String: Any])?["nameWithOwner"] as? String) ?? repoFromURL(d["url"] as? String)
        guard let repo else { return nil }
        let rollup = nodes(d["commits"]).first
            .flatMap { ($0["commit"] as? [String: Any])?["statusCheckRollup"] as? [String: Any] }
        return PRSummary(
            key: PRKey(repo: repo, number: number), title: title, author: person(d["author"]),
            state: (d["state"] as? String) ?? "OPEN", isDraft: (d["isDraft"] as? Bool) ?? false,
            reviewDecision: d["reviewDecision"] as? String, ci: rollup?["state"] as? String,
            additions: (d["additions"] as? Int) ?? 0, deletions: (d["deletions"] as? Int) ?? 0,
            changedFiles: (d["changedFiles"] as? Int) ?? 0,
            comments: ((d["comments"] as? [String: Any])?["totalCount"] as? Int) ?? 0,
            updatedAt: date(d["updatedAt"]),
            labels: nodes(d["labels"]).compactMap { l in
                (l["name"] as? String).map { PRLabel(name: $0, colorHex: (l["color"] as? String) ?? "888888") }
            },
            viewerReviewed: viewerReviewed(d), openThreads: openThreads(d))
    }

    /// Unresolved review threads by opener.
    static func openThreads(_ d: [String: Any]) -> [String: Int] {
        var out: [String: Int] = [:]
        for t in nodes(d["reviewThreads"]) where (t["isResolved"] as? Bool) != true {
            let login = ReviewBots.normalize((nodes(t["comments"]).first?["author"] as? [String: Any])?["login"] as? String)
            if !login.isEmpty { out[login, default: 0] += 1 }
        }
        return out
    }

    /// I reviewed it (not just a pending draft) and no new request for me is open.
    static func viewerReviewed(_ d: [String: Any]) -> Bool {
        guard let state = (d["viewerLatestReview"] as? [String: Any])?["state"] as? String, state != "PENDING" else { return false }
        return !(d["viewerLatestReviewRequest"] is [String: Any])
    }

    private static func repoFromURL(_ url: String?) -> String? {
        guard let url, case .pullRequest(let repo?, _)? = GitHubRef.parse(url) else { return nil }
        return repo
    }

    /// The queue from a search response (`viewer` and `search.nodes`).
    static func searchResults(_ data: Data) -> (viewer: String, prs: [PRSummary]) {
        guard let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let d = root["data"] as? [String: Any] else { return ("", []) }
        let viewer = ((d["viewer"] as? [String: Any])?["login"] as? String) ?? ""
        let prs = nodes(d["search"]).compactMap(summary)
        return (viewer, prs)
    }

    static func detail(_ data: Data, key: PRKey) -> PRDetail? {
        guard let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let d = root["data"] as? [String: Any],
              let pr = (d["repository"] as? [String: Any])?["pullRequest"] as? [String: Any],
              var summary = summary(pr.merging(["repository": ["nameWithOwner": key.repo]]) { a, _ in a }) else { return nil }
        let viewer = ((d["viewer"] as? [String: Any])?["login"] as? String) ?? ""
        if (pr["merged"] as? Bool) == true { summary.state = "MERGED" }

        var timeline: [PRTimelineItem] = nodes(pr["comments"]).map {
            PRTimelineItem(id: ($0["id"] as? String) ?? UUID().uuidString, kind: .comment, author: person($0["author"]),
                           body: ($0["body"] as? String) ?? "", bodyHTML: ($0["bodyHTML"] as? String) ?? "",
                           date: date($0["createdAt"]), url: $0["url"] as? String)
        }
        for r in nodes(pr["reviews"]) {
            let state = (r["state"] as? String) ?? "COMMENTED"
            let body = (r["body"] as? String) ?? ""
            // A review that only holds line comments says nothing in the conversation (its threads show on the files).
            if state == "COMMENTED", body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { continue }
            if state == "PENDING" { continue }
            timeline.append(PRTimelineItem(id: (r["id"] as? String) ?? UUID().uuidString, kind: .review(state: state),
                                           author: person(r["author"]), body: body, bodyHTML: (r["bodyHTML"] as? String) ?? "",
                                           date: date(r["submittedAt"]), url: r["url"] as? String))
        }
        timeline.sort { ($0.date ?? .distantPast) < ($1.date ?? .distantPast) }

        let threads: [PRThread] = nodes(pr["reviewThreads"]).compactMap { t in
            guard let id = t["id"] as? String, let path = t["path"] as? String else { return nil }
            let comments = nodes(t["comments"]).map {
                PRThreadComment(id: ($0["id"] as? String) ?? UUID().uuidString, author: person($0["author"]),
                                body: ($0["body"] as? String) ?? "", date: date($0["createdAt"]), url: $0["url"] as? String)
            }
            return PRThread(id: id, path: path, line: (t["line"] as? Int) ?? (t["originalLine"] as? Int),
                            startLine: t["startLine"] as? Int, side: (t["diffSide"] as? String) ?? "RIGHT",
                            resolved: (t["isResolved"] as? Bool) ?? false, outdated: (t["isOutdated"] as? Bool) ?? false,
                            comments: comments)
        }

        let commit = nodes(pr["commits"]).first?["commit"] as? [String: Any]
        let rollup = commit?["statusCheckRollup"] as? [String: Any]
        let checks = nodes(rollup?["contexts"]).compactMap(check)

        let reviewers: [PRPerson] = nodes(pr["reviewRequests"]).compactMap {
            guard let r = $0["requestedReviewer"] as? [String: Any] else { return nil }
            if let p = person(r) { return p }
            return (r["name"] as? String).map { PRPerson(login: $0, avatarURL: nil) }
        }
        var states: [PRReviewerState] = nodes(pr["reviewRequests"]).compactMap {
            guard let r = $0["requestedReviewer"] as? [String: Any] else { return nil }
            if let p = person(r) { return PRReviewerState(person: p, state: "REQUESTED") }
            return (r["name"] as? String).map { PRReviewerState(person: PRPerson(login: $0, avatarURL: nil), state: "REQUESTED", isTeam: true) }
        }
        for r in nodes(pr["latestReviews"]) {
            guard let p = person(r["author"]), let st = r["state"] as? String, st != "PENDING",
                  !states.contains(where: { $0.person.login == p.login }) else { continue }
            states.append(PRReviewerState(person: p, state: st))
        }
        let labels = nodes(pr["labels"]).compactMap { l -> PRLabel? in
            guard let n = l["name"] as? String else { return nil }
            return PRLabel(name: n, colorHex: (l["color"] as? String) ?? "888888")
        }
        return PRDetail(
            nodeID: (pr["id"] as? String) ?? "", summary: summary, body: (pr["body"] as? String) ?? "",
            bodyHTML: (pr["bodyHTML"] as? String) ?? "", baseRef: (pr["baseRefName"] as? String) ?? "",
            headRef: (pr["headRefName"] as? String) ?? "", headSHA: (pr["headRefOid"] as? String) ?? "",
            mergeable: (pr["mergeable"] as? String) ?? "UNKNOWN", mergeState: (pr["mergeStateStatus"] as? String) ?? "UNKNOWN",
            canMergeAsAdmin: (pr["viewerCanMergeAsAdmin"] as? Bool) ?? false, labels: labels, reviewers: reviewers,
            timeline: timeline, threads: threads, checks: checks, viewer: viewer, reviewerStates: states)
    }

    /// One entry of `statusCheckRollup.contexts`: a check run or a legacy commit status (both kinds count).
    static func check(_ n: [String: Any]) -> PRCheck? {
        let required = (n["isRequired"] as? Bool) ?? false
        switch n["__typename"] as? String {
        case "CheckRun":
            guard let name = n["name"] as? String else { return nil }
            let status = (n["status"] as? String) ?? ""
            let conclusion = (n["conclusion"] as? String) ?? ""
            let outcome: PRCheck.Outcome
            if status != "COMPLETED" {
                outcome = .pending
            } else {
                switch conclusion {
                case "SUCCESS": outcome = .passed
                case "SKIPPED", "NEUTRAL": outcome = .skipped
                default: outcome = .failed
                }
            }
            var duration: TimeInterval?
            if let s = date(n["startedAt"]), let e = date(n["completedAt"]), e >= s { duration = e.timeIntervalSince(s) }
            return PRCheck(id: "run:" + name, name: name, source: "Check", outcome: outcome,
                           url: n["detailsUrl"] as? String, required: required, duration: duration)
        case "StatusContext":
            guard let name = n["context"] as? String else { return nil }
            let outcome: PRCheck.Outcome
            switch n["state"] as? String {
            case "SUCCESS": outcome = .passed
            case "PENDING", "EXPECTED": outcome = .pending
            default: outcome = .failed
            }
            return PRCheck(id: "status:" + name, name: name, source: (n["description"] as? String) ?? "Commit status",
                           outcome: outcome, url: n["targetUrl"] as? String, required: required, duration: nil)
        default:
            return nil
        }
    }

    static func files(_ data: Data) -> [PRFile] {
        guard let arr = (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]] else { return [] }
        return arr.compactMap { f in
            guard let path = f["filename"] as? String else { return nil }
            return PRFile(path: path, previousPath: f["previous_filename"] as? String,
                          status: (f["status"] as? String) ?? "modified", additions: (f["additions"] as? Int) ?? 0,
                          deletions: (f["deletions"] as? Int) ?? 0, patch: f["patch"] as? String)
        }
    }
}
