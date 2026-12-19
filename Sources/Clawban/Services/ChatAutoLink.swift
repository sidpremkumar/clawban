import Foundation
import SwiftUI

/// What a chat message can link to: Linear issues and GitHub PRs. Those on the board's cards are known exactly; others
/// are worked out from the Linear teams and GitHub repositories the board uses, so a ticket with no card still links.
struct ChatLinkIndex: Equatable, Hashable {
    /// The board the chat belongs to.
    private(set) var boardID: UUID?
    /// Uppercased Linear identifier -> its card's link: the issue's URL, or the card when that isn't a Linear issue URL.
    private(set) var issues: [String: String] = [:]
    /// Uppercased Linear team key -> workspace slug (`linear.app/<workspace>/issue/KEY-1`).
    private(set) var workspaces: [String: String] = [:]
    /// PR number -> URLs of the cards' PRs with that number.
    private(set) var byNumber: [Int: Set<String>] = [:]
    /// "repo" and "owner/repo" (lowercased) -> the "owner/repo" of the cards' PRs it could mean.
    private(set) var repositories: [String: Set<String>] = [:]
    /// Precomputed unique repository name when all board PRs belong to one repo (O(1) `#N` fallback).
    private var singleRepository: String? = nil

    var isEmpty: Bool { issues.isEmpty && workspaces.isEmpty && byNumber.isEmpty }

    init() {}

    /// `workspaces` are Linear teams known from elsewhere (other boards, Linear itself).
    init(cards: [Card], workspaces: [String: String] = [:], boardID: UUID? = nil) {
        self.boardID = boardID
        self.workspaces = workspaces
        var allRepos = Set<String>()
        for card in cards {
            if let issue = card.linearIssue, !issue.identifier.isEmpty {
                let key = issue.identifier.uppercased()
                if let team = Self.team(of: key), let workspace = Self.workspace(ofIssueURL: issue.url) {
                    issues[key] = issue.url
                    self.workspaces[team] = workspace
                } else {
                    issues[key] = DeepLink.card(card.id).string
                }
            }
            for pr in card.agent?.pullRequests ?? [] {
                let repo = Self.repository(of: pr)
                if let repo {
                    allRepos.insert(repo)
                    let lower = repo.lowercased()
                    repositories[lower, default: []].insert(repo)
                    if let name = lower.split(separator: "/").last { repositories[String(name), default: []].insert(repo) }
                }
                let url = pr.url.isEmpty ? repo.map { Self.pullURL(repo: $0, number: pr.number) } : pr.url
                if let url { byNumber[pr.number, default: []].insert(url) }
            }
        }
        self.singleRepository = allRepos.count == 1 ? allRepos.first : nil
    }

    /// "owner/repo" from the PR's own field, else its GitHub URL.
    static func repository(of pr: PullRequestRef) -> String? {
        if let r = pr.repository, !r.isEmpty { return r }
        return PRLabelLogic.repository(pr.url)
    }

    /// `KEY` of `KEY-123`.
    static func team(of identifier: String) -> String? {
        identifier.firstIndex(of: "-").map { identifier[..<$0].uppercased() }
    }

    /// `<workspace>` of `https://linear.app/<workspace>/issue/KEY-123/…`.
    static func workspace(ofIssueURL url: String) -> String? {
        guard LinearOpener.identifier(fromURL: url) != nil else { return nil }
        return URL(string: url)?.pathComponents.first { $0 != "/" }
    }

    private static func pullURL(repo: String, number: Int) -> String { "https://github.com/\(repo)/pull/\(number)" }

    /// The issue's page. An identifier of a team nobody here uses (`UTF-8`, `GPT-5`) is nil.
    func url(issue identifier: String) -> String? {
        let key = identifier.uppercased()
        if let known = issues[key] { return known }
        // Not on a card: only as Linear writes it, so "page-2" stays text even with a PAGE team.
        guard identifier == key, let team = Self.team(of: key), let workspace = workspaces[team] else { return nil }
        return "https://linear.app/\(workspace)/issue/\(key)"
    }

