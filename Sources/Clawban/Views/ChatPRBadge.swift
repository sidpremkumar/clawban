import SwiftUI

/// Where a chat message gets a PR's state from: the cached GitHub details, and a way to ask for PRs it doesn't have yet
/// (a PR the chat names that no card holds).
struct ChatPRSource {
    var state: (String) -> PRState?
    var request: ([String]) -> Void
}

extension EnvironmentValues {
    /// Set on the mate chat transcript so PR links in messages can show their state, as T3 and Claude do.
    @Entry var chatPRSource: ChatPRSource? = nil
}

/// The state label that follows a PR link in chat: "Open", "Draft", "Merged" or "Closed".
enum ChatPRBadge {
    private static let pullURL = try! NSRegularExpression(pattern: #"https://github\.com/[^\s<>()\[\]]+/pull/\d+"#)

    /// The distinct PR URLs a message mentions, in order.
    static func urls(in markdown: String) -> [String] {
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

    /// Adds the state label after each PR link in `out` whose state is known.
    @MainActor static func annotate(_ out: inout AttributedString, _ source: ChatPRSource, size: CGFloat) {
        var found: [(AttributedString.Index, PRState)] = []
        for run in out.runs {
            guard let link = run.link, PROpener.parse(link.absoluteString) != nil,
                  let state = source.state(link.absoluteString) else { continue }
            found.append((run.range.upperBound, state))
        }
        for (at, state) in found.reversed() {
            let (text, color) = label(state)
            var piece = AttributedString("  " + text)
            piece.swiftUI.font = .system(size: size * 0.8, weight: .semibold)
            piece.swiftUI.foregroundColor = color
            out.insert(piece, at: at)
        }
    }

    @MainActor private static func label(_ state: PRState) -> (String, Color) {
        switch state {
        case .open: ("Open", Theme.green)
        case .draft: ("Draft", Theme.textDim)
        case .merged: ("Merged", Theme.purple)
        case .closed: ("Closed", Theme.red)
        case .unknown: ("", Theme.textDim)
        }
    }
}
