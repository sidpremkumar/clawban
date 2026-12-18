import AppKit
import Foundation

/// One piece of a PR description or comment: markdown text, or a picture shown at full width.
enum PRBodyBlock: Identifiable, Hashable {
    case text(Int, String)
    case image(Int, url: String, alt: String)

    var id: Int {
        switch self {
        case .text(let i, _), .image(let i, _, _): return i
        }
    }
}

/// Turns GitHub-flavoured markdown (with its HTML and pictures) into blocks the markdown view can show.
enum PRBody {
    /// `markdown` as text and image blocks. `html` is GitHub's rendering of the same text: its picture addresses are
    /// signed, which is what lets a private repo's `user-attachments` pictures load without a login.
    static func blocks(markdown: String, html: String = "") -> [PRBodyBlock] {
        var text = stripComments(markdown)
        text = unwrapLinkedImages(text)
        let signed = signedImages(html)

        let pattern = #"!\[([^\]]*)\]\(\s*<?([^)\s>]+)>?[^)]*\)|<img\b[^>]*>"#
        guard let re = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else {
            return [.text(0, cleanHTML(text))]
        }
        let ns = text as NSString
        let matches = re.matches(in: text, range: NSRange(location: 0, length: ns.length))
        // Picture addresses of the markdown, in order, so they line up with the picture addresses of the HTML.
        var found: [(range: NSRange, url: String, alt: String)] = []
        for m in matches {
            if m.range(at: 2).location != NSNotFound {
                found.append((m.range, ns.substring(with: m.range(at: 2)), ns.substring(with: m.range(at: 1))))
            } else {
                let tag = ns.substring(with: m.range)
                if let src = attribute("src", in: tag) { found.append((m.range, src, attribute("alt", in: tag) ?? "")) }
            }
        }
        let mapped = signed.count == found.count

        var out: [PRBodyBlock] = []
        var cursor = 0
        func addText(_ s: String) {
            let cleaned = cleanHTML(s).trimmingCharacters(in: .whitespacesAndNewlines)
            if !cleaned.isEmpty { out.append(.text(out.count, cleaned)) }
        }
        for (i, f) in found.enumerated() {
            addText(ns.substring(with: NSRange(location: cursor, length: f.range.location - cursor)))
            let url = mapped ? signed[i] : f.url
            if url.hasPrefix("http") { out.append(.image(out.count, url: url, alt: f.alt)) }
            cursor = f.range.location + f.range.length
        }
        addText(ns.substring(from: cursor))
        return out
    }

    /// `<!-- … -->` (PR templates are full of them).
    static func stripComments(_ s: String) -> String {
        s.replacingOccurrences(of: "<!--[\\s\\S]*?-->", with: "", options: .regularExpression)
    }

    /// `[![alt](img)](link)` (a badge or a clickable picture) as just the picture.
    static func unwrapLinkedImages(_ s: String) -> String {
        s.replacingOccurrences(of: #"\[(!\[[^\]]*\]\([^)]*\))\]\([^)]*\)"#, with: "$1", options: .regularExpression)
    }

    /// Picture addresses in GitHub's HTML, in order; emoji pictures are not pictures.
    static func signedImages(_ html: String) -> [String] {
        guard let re = try? NSRegularExpression(pattern: #"<img\b[^>]*>"#, options: [.caseInsensitive]) else { return [] }
        let ns = html as NSString
        return re.matches(in: html, range: NSRange(location: 0, length: ns.length)).compactMap { m in
            let tag = ns.substring(with: m.range)
            if tag.contains("class=\"emoji") { return nil }
            return attribute("src", in: tag).map(decodeEntities)
        }
    }

    static func attribute(_ name: String, in tag: String) -> String? {
        guard let re = try? NSRegularExpression(pattern: "\\b\(name)\\s*=\\s*[\"']([^\"']*)[\"']", options: [.caseInsensitive]),
              let m = re.firstMatch(in: tag, range: NSRange(location: 0, length: (tag as NSString).length)) else { return nil }
        return (tag as NSString).substring(with: m.range(at: 1))
    }

    static func decodeEntities(_ s: String) -> String {
        s.replacingOccurrences(of: "&amp;", with: "&").replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">").replacingOccurrences(of: "&quot;", with: "\"")
            .replacingOccurrences(of: "&#39;", with: "'")
    }

    /// The HTML left in markdown text (`<details>`, `<br>`, `<p>`…) as plain markdown.
    static func cleanHTML(_ s: String) -> String {
        var t = s
        t = t.replacingOccurrences(of: #"<br\s*/?>"#, with: "\n", options: [.regularExpression, .caseInsensitive])
        t = t.replacingOccurrences(of: #"<summary[^>]*>([\s\S]*?)</summary>"#, with: "**$1**\n", options: [.regularExpression, .caseInsensitive])
        t = t.replacingOccurrences(of: #"<h([1-6])[^>]*>([\s\S]*?)</h\1>"#, with: "**$2**\n", options: [.regularExpression, .caseInsensitive])
        t = t.replacingOccurrences(of: #"</?(details|p|div|span|picture|source|center|kbd|sub|sup|table|thead|tbody|tr|td|th)[^>]*>"#, with: "",
                                   options: [.regularExpression, .caseInsensitive])
        return t
    }
}

/// Pictures and avatars from the web, kept in memory (a PR's pictures are read again on every scroll).
@MainActor
final class PRImageCache {
    static let shared = PRImageCache()
    private let cache = NSCache<NSString, NSImage>()
    private var inFlight: [String: Task<NSImage?, Never>] = [:]

    func cached(_ url: String) -> NSImage? { cache.object(forKey: url as NSString) }

    func load(_ url: String) async -> NSImage? {
        if let hit = cached(url) { return hit }
        if let task = inFlight[url] { return await task.value }
        guard let u = URL(string: url) else { return nil }
        let task = Task<NSImage?, Never> {
            var request = URLRequest(url: u)
            request.timeoutInterval = 30
            guard let (data, response) = try? await URLSession.shared.data(for: request),
                  (response as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            return NSImage(data: data)
        }
        inFlight[url] = task
        let image = await task.value
        inFlight[url] = nil
        if let image { cache.setObject(image, forKey: url as NSString) }
        return image
    }
}