    /// The PR `#n`: the one card PR with that number, else that number in the board's repository when it has just one.
    func url(pullRequest n: Int) -> String? {
        if let known = byNumber[n] { return known.count == 1 ? known.first : nil }
        return singleRepository.map { Self.pullURL(repo: $0, number: n) }
    }

    /// `repo#n` in a repository the board uses. `owner/repo#n` says it all, so it needs no card.
    func url(repo: String, pullRequest n: Int) -> String? {
        if let known = repositories[repo.lowercased()] {
            return known.count == 1 ? known.first.map { Self.pullURL(repo: $0, number: n) } : nil
        }
        return repo.contains("/") && !isEmpty ? Self.pullURL(repo: repo, number: n) : nil
    }
}

extension EnvironmentValues {
    /// Set on the captain chat transcript so message text can link card and PR mentions.
    @Entry var chatLinkIndex: ChatLinkIndex? = nil
}

/// Sets `chatLinkIndex` from the board's cards. A modifier of its own so only it (not the chat) re-evaluates
/// when a card changes.
struct ChatLinkScope: ViewModifier {
    var boardID: UUID
    @Environment(AppStore.self) private var store

    @Environment(LinearSync.self) private var linear: LinearSync?
    @Environment(AgentMonitor.self) private var agents

    func body(content: Content) -> some View {
        let cards = store.cards(in: boardID)
        let index = ChatLinkIndex(cards: cards, workspaces: store.linearWorkspaces(extraKeys: linear?.teamKeys ?? []),
                                  boardID: boardID)
        content
            .environment(\.chatLinkIndex, index)
            .environment(\.chatPRSource, ChatPRSource(
                identity: ObjectIdentifier(agents.prs),
                state: { ChatPRBadge.state(agents.prs.details($0)) },
                details: { agents.prs.details($0) },
                request: { urls in Task { await agents.prs.refresh(urls, force: false) } }))
            .task { await linear?.loadTeamKeys() }
    }
}

extension AppStore {
    /// Linear team key -> workspace, from every board's cards and linked team. `extraKeys` (the teams Linear lists) get
    /// the workspace too when there is only one. Not tracked: it changes about never, and the caller tracks its board.
    func linearWorkspaces(extraKeys: Set<String> = []) -> [String: String] {
        var out: [String: String] = [:]
        for card in storage.cards {
            guard let issue = card.linearIssue, let team = ChatLinkIndex.team(of: issue.identifier), out[team] == nil,
                  let workspace = ChatLinkIndex.workspace(ofIssueURL: issue.url) else { continue }
            out[team] = workspace
        }
        let all = Set(out.values)
        guard all.count == 1, let only = all.first else { return out }
        for key in extraKeys.union(storage.boards.compactMap { $0.linear?.teamKey }) where out[key.uppercased()] == nil {
            out[key.uppercased()] = only
        }
        return out
    }
}

