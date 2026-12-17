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

    /// What a pasted text names: a GitHub PR link or a Linear issue (link or identifier like "PLA-1745").
    enum PastedReference: Equatable {
        case pullRequest(PRQuery)
        case linear(String)

        /// Only a whole, single-line paste counts, and a PR only by its URL: a bare "1745" is just a number.
        static func parse(_ text: String) -> PastedReference? {
            let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !t.isEmpty, t.count <= 300, !t.contains(where: \.isNewline), !t.contains(" ") else { return nil }
            if isURL(t), case .url? = prQuery(t) { return .pullRequest(prQuery(t)!) }
            if let id = LinearImport.parseReference(t) { return .linear(id) }
            return nil
        }
    }

    /// The cards with an agent that this reference points at.
    static func agentCards(for ref: PastedReference, in cards: [Card]) -> [Card] {
        cards.filter { card in
            guard let agent = card.agent else { return false }
            switch ref {
            case .pullRequest(let q): return agent.pullRequests.contains { matches($0, q) }
            case .linear(let id): return card.linearIssue?.identifier.caseInsensitiveCompare(id) == .orderedSame
            }
        }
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

    /// Pre-normalized query tokens so `score` doesn't re-normalize/split the query on every card.
    private struct PreparedQuery {
        let normalized: String
        let words: [String]
        let compact: [Character]

        init?(_ raw: String) {
            let q = AgentSearch.normalize(raw)
            guard !q.isEmpty else { return nil }
            self.normalized = q
            self.words = q.split(whereSeparator: \.isWhitespace).map(String.init)
            self.compact = Array(q.filter { !$0.isWhitespace })
        }
    }

    /// How well `query` matches `text`, higher is better; nil when it doesn't. Tiers (best first): exact, prefix,
    /// contiguous at a word start, contiguous, every word of the query contiguous, then a scattered subsequence.
    static func score(_ query: String, in text: String) -> Int? {
        guard let prepared = PreparedQuery(query) else { return nil }
        return score(prepared, inNormalized: normalize(text))
    }

    private static func score(_ prepared: PreparedQuery, in text: String) -> Int? {
        score(prepared, inNormalized: normalize(text))
    }

    private static func score(_ prepared: PreparedQuery, inNormalized t: String) -> Int? {
        let q = prepared.normalized
        guard !q.isEmpty, !t.isEmpty else { return nil }
        if t == q { return 1000 }
        let lengthPenalty = min(t.count - q.count, 50)
        if t.hasPrefix(q) { return 900 - lengthPenalty }
        if let r = t.range(of: q) {
            return (isWordStart(t, r.lowerBound) ? 800 : 700) - lengthPenalty
        }
        let words = prepared.words
        if words.count > 1, words.allSatisfy({ t.contains($0) }) {
            let startHits = words.filter { w in
                t.ranges(of: w).contains { isWordStart(t, $0.lowerBound) }
            }.count
            return 600 + 10 * startHits - lengthPenalty
        }
        return subsequenceScore(prepared.compact, Array(t))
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
        let linearRef: String? = { if case .linear(let id)? = PastedReference.parse(q) { return id } else { return nil } }()
        let url = isURL(q)
        let fuzzy = q.hasPrefix("#") ? String(q.dropFirst()) : q
        let preparedFuzzy = url ? nil : PreparedQuery(fuzzy)
        var boardScoreCache: [UUID: Int?] = [:]
        for (i, card) in cards.enumerated() {
            if let pr, card.agent?.pullRequests.contains(where: { matches($0, pr) }) == true {
                scored.append((card, 2000, i))
                continue
            }
            if let linearRef, card.linearIssue?.identifier.caseInsensitiveCompare(linearRef) == .orderedSame {
                scored.append((card, 2000, i))
                continue
            }
            if case .number(let n)? = pr, card.linearIssue.flatMap({ linearNumber($0.identifier) }) == n {
                scored.append((card, 2000, i))
                continue
            }
            guard let preparedFuzzy else { continue }
            let title = score(preparedFuzzy, in: card.title)
            let linear = card.linearIssue.flatMap { score(preparedFuzzy, in: $0.identifier) }
            // A board name match ranks below a good title match: every card on the board shares it.
            let board: Int?
            if let cached = boardScoreCache[card.boardID] {
                board = cached
            } else {
                let computed = boardName(card.boardID).flatMap { score(preparedFuzzy, in: $0) }.map { $0 * 6 / 10 }
                boardScoreCache[card.boardID] = computed
                board = computed
            }
            var best: Int? = title
            if let linear, best == nil || linear > best! { best = linear }
            if let board, best == nil || board > best! { best = board }
            if let best {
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

/// New T3 Session: an in-progress session the prompt seems to be about, so the user can go to it instead of
/// starting a duplicate.
struct SessionSuggestion: Equatable, Hashable, Identifiable {
    enum Kind: Equatable, Hashable {
        /// The prompt names the card's Linear issue.
        case ticket
        /// The card's title strongly matches the prompt.
        case similar
        /// The prompt is a GitHub PR link the card's agent opened.
        case pullRequest
    }

    var cardID: UUID
    var kind: Kind
    var id: UUID { cardID }
}

extension AgentSearch {
    /// Similar-title suggestions are shown at most this many at a time.
    static let maxSimilarSessions = 3
    /// Similar-title matching starts once the prompt has this many words.
    static let similarMinWords = 3
    /// The lowest `score` that counts as a strong match: every contiguous tier (exact, prefix, substring, all
    /// words present), never a scattered subsequence (always below 500).
    static let strongScore = 500

    private static let bareLinearRegex = try! NSRegularExpression(
        pattern: #"(?<![A-Za-z0-9])[A-Za-z]{2,10}-[0-9]{1,9}(?![A-Za-z0-9])"#
    )
    private static let linearURLRegex = try! NSRegularExpression(
        pattern: #"[^\s<>()\[\]"']*linear\.app/[^\s<>()\[\]"']*"#,
        options: .caseInsensitive
    )

    /// Linear identifiers the text names, uppercased, de-duplicated, in order of appearance: bare ids ("PLA-1234",
    /// any case, anywhere in a sentence) and Linear issue URLs.
    static func linearReferences(in text: String) -> [String] {
        var found: [(offset: Int, id: String)] = []
        let ns = text as NSString
        let full = NSRange(location: 0, length: ns.length)
        if text.contains("-") {
            for m in bareLinearRegex.matches(in: text, range: full) {
                found.append((m.range.location, ns.substring(with: m.range).uppercased()))
            }
        }
        // URLs also go through LinearImport, which accepts team keys the bare pattern doesn't (digits, "_").
        if text.localizedCaseInsensitiveContains("linear.app/") {
            for m in linearURLRegex.matches(in: text, range: full) {
                if let id = LinearImport.parseReference(ns.substring(with: m.range)) { found.append((m.range.location, id)) }
            }
        }
        guard !found.isEmpty else { return [] }
        var seen = Set<String>()
        return found.sorted { $0.offset < $1.offset }.compactMap { seen.insert($0.id).inserted ? $0.id : nil }
    }

    /// The first Linear identifier the prompt names that no card has yet (as its ticket or an imported copy's), uppercased.
    /// New T3 Session offers to link the new card to it.
    static func unattachedLinearReference(in prompt: String, cards: [Card]) -> String? {
        let taken = Set(cards.flatMap { [$0.linear?.identifier, $0.importedFrom?.identifier] }.compactMap { $0?.uppercased() })
        return linearReferences(in: prompt).first { !taken.contains($0.uppercased()) }
    }

    /// A session still under way: the card has an agent that isn't settled or missing, and isn't being deleted.
    /// Cards in Done still count until their thread is settled.
    static func isInProgress(_ card: Card) -> Bool {
        guard let agent = card.agent, !card.pendingArchive else { return false }
        return !agent.isSettled && agent.status != .missing
    }

    /// How strongly the prompt and a card title match; nil unless strong. Either the prompt is found in the title,
    /// or a title of `similarMinWords`+ words is found in the prompt (the user pasted or retyped the ticket's title).
    static func similarity(prompt: String, title: String) -> Int? {
        guard let preparedPrompt = PreparedQuery(prompt) else { return nil }
        return similarity(preparedPrompt: preparedPrompt, title: title)
    }

    private static func similarity(preparedPrompt: PreparedQuery, title: String) -> Int? {
        let normalizedTitle = normalize(title)
        guard !normalizedTitle.isEmpty else { return nil }
        let forward = score(preparedPrompt, inNormalized: normalizedTitle).flatMap { $0 >= strongScore ? $0 : nil }
        let titleWords = normalizedTitle.split(whereSeparator: \.isWhitespace).map(String.init)
        let reverse: Int?
        if titleWords.count >= similarMinWords {
            let preparedTitle = PreparedQuery(title)
            reverse = preparedTitle.flatMap { score($0, inNormalized: preparedPrompt.normalized) }.flatMap { $0 >= strongScore ? $0 : nil }
        } else {
            reverse = nil
        }
        if let forward, let reverse { return max(forward, reverse) }
        return forward ?? reverse
    }

    /// In-progress sessions the prompt seems to be about. First every card whose Linear issue the prompt names
    /// (in the order the prompt names them), then up to `maxSimilarSessions` cards whose title strongly matches a
    /// prompt of `similarMinWords`+ words, best first. A card appears once. `cards` is the search's default order
    /// and breaks ties.
    static func sessionSuggestions(prompt: String, cards: [Card]) -> [SessionSuggestion] {
        let text = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return [] }
        // A pasted PR link names the session that opened it, finished or not: that's the one to go back to.
        if let ref = PastedReference.parse(text), case .pullRequest = ref {
            return agentCards(for: ref, in: cards).filter { !$0.pendingArchive }
                .map { SessionSuggestion(cardID: $0.id, kind: .pullRequest) }
        }
        let live = cards.filter(isInProgress)
        var result: [SessionSuggestion] = []
        var taken = Set<UUID>()

        let refs = linearReferences(in: text)
        if !refs.isEmpty {
            var liveByID: [String: [Card]] = [:]
            for card in live {
                if let ident = card.linearIssue?.identifier.uppercased() {
                    liveByID[ident, default: []].append(card)
                }
            }
            for ref in refs {
                for card in liveByID[ref.uppercased()] ?? [] where taken.insert(card.id).inserted {
                    result.append(SessionSuggestion(cardID: card.id, kind: .ticket))
                }
            }
        }

        guard let preparedPrompt = PreparedQuery(text), preparedPrompt.words.count >= similarMinWords else { return result }
        let similar = live.enumerated().compactMap { i, card -> (card: Card, score: Int, index: Int)? in
            guard !taken.contains(card.id), let s = similarity(preparedPrompt: preparedPrompt, title: card.title) else { return nil }
            return (card, s, i)
        }
        .sorted { $0.score != $1.score ? $0.score > $1.score : $0.index < $1.index }
        .prefix(maxSimilarSessions)
        return result + similar.map { SessionSuggestion(cardID: $0.card.id, kind: .similar) }
    }
}

/// Where ⌘N with a pasted PR link opens the session that already has it: Clawban's own chat (the default) or the
/// agent's app (T3 Code, or Rex for a Rex agent). Set in Settings.
enum SessionLinkTarget: String, CaseIterable {
    case clawban, agentApp

    static let key = "sessionLinkOpenTarget"

    static var current: SessionLinkTarget {
        SessionLinkTarget(rawValue: UserDefaults.standard.string(forKey: key) ?? "") ?? .clawban
    }
}

@MainActor
extension AppStore {
    /// New T3 Session: the card whose agent opened the PR the prompt is (nil when it isn't a PR link or no session has it).
    func sessionForPastedPR(_ prompt: String) -> Card? {
        guard case .pullRequest? = AgentSearch.PastedReference.parse(prompt) else { return nil }
        return existingSessions(forPrompt: prompt).first { $0.kind == .pullRequest }.flatMap { card($0.cardID) }
    }

    /// New T3 Session: in-progress sessions on any board the prompt seems to be about
    /// (see `AgentSearch.sessionSuggestions`).
    func existingSessions(forPrompt prompt: String) -> [SessionSuggestion] {
        AgentSearch.sessionSuggestions(prompt: prompt, cards: sessionSearchOrder())
    }

    /// The cards a session search walks, in its default order (breaks ties).
    func sessionSearchOrder() -> [Card] {
        AgentSearch.defaultOrder(inFlight: agentCardsByGroup.flatMap(\.cards), all: cardsWithAgents)
    }

    /// ⌘K: cards with an agent matching `query` (see `AgentSearch.results`).
    func searchAgents(_ query: String) -> [Card] {
        let order = AgentSearch.defaultOrder(inFlight: agentCardsByGroup.flatMap(\.cards), all: cardsWithAgents)
        return AgentSearch.results(query: query, cards: order) { [self] in board($0)?.name }
    }
}

private extension Character {
    var isASCIIDigit: Bool { isASCII && isNumber }
}
