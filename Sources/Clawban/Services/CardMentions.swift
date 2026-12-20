import Foundation

/// `@` completion in the captain chat: find the `@word` being typed, rank the cards it could mean, and write the
/// reference the captain reads (a markdown link to the card, so it resolves exactly and the user can click it).
enum CardMentions {
    struct Token: Equatable {
        var range: NSRange
        var query: String
    }

    /// A match for the picker: the card, and what matched when it wasn't the title.
    struct Match: Identifiable, Equatable {
        var card: Card
        var detail: String?
        /// The column the card sits in, and that column's place on its board (0 = first).
        var column: BoardColumn?
        var rank: Int = 0
        var id: UUID { card.id }
    }

    /// The `@query` ending at `cursor`: the `@` starts the text or follows whitespace, and the query has no
    /// line break. Spaces are allowed (titles have them); the picker simply closes when nothing matches.
    static func token(in text: String, cursor: Int) -> Token? {
        let ns = text as NSString
        guard cursor >= 1, cursor <= ns.length else { return nil }
        let at = UInt16(UInt8(ascii: "@"))
        var i = cursor - 1
        while i >= 0 {
            let c = ns.character(at: i)
            if c == at { break }
            if c == 10 || c == 13 || cursor - i > 60 { return nil }
            i -= 1
        }
        guard i >= 0 else { return nil }
        if i > 0, let prev = Unicode.Scalar(ns.character(at: i - 1)), !CharacterSet.whitespacesAndNewlines.contains(prev) {
            return nil
        }
        return Token(range: NSRange(location: i, length: cursor - i),
                     query: ns.substring(with: NSRange(location: i + 1, length: cursor - i - 1)))
    }

    /// Cards matching `query` by Linear identifier, title words, PR number, URL or title, or branch. Cards on
    /// `boardID` come first; an empty query lists that board's cards.
    static func search(_ cards: [Card], query: String, boardID: UUID?, details: (String) -> PRDetails?,
                       column: (Card) -> (index: Int, column: BoardColumn)? = { _ in nil },
                       limit: Int = 8) -> [Match] {
        func make(_ card: Card, _ detail: String? = nil) -> Match {
            let c = column(card)
            return Match(card: card, detail: detail, column: c?.column, rank: c?.index ?? 0)
        }
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        let words = q.split(separator: " ").map(String.init)
        let digits = q.hasPrefix("#") ? String(q.dropFirst()) : q
        let digitsNumber: Int? = (!digits.isEmpty && digits.allSatisfy(\.isNumber)) ? Int(digits) : nil
        var scored: [(match: Match, score: Int)] = []
        for card in cards where !card.pendingArchive {
            let home = card.boardID == boardID ? 0 : 1000
            if q.isEmpty {
                if home == 0 { scored.append((make(card), home)) }
                continue
            }
            let title = card.title.lowercased()
            let ident = card.linearIssue?.identifier.lowercased()
            var best: (score: Int, detail: String?)?
            func consider(_ score: Int, _ detail: String?) { if best == nil || score < best!.score { best = (score, detail) } }
            if let ident {
                if ident == q { consider(0, nil) } else if ident.hasPrefix(q) { consider(1, nil) } else if ident.contains(q) { consider(3, nil) }
            }
            if title.hasPrefix(q) { consider(2, nil) }
            else if words.allSatisfy({ title.contains($0) }) { consider(4, nil) }
            for pr in card.agent?.pullRequests ?? [] {
                let d = details(pr.url)
                let label = "PR #\(pr.number)" + (d.map { " " + $0.title } ?? "")
                if let digitsNumber, pr.number == digitsNumber { consider(1, label) }
                else if pr.url.lowercased().contains(q) { consider(2, label) }
                else if let lowerTitle = d?.title.lowercased(), words.allSatisfy({ lowerTitle.contains($0) }) { consider(5, label) }
                else if let b = d?.headRefName?.lowercased(), b.contains(q) { consider(6, label) }
            }
            if let b = card.agent?.branch?.lowercased(), b.contains(q) { consider(6, "branch \(card.agent?.branch ?? "")") }
            if let best { scored.append((make(card, best.detail), best.score + home)) }
        }
        // Best match first; among equally good matches (and for an empty query) the card further left on its
        // board comes first, so Triage and To Do rise and Done sinks.
        return scored.sorted {
            if $0.score != $1.score { return $0.score < $1.score }
            if $0.match.rank != $1.match.rank { return $0.match.rank < $1.match.rank }
            return $0.match.card.sortOrder < $1.match.card.sortOrder
        }.prefix(limit).map(\.match)
    }