/// Turns bare issue and PR mentions in a chat message into markdown links to the Linear issue and the GitHub PR
/// (`ChatLinks` opens them per the user's settings), and shortens their bare URLs to `KEY-123` and `repo#123`.
enum ChatAutoLink {
    // One alternation, tried left to right at each position. Spans that must stay untouched come first so
    // they swallow anything inside them: code spans, markdown links, autolinks, bare URLs.
    // Capture groups: 1 a bare web URL, 2 a bare clawban:// link, 3-4 `repo#N` / `owner/repo#N` (repo, number),
    // 5-6 `KEY-123 (its own Linear URL)`, as agents' briefs have it (identifier, URL), 7 Linear identifier, 8 `#N` number.
    private static let tokenPattern = [
        #"(?:`+)[^`]*(?:`+)"#,                                  // inline code
        #"\[[^\]\n]*\]\([^)\n]*\)"#,                            // [text](url)
        #"(?i)<img\b[^>]*>"#,                                   // <img ...>
        #"<[A-Za-z][A-Za-z0-9+.-]*:[^>\s]*>"#,                  // <https://…>
        #"((?:https?|ftp)://[^\s<>)\]]+)"#,                     // bare URL (group 1)
        #"(clawban://[^\s<>)\]]+)"#,                            // bare clawban:// link (group 2)
        #"(?<![\w/.&-])((?:[\w.-]+/)?[\w.-]+)#(\d+)(?!\w)"#,    // repo#N (groups 3, 4)
        #"(?<![\w/.#-])([A-Za-z][A-Za-z0-9]{1,9}-\d+) \((https://linear\.app/[^\s<>)/]+/issue/\5(?:[/?#][^\s<>)]*)?)\)"#, // (groups 5, 6)
        #"(?<![\w/.#-])([A-Za-z][A-Za-z0-9]{1,9}-\d+)(?!\w|-\w)"#, // PLA-1868 (group 7)
        #"(?<![\w/&#.-])#(\d+)(?!\w)"#,                         // #N (group 8)
    ].joined(separator: "|")

    private static let tokens = try! NSRegularExpression(pattern: tokenPattern)

    /// `markdown` with mentions of the index's cards and PRs made into links. Everything else is byte-identical.
    static func link(_ markdown: String, index: ChatLinkIndex) -> String {
        guard markdown.contains("://") || (!index.isEmpty && markdown.utf8.contains(where: { $0 == 0x23 || $0 == 0x2D }))
        else { return markdown }

        var out = ""
        out.reserveCapacity(markdown.utf8.count + 64)
        var run = ""            // consecutive non-fence lines, linked together
        var fence: Character?   // the fence character while inside a fenced block
        var changed = false

        func flush() {
            guard !run.isEmpty else { return }
            let linked = linkRun(run, index: index)
            if linked != run { changed = true }
            out += linked
            run = ""
        }

        var start = markdown.startIndex
        while start < markdown.endIndex {
            let end = markdown[start...].firstIndex(of: "\n").map { markdown.index(after: $0) } ?? markdown.endIndex
            let line = markdown[start..<end]
            if let f = fence {
                out += line
                if isFence(line, char: f, closing: true) { fence = nil }
            } else if let f = fenceOpener(line) {
                flush()
                out += line
                fence = f
            } else {
                run += line
            }
            start = end
        }
        flush()
        return changed ? out : markdown
    }

    private static func fenceOpener(_ line: Substring) -> Character? {
        for c in ["`", "~"] as [Character] where isFence(line, char: c, closing: false) { return c }
        return nil
    }

    /// A line of 3+ `char`s after up to 3 spaces; an opening fence may carry an info string, a closing one may not.
    private static func isFence(_ line: Substring, char: Character, closing: Bool) -> Bool {
        var i = line.startIndex
        var spaces = 0
        while i < line.endIndex, line[i] == " ", spaces < 4 { i = line.index(after: i); spaces += 1 }
        guard spaces < 4 else { return false }
        var n = 0
        while i < line.endIndex, line[i] == char { i = line.index(after: i); n += 1 }
        guard n >= 3 else { return false }
        let rest = line[i...].trimmingCharacters(in: .whitespacesAndNewlines)
        if closing { return rest.isEmpty }
        return char == "~" || !rest.contains("`")
    }

