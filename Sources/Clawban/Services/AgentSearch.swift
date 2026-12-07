import Foundation

/// ⌘K agent search: fuzzy matching over card titles, Linear ids and board names, plus PR lookups by number or
/// GitHub URL. Pure, so it's testable without a window.
enum AgentSearch {
    /// A query that names a pull request.
    enum PRQuery: Equatable {
        /// "25296" or "#25296".
        case number(Int)
        /// "https://github.com/owner/repo/pull/25296[/files…]".
        case url(owner: String, repo: String, number: Int)
    }

    /// Parses "#123", "123" or a GitHub PR URL (scheme optional, trailing path tolerated). nil otherwise.
    static func prQuery(_ raw: String) -> PRQuery? {
        let q = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return nil }
        let digits = q.hasPrefix("#") ? String(q.dropFirst()) : q
        if !digits.isEmpty, digits.count <= 9, digits.allSatisfy(\.isASCIIDigit), let n = Int(digits) {
            return .number(n)
        }
        let lower = q.lowercased()
        let url = lower.hasPrefix("github.com/") || lower.hasPrefix("www.github.com/") ? "https://" + q : q
        guard let p = PROpener.parse(url), let n = Int(p.number) else { return nil }
        return .url(owner: p.owner, repo: p.repo, number: n)
    }

    /// The query looks like a URL: only PR matching applies, not fuzzy matching.
    static func isURL(_ raw: String) -> Bool {
        let q = raw.trimmingCharacters(in: .whitespaces).lowercased()
        return q.hasPrefix("http://") || q.hasPrefix("https://") || q.hasPrefix("github.com/")
            || q.hasPrefix("www.github.com/")
    }

    /// The number of a Linear identifier: 1745 for "PLA-1745". nil for anything else.
    static func linearNumber(_ identifier: String) -> Int? {
        guard let dash = identifier.lastIndex(of: "-"), dash != identifier.startIndex else { return nil }
        let digits = identifier[identifier.index(after: dash)...]
        guard !digits.isEmpty, digits.count <= 9, digits.allSatisfy(\.isASCIIDigit) else { return nil }
        return Int(digits)
    }

    /// The PR is the one the query names. A URL query also has to match the PR's owner and repo.
    static func matches(_ pr: PullRequestRef, _ query: PRQuery) -> Bool {
        switch query {
        case .number(let n):
            return pr.number == n
        case .url(let owner, let repo, let n):
            guard pr.number == n else { return false }
            if let p = PROpener.parse(pr.url) {
                return p.owner.caseInsensitiveCompare(owner) == .orderedSame
                    && p.repo.caseInsensitiveCompare(repo) == .orderedSame
            }
            // No parseable URL: fall back to "owner/repo" when T3 gave one.
            return pr.repository?.caseInsensitiveCompare("\(owner)/\(repo)") == .orderedSame
        }
    }

    // MARK: Fuzzy matching

    /// How well `query` matches `text`, higher is better; nil when it doesn't. Tiers (best first): exact, prefix,
    /// contiguous at a word start, contiguous, every word of the query contiguous, then a scattered subsequence.
    static func score(_ query: String, in text: String) -> Int? {
        let q = normalize(query)
        let t = normalize(text)
        guard !q.isEmpty, !t.isEmpty else { return nil }
        if t == q { return 1000 }
        let lengthPenalty = min(t.count - q.count, 50)
        if t.hasPrefix(q) { return 900 - lengthPenalty }
        if let r = t.range(of: q) {
            return (isWordStart(t, r.lowerBound) ? 800 : 700) - lengthPenalty
        }
        let words = q.split(whereSeparator: \.isWhitespace).map(String.init)
        if words.count > 1, words.allSatisfy({ t.contains($0) }) {
            let startHits = words.filter { w in
                t.ranges(of: w).contains { isWordStart(t, $0.lowerBound) }
            }.count
            return 600 + 10 * startHits - lengthPenalty
        }
        return subsequenceScore(Array(q.filter { !$0.isWhitespace }), Array(t))
    }

    /// Scattered match: every query character appears in order. Rewards word starts and runs, penalises gaps.
    /// Always below 500, under every contiguous tier.
    private static func subsequenceScore(_ q: [Character], _ t: [Character]) -> Int? {
        guard !q.isEmpty else { return nil }
        var qi = 0
        var bonus = 0
        var last: Int?
        var first: Int?
        for (i, ch) in t.enumerated() where qi < q.count && ch == q[qi] {
            if first == nil { first = i }
            if i == 0 || !isAlnum(t[i - 1]) { bonus += 8 }
            if let last, last == i - 1 { bonus += 5 } else if let last { bonus -= min(i - last - 1, 10) }
            last = i
            qi += 1
        }
        guard qi == q.count, let first else { return nil }
        return max(1, min(499, 300 + bonus - min(first, 20)))
    }

    private static func normalize(_ s: String) -> String {
        s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func isAlnum(_ c: Character) -> Bool { c.isLetter || c.isNumber }

    private static func isWordStart(_ s: String, _ i: String.Index) -> Bool {
        i == s.startIndex || !isAlnum(s[s.index(before: i)])
    }

    // MARK: Results

    /// Cards with an agent matching `query`, best first. `cards` is the empty-query order and breaks ties.
    /// A PR query puts the cards with that PR first, and a bare number ("1745", "#1745") ranks a card whose Linear id has
    /// that number ("PLA-1745") with them. A bare number still fuzzy-matches titles and Linear ids below.
    static func results(query: String, cards: [Card], boardName: (UUID) -> String?) -> [Card] {
        let cards = cards.filter { $0.agent != nil }
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return cards }

        var scored: [(card: Card, score: Int, index: Int)] = []
        let pr = prQuery(q)
        let url = isURL(q)
        let fuzzy = q.hasPrefix("#") ? String(q.dropFirst()) : q
        for (i, card) in cards.enumerated() {
            if let pr, card.agent?.pullRequests.contains(where: { matches($0, pr) }) == true {
                scored.append((card, 2000, i))
                continue
            }
            if case .number(let n)? = pr, card.linearIssue.flatMap({ linearNumber($0.identifier) }) == n {
                scored.append((card, 2000, i))
                continue
            }
            guard !url, !fuzzy.isEmpty else { continue }
            let title = score(fuzzy, in: card.title)
            let linear = card.linearIssue.flatMap { score(fuzzy, in: $0.identifier) }
            // A board name match ranks below a good title match: every card on the board shares it.
            let board = boardName(card.boardID).flatMap { score(fuzzy, in: $0) }.map { $0 * 6 / 10 }
            if let best = [title, linear, board].compactMap({ $0 }).max() {
                scored.append((card, best, i))
            }
        }
        return scored.sorted { $0.score != $1.score ? $0.score > $1.score : $0.index < $1.index }.map(\.card)
    }

    /// The empty-query order: the sidebar's in-flight agents (by group), then every other card with an agent,
    /// most recently updated first.
    static func defaultOrder(inFlight: [Card], all: [Card]) -> [Card] {
        let shown = Set(inFlight.map(\.id))
        let rest = all.filter { $0.agent != nil && !shown.contains($0.id) }
            .sorted { recency($0) > recency($1) }
        return inFlight + rest
    }

    /// When the agent last changed (T3's update time, else when it started).
    static func recency(_ card: Card) -> Date {
        card.agent?.updatedAt ?? card.agent?.startedAt ?? card.updatedAt
    }
}

@MainActor
extension AppStore {
    /// ⌘K: cards with an agent matching `query` (see `AgentSearch.results`).
    func searchAgents(_ query: String) -> [Card] {
        let order = AgentSearch.defaultOrder(inFlight: agentCardsByGroup.flatMap(\.cards), all: cardsWithAgents)
        return AgentSearch.results(query: query, cards: order) { [self] in board($0)?.name }
    }
}

private extension Character {
    var isASCIIDigit: Bool { isASCII && isNumber }
}