    /// What goes in the message, e.g. `[PLA-12 Fix export](clawban://card/<id>)`.
    static func reference(for card: Card) -> String {
        let label = (card.linearIssue.map { $0.identifier + " " } ?? "") + MateNotifications.oneLine(card.title, limit: 60)
        let safe = label.replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")")
        return "[\(safe)](\(DeepLink.card(card.id).string))"
    }

    /// `text` with the card's reference put at `cursor` (⌘-click on a card), spaced from the words around it, and the
    /// cursor after it. A cursor past the end (or none) appends.
    static func insert(_ card: Card, into text: String, at cursor: Int?) -> (text: String, cursor: Int) {
        insert(reference: reference(for: card), into: text, at: cursor)
    }

    /// The same for any reference (a card's or a mission's).
    static func insert(reference: String, into text: String, at cursor: Int?) -> (text: String, cursor: Int) {
        let ns = text as NSString
        let at = min(max(cursor ?? ns.length, 0), ns.length)
        func isSpace(_ i: Int) -> Bool {
            guard let u = UnicodeScalar(ns.character(at: i)) else { return false }
            return CharacterSet.whitespacesAndNewlines.contains(u)
        }
        let before = at > 0 && !isSpace(at - 1) ? " " : ""
        let after = at < ns.length && isSpace(at) ? "" : " "
        let insertion = before + reference + after
        let result = ns.replacingCharacters(in: NSRange(location: at, length: 0), with: insertion)
        return (result, at + (insertion as NSString).length)
    }

    /// `text` with the `@query` at `range` replaced by the reference and a space, and the cursor after it.
    static func insert(_ card: Card, into text: String, replacing range: NSRange) -> (text: String, cursor: Int) {
        insert(reference: reference(for: card), into: text, replacing: range)
    }

    /// The same for any reference (a card's or a mission's).
    static func insert(reference: String, into text: String, replacing range: NSRange) -> (text: String, cursor: Int) {
        let ns = text as NSString
        let insertion = reference + " "
        var end = range.location + range.length
        if end < ns.length, ns.character(at: end) == UInt16(UInt8(ascii: " ")) { end += 1 }
        let result = ns.replacingCharacters(in: NSRange(location: range.location, length: end - range.location), with: insertion)
        return (result, range.location + (insertion as NSString).length)
    }
}

/// `@` completion for missions: the open missions of the board, ranked by how the query matches their title or goal.
/// The reference is a markdown link to `clawban://mission/<id>`; the captain reads the id and passes it to
/// `clawban_update_mission` and the other mission tools.
enum MissionMentions {
    /// Open missions matching `query` (all of them for an empty one), best match first, then in board order.
    static func search(_ missions: [Mission], query: String, limit: Int = 3) -> [Mission] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        let words = q.split(separator: " ").map(String.init)
        var scored: [(mission: Mission, score: Int, order: Int)] = []
        for (order, m) in missions.enumerated() where m.isOpen {
            let title = m.title.lowercased()
            let score: Int
            if q.isEmpty { score = 0 }
            else if title.hasPrefix(q) { score = 1 }
            else if words.allSatisfy({ title.contains($0) }) { score = 2 }
            else {
                let goal = m.goal.lowercased()
                if words.allSatisfy({ goal.contains($0) }) { score = 3 }
                else if "mission".hasPrefix(q) { score = 4 }
                else { continue }
            }
            scored.append((m, score, order))
        }
        return scored.sorted { ($0.score, $0.order) < ($1.score, $1.order) }.prefix(limit).map(\.mission)
    }

    /// What goes in the message, e.g. `[Mission: Offline mode](clawban://mission/<id>)`.
    static func reference(for mission: Mission) -> String {
        let label = "Mission: " + MateNotifications.oneLine(mission.title, limit: 60)
        let safe = label.replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")")
        return "[\(safe)](\(DeepLink.mission(mission.id).string))"
    }
}

/// `@`-mentions of another board or one of its canvases, for chats whose agent can ask that board's captain
/// (`clawban_ask_board_mate`) or read the canvas (`clawban_canvas_get`).
/// References are `[Board: Name](clawban://board/<id>)` and `[Canvas: Title](clawban://canvas/<board id>/<canvas id>)`.
enum BoardMentions {
    struct Match: Identifiable {
        enum Kind { case board, canvas }
        var kind: Kind
        var board: Board
        var canvas: MateCanvas?
        var id: String { kind == .board ? "board-\(board.id)" : "canvas-\(board.id)-\(canvas?.id ?? "")" }
        var reference: String {
            if let canvas { return BoardMentions.reference(for: canvas, on: board) }
            return BoardMentions.reference(for: board)
        }
    }