    private static func linkRun(_ text: String, index: ChatLinkIndex) -> String {
        let ns = text as NSString
        let full = NSRange(location: 0, length: ns.length)
        var result = ""
        var last = 0
        tokens.enumerateMatches(in: text, options: [], range: full) { m, _, _ in
            guard let m else { return }
            func group(_ i: Int) -> String? {
                let r = m.range(at: i)
                return r.location == NSNotFound ? nil : ns.substring(with: r)
            }
            let start = m.range.location
            var length = m.range.length
            let label: String, target: String?
            if let url = group(1) {
                let raw = trimmed(url)
                label = shortLabel(raw) ?? raw
                target = label == raw ? nil : raw                // any other URL: the renderer links it as it is
                length = (raw as NSString).length
            } else if let url = group(2) {
                let raw = trimmed(url)
                let link = URL(string: raw).flatMap(DeepLink.init(url:))
                label = link?.label ?? raw
                target = link?.string
                length = (raw as NSString).length
            } else if let repo = group(3) {
                label = ns.substring(with: m.range)
                target = group(4).flatMap(Int.init).flatMap { index.url(repo: repo, pullRequest: $0) }
            } else if let issue = group(5), let url = group(6) {
                label = issue                                    // one link, not "KEY-123 (KEY-123)"
                target = url
            } else if let issue = group(7) {
                label = issue
                target = index.url(issue: issue)
            } else if let digits = group(8), let n = Int(digits) {
                label = "#" + digits
                // "#1" and "#12" are as often list items as PRs: link those only where the text says PR.
                target = digits.count >= 3 || saysPR(ns, before: start) ? index.url(pullRequest: n) : nil
            } else {
                return                                           // a protected span: leave as is
            }
            guard let target else { return }
            result += ns.substring(with: NSRange(location: last, length: start - last))
            result += "[\(label)](\(target))"
            last = start + length
        }
        guard last > 0 else { return text }
        result += ns.substring(from: last)
        return result
    }

    /// Sentence punctuation after a bare URL isn't the URL's.
    private static func trimmed(_ url: String) -> String {
        var raw = url
        while let c = raw.last, ".,;:!?*_'\"".contains(c) { raw.removeLast() }
        return raw
    }

    /// `KEY-123` for a Linear issue URL, `repo#123` for a GitHub PR URL; nil for any other.
    static func shortLabel(_ url: String) -> String? {
        if let issue = LinearOpener.identifier(fromURL: url) { return issue.uppercased() }
        return PROpener.parse(url).map { "\($0.repo)#\($0.number)" }
    }

    /// "PR ", or a list that starts with it: "PRs #36, #35 and ".
    private static let prLead = try! NSRegularExpression(
        pattern: #"(?<![A-Za-z0-9])(?:PRs?|pull requests?) (?:#\d+(?:, ?(?:and )?| and | & | ?/ ?))*$"#, options: .caseInsensitive)

    private static func saysPR(_ text: NSString, before location: Int) -> Bool {
        let from = max(0, location - 120)
        let lead = text.substring(with: NSRange(location: from, length: location - from))
        return prLead.firstMatch(in: lead, range: NSRange(location: 0, length: (lead as NSString).length)) != nil
    }
}

/// Captain messages often end with a line that is only an "Open in Clawban" link, written for T3 and notifications. In
/// Clawban's own chat it is noise: dropped when the text links there already or it leads to this very chat, else shown
/// as a button that says where it goes.
enum ChatFooterLink {
    static func split(_ text: String, boardID: UUID?) -> (body: String, link: DeepLink?) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasSuffix(")"), let open = trimmed.range(of: "[Open in Clawban](", options: .backwards),
              let url = URL(string: String(trimmed[open.upperBound...].dropLast())), let link = DeepLink(url: url) else {
            return (text, nil)
        }
        let before = trimmed[..<open.lowerBound]
        // Only a line of its own: at the end of a sentence it's part of the sentence.
        guard let newline = before.last(where: { $0 != " " }), newline.isNewline else { return (text, nil) }
        let body = before.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !body.isEmpty else { return (text, nil) }
        if body.range(of: link.string, options: .caseInsensitive) != nil { return (body, nil) }
        switch link {
        case .board(let id), .mate(let id): return (body, id == boardID ? nil : link)
        case .inbox, .card, .agentChat, .mission: return (body, link)
        }
    }
}
