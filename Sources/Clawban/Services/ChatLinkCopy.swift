import AppKit
import Foundation

/// The links a chat message holds, so a right-click can offer to copy them. SwiftUI's selectable `Text` has no hook
/// for the link under the pointer, so the message's menu lists each distinct link instead.
enum ChatLinkCopy {
    struct Link: Equatable, Hashable {
        var label: String
        var url: URL
    }

    /// Every distinct link in `blocks`' text (markdown links and bare URLs), in reading order, code blocks excluded.
    static func links(in blocks: [RichBlock]) -> [Link] {
        links(inInline: blocks.flatMap(inlineTexts))
    }

    /// Same, for a table's cells.
    static func links(in table: MarkdownTable) -> [Link] {
        links(inInline: table.header + table.rows.flatMap { $0 })
    }

    static func links(inInline texts: [String]) -> [Link] {
        var seen = Set<URL>()
        var out: [Link] = []
        func add(_ label: String, _ url: URL) {
            guard seen.insert(url).inserted else { return }
            out.append(Link(label: label, url: url))
        }
        for text in texts {
            var covered = Set<URL>()
            let rendered = InlineMarkdown.render(text)
            for run in rendered.runs {
                guard let url = run.link else { continue }
                covered.insert(url)
                let label = String(rendered.characters[run.range])
                add(label.isEmpty ? url.absoluteString : label, url)
            }
            for url in bareURLs(in: text) where !covered.contains(url) {
                add(url.absoluteString, url)
            }
        }
        return out
    }

    /// `http(s)` URLs written out in plain text (a markdown link's own target is found by the caller).
    static func bareURLs(in text: String) -> [URL] {
        guard text.contains("http"),
              let detector = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue) else { return [] }
        let ns = text as NSString
        return detector.matches(in: text, range: NSRange(location: 0, length: ns.length)).compactMap { match in
            guard let url = match.url, ["http", "https"].contains(url.scheme?.lowercased()) else { return nil }
            return url
        }
    }

    private static func inlineTexts(_ block: RichBlock) -> [String] {
        switch block {
        case .heading(_, let s), .paragraph(let s), .quote(let s): return [s]
        case .list(let items): return items.map(\.text)
        case .image, .video, .code, .rule: return []
        }
    }

    /// A short menu title for `link`.
    static func title(for link: Link, among count: Int) -> String {
        if count == 1 { return "Copy Link" }
        let name = link.label.count > 40 ? String(link.label.prefix(39)) + "…" : link.label
        return "Copy Link: \(name)"
    }

    @MainActor
    static func copy(_ string: String) {
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(string, forType: .string)
    }
}
