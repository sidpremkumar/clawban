import SwiftUI

/// Where a chat message gets a PR's state from: the cached GitHub details, and a way to ask for PRs it doesn't have yet
/// (a PR the chat names that no card holds).
struct ChatPRSource: Equatable {
    var identity: ObjectIdentifier? = nil
    var state: (String) -> PRState?
    /// The cached GitHub details, for the card that opens on hover.
    var details: (String) -> PRDetails?
    var request: ([String]) -> Void

    static func == (lhs: ChatPRSource, rhs: ChatPRSource) -> Bool {
        guard let a = lhs.identity, let b = rhs.identity else { return false }
        return a == b
    }
}

extension EnvironmentValues {
    /// Set on the captain chat transcript so PR links in messages can show their state, as T3 and Claude do.
    @Entry var chatPRSource: ChatPRSource? = nil
}

/// The state label that follows a PR link in chat: open, draft, merged or closed icon.
enum ChatPRBadge {
    private static let pullURL = try! NSRegularExpression(pattern: #"https://github\.com/[^\s<>()\[\]]+/pull/\d+"#)

    /// The distinct PR URLs a message mentions, in order.
    static func urls(in markdown: String) -> [String] {
        guard markdown.contains("https://github.com/") else { return [] }
        let ns = markdown as NSString
        var seen = Set<String>()
        return pullURL.matches(in: markdown, range: NSRange(location: 0, length: ns.length)).compactMap { m in
            let url = ns.substring(with: m.range)
            return seen.insert(url).inserted ? url : nil
        }
    }

    /// The state of a PR from its cached details; nil until they're known.
    static func state(_ d: PRDetails?) -> PRState? {
        guard let d else { return nil }
        let state = PRLogic.state(PullRequestRef(number: d.number, url: d.url, state: nil), d)
        return state == .unknown ? nil : state
    }

    /// Longest a PR's title gets as link text in chat; the hover card has the whole title.
    static let labelLimit = 36

    /// The start of `title`, cut at a word when it's longer than `limit`, with an ellipsis.
    static func shortTitle(_ title: String, limit: Int = labelLimit) -> String {
        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard t.count > limit else { return t }
        let head = String(t.prefix(limit))
        let cut = head.lastIndex(of: " ").map { head.distance(from: head.startIndex, to: $0) } ?? 0
        return (cut >= limit / 2 ? String(head.prefix(cut)) : head).trimmingCharacters(in: .whitespaces) + "…"
    }

    /// Whether link text is just a way of naming the PR (`#12`, `repo#12`, the URL), so a title can stand in for it.
    /// Text a person or agent wrote on purpose ("the fix") stays.
    static func isBareReference(_ text: String) -> Bool {
        text.hasPrefix("https://") || text.range(of: #"^[\w./-]*#\d+$"#, options: .regularExpression) != nil
    }

    /// `styled`, with a state icon after each PR link whose state is known.
    @MainActor static func text(_ out: AttributedString, _ source: ChatPRSource, size: CGFloat) -> Text {
        var found: [(range: Range<AttributedString.Index>, url: String, state: PRState)] = []
        for run in out.runs {
            guard let link = run.link, PROpener.parse(link.absoluteString) != nil,
                  let state = source.state(link.absoluteString) else { continue }
            found.append((run.range, link.absoluteString, state))
        }
        guard !found.isEmpty else { return Text(out) }
        var result = Text("")
        var from = out.startIndex
        for (range, url, state) in found {
            let (symbol, color) = icon(state)
            // The link and its icon carry the PR's URL so hovering either finds it (see `prHoverCard`).
            let mark = PRLinkAttribute(url: url)
            var label = AttributedString(out[range])
            let rawBare = isBareReference(String(label.characters))
            // A bare #number says little: show the start of the title, and the card gives the number and all of it.
            if rawBare, let title = source.details(url)?.title, !title.isEmpty,
               let attributes = label.runs.first?.attributes {
                label = AttributedString(shortTitle(title), attributes: attributes)
            }
            let labelText: Text = rawBare && isBareReference(String(label.characters))
                ? Text(label).font(.system(size: size * 0.92, weight: .medium, design: .monospaced).monospacedDigit())
                : Text(label)
            result = result + Text(AttributedString(out[from..<range.lowerBound]))
                + labelText.customAttribute(mark)
                + Text(" ").customAttribute(mark)
                + Text(Image(systemName: symbol)).font(.system(size: size * 0.9, weight: .semibold)).foregroundColor(color)
                    .customAttribute(mark)
            from = range.upperBound
        }
        return result + Text(AttributedString(out[from...]))
    }

    @MainActor private static func icon(_ state: PRState) -> (String, Color) {
        switch state {
        case .open: ("arrow.triangle.pull", Theme.green)
        case .draft: ("arrow.triangle.pull", Theme.textDim)
        case .merged: ("arrow.triangle.merge", Theme.purple)
        case .closed: ("xmark.circle", Theme.redText)
        case .unknown: ("questionmark.circle", Theme.textDim)
        }
    }
}