    /// Boards (other than `excluding`) and their canvases matching `query`, boards first. An empty query lists nothing:
    /// these rows only appear once the user types something, so they don't crowd out cards and missions.
    static func search(_ boards: [Board], query: String, excluding: UUID? = nil, limit: Int = 3) -> [Match] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return [] }
        let words = q.split(separator: " ").map(String.init)
        func score(_ title: String) -> Int? {
            let t = title.lowercased()
            if t.hasPrefix(q) { return 1 }
            if words.allSatisfy({ t.contains($0) }) { return 2 }
            return nil
        }
        var boardHits: [(Int, Match)] = []
        var canvasHits: [(Int, Match)] = []
        for b in boards where b.id != excluding {
            if let s = score(b.name) { boardHits.append((s, Match(kind: .board, board: b))) }
            for c in b.boardCanvases {
                if let s = score(c.title) { canvasHits.append((s, Match(kind: .canvas, board: b, canvas: c))) }
            }
        }
        let sort = { (a: (Int, Match), b: (Int, Match)) in a.0 < b.0 }
        return (boardHits.sorted(by: sort).prefix(limit) + canvasHits.sorted(by: sort).prefix(limit)).map(\.1)
    }

    private static func label(_ kind: String, _ name: String) -> String {
        let one = MateNotifications.oneLine(name, limit: 60)
        return (kind + ": " + one).replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")")
    }

    static func reference(for board: Board) -> String {
        "[\(label("Board", board.name))](\(DeepLink.board(board.id).string))"
    }

    static func reference(for canvas: MateCanvas, on board: Board) -> String {
        "[\(label("Canvas", canvas.title))](\(canvasURL(canvasID: canvas.id, boardID: board.id)))"
    }

    static func canvasURL(canvasID: String, boardID: UUID) -> String {
        let enc = canvasID.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed.subtracting(CharacterSet(charactersIn: "/"))) ?? canvasID
        return "clawban://canvas/\(boardID.uuidString)/\(enc)"
    }

    /// The board and canvas ids in a `clawban://canvas/<board id>/<canvas id>` link.
    static func parseCanvasLink(_ raw: String) -> (boardID: UUID, canvasID: String)? {
        guard let url = URL(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)), url.scheme?.lowercased() == DeepLink.scheme,
              url.host?.lowercased() == "canvas" else { return nil }
        let parts = url.pathComponents.filter { $0 != "/" }
        guard parts.count == 2, let board = UUID(uuidString: parts[0]) else { return nil }
        return (board, parts[1])
    }
}

/// `@`-mentions of a board's captain (its own thread, `@captain-of-<board>`) or an open mission's mate, for the PR review
/// chat, whose agent can ask them with `clawban_ask_board_mate`. The reference carries the id the tool needs:
/// `[Captain: Name](clawban://board/<board id>/mate)` or `[Mate: Mission](clawban://mission/<mission id>)`.
enum CaptainMentions {
    struct Match: Identifiable, Equatable {
        enum Kind { case captain, mate }
        var kind: Kind
        var board: Board
        var mission: Mission?
        var id: String { kind == .captain ? "captain-\(board.id)" : "mate-\(mission?.id.uuidString ?? "")" }
        var reference: String {
            if let mission { return CaptainMentions.reference(mateOf: mission) }
            return CaptainMentions.reference(captainOf: board)
        }
        /// What the picker shows: the handle typed to find it.
        var handle: String {
            if let mission { return "mate-of-" + CaptainMentions.slug(mission.title) }
            return "captain-of-" + CaptainMentions.slug(board.name)
        }
        static func == (a: Match, b: Match) -> Bool { a.id == b.id }
    }

    /// `Payments API` → `payments-api`.
    static func slug(_ name: String) -> String {
        let words = name.lowercased().split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init)
        return words.joined(separator: "-")
    }

    private static func norm(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }

    /// Captains of boards (other than `excluding`) that have one, and mates of their open missions that have one, matching
    /// `query`: the handle (`captain-of-pay…`, `mate-of-…`), or the board's or mission's name. An empty query lists nothing,
    /// like the board rows, so these don't crowd out cards.
    static func search(_ boards: [Board], query: String, excluding: UUID? = nil, limit: Int = 3) -> [Match] {
        let q = norm(query)
        guard !q.isEmpty else { return [] }
        let words = query.lowercased().split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init)
        func score(handle: String, name: String) -> Int? {
            let h = norm(handle), n = norm(name)
            if h.hasPrefix(q) { return 1 }
            if n.hasPrefix(q) { return 2 }
            if !words.isEmpty, words.allSatisfy({ n.contains($0) }) { return 3 }
            return nil
        }
        var captains: [(Int, Match)] = []
        var mates: [(Int, Match)] = []
        for b in boards where b.id != excluding {
            if b.mate != nil {
                let m = Match(kind: .captain, board: b)
                if let s = score(handle: m.handle, name: b.name) { captains.append((s, m)) }
            }
            for mission in b.allMissions where mission.isOpen && mission.mate != nil {
                let m = Match(kind: .mate, board: b, mission: mission)
                if let s = score(handle: m.handle, name: mission.title) { mates.append((s, m)) }
            }
        }
        let sort = { (a: (Int, Match), b: (Int, Match)) in a.0 < b.0 }
        return (captains.sorted(by: sort).prefix(limit) + mates.sorted(by: sort).prefix(limit)).map(\.1)
    }

    private static func label(_ kind: String, _ name: String) -> String {
        let one = MateNotifications.oneLine(name, limit: 60)
        return (kind + ": " + one).replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")")
    }

    static func reference(captainOf board: Board) -> String {
        "[\(label("Captain", board.name))](\(DeepLink.mate(board.id).string))"
    }

    static func reference(mateOf mission: Mission) -> String {
        "[\(label("Mate", mission.title))](\(DeepLink.mission(mission.id).string))"
    }
}
