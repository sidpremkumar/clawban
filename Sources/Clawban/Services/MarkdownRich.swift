import Foundation
import UniformTypeIdentifiers

/// An image embedded in a chat message (local file path or remote HTTP(S) URL).
struct RichImage: Equatable, Hashable {
    enum Source: Equatable, Hashable {
        case local(URL)
        case remote(URL)
    }

    var alt: String
    var source: Source
}

/// A video embedded in a chat message (local file path or remote HTTP(S) URL), played inline.
struct RichVideo: Equatable, Hashable {
    enum Source: Equatable, Hashable {
        case local(URL)
        case remote(URL)

        var url: URL {
            switch self {
            case .local(let url), .remote(let url): url
            }
        }
    }

    var alt: String
    var source: Source
}

/// One piece of text split around embedded images and videos (used for paragraphs, list items, quotes and table cells).
enum RichInlinePiece: Equatable {
    case text(String)
    case image(RichImage)
    case video(RichVideo)
}

/// One item of a bullet or numbered list. `level` is the nesting depth (0 = outermost).
struct RichListItem: Equatable {
    enum Marker: Equatable {
        case bullet
        case number(Int)
    }

    var level: Int
    var marker: Marker
    var text: String
}

/// A block-level piece of a markdown message (tables are handled earlier by `MarkdownBlocks`).
/// Text payloads are still inline markdown.
enum RichBlock: Equatable {
    case heading(level: Int, text: String)
    case paragraph(String)
    case image(RichImage)
    case video(RichVideo)
    case list([RichListItem])
    case code(language: String?, code: String)
    case quote(String)
    case rule
}

/// A small, forgiving block parser for chat messages: headings, paragraphs, (nested) lists, fenced code,
/// quotes and rules. It works line by line, so partial text that's still streaming parses to something
/// sensible (an unclosed fence is a code block), and it never fails.
enum RichMarkdown {
    static func parse(_ text: String) -> [RichBlock] {
        let lines = text.components(separatedBy: "\n").map { $0.hasSuffix("\r") ? String($0.dropLast()) : $0 }
        var blocks: [RichBlock] = []
        var paragraph: [String] = []
        var items: [RichListItem] = []
        var indents: [Int] = []          // indent columns of the open list levels
        var pendingBlankInList = false
        var i = 0

        func flushParagraph() {
            guard !paragraph.isEmpty else { return }
            let joined = paragraph.joined(separator: "\n")
            paragraph = []
            for piece in splitMedia(in: joined) {
                switch piece {
                case .text(let s): blocks.append(.paragraph(s))
                case .image(let img): blocks.append(.image(img))
                case .video(let video): blocks.append(.video(video))
                }
            }
        }
        func flushList() {
            if !items.isEmpty { blocks.append(.list(items)) }
            items = []
            indents = []
            pendingBlankInList = false
        }

        while i < lines.count {
            let line = lines[i]

            if isBlank(line) {
                flushParagraph()
                if !items.isEmpty { pendingBlankInList = true }
                i += 1
                continue
            }

            if let fence = fenceOpen(line) {
                flushParagraph(); flushList()
                var body: [String] = []
                var j = i + 1
                while j < lines.count {
                    if isFenceClose(lines[j], char: fence.char, count: fence.count) { break }
                    body.append(stripIndent(lines[j], upTo: fence.indent))
                    j += 1
                }
                blocks.append(.code(language: fence.language, code: body.joined(separator: "\n")))
                i = j + 1   // past the closing fence (or the end when it's still streaming)
                continue
            }

            if isRule(line) {
                flushParagraph(); flushList()
                blocks.append(.rule)
                i += 1
                continue
            }

            if let h = heading(line) {
                flushParagraph(); flushList()
                blocks.append(.heading(level: h.level, text: h.text))
                i += 1
                continue
            }

            if let q = quoteLine(line) {
                flushParagraph(); flushList()
                var quoted = [q]
                var j = i + 1
                while j < lines.count, let next = quoteLine(lines[j]) {
                    quoted.append(next)
                    j += 1
                }
                while let last = quoted.last, isBlank(last) { quoted.removeLast() }
                blocks.append(.quote(quoted.map(trimmed).joined(separator: "\n")))
                i = j
                continue
            }

            if let item = listItem(line) {
                flushParagraph()
                let level = nest(item.indent, &indents)
                items.append(RichListItem(level: level, marker: item.marker, text: item.text))
                pendingBlankInList = false
                i += 1
                continue
            }

            // A plain line: continuation of the last list item (lazily, or indented after a blank line),
            // otherwise part of a paragraph.
            if !items.isEmpty {
                if !pendingBlankInList || indentWidth(line) >= 2 {
                    let sep = pendingBlankInList ? "\n\n" : "\n"
                    let last = items.count - 1
                    let part = trimmed(line)
                    if items[last].text.isEmpty {
                        items[last].text = part
                    } else {
                        items[last].text.append(sep)
                        items[last].text.append(part)
                    }
                    pendingBlankInList = false
                    i += 1
                    continue
                }
                flushList()
            }
            paragraph.append(trimmed(line))
            i += 1
        }
        flushParagraph()
        flushList()
        return blocks
    }

    // MARK: Lines

    private static func isBlank(_ line: String) -> Bool { line.allSatisfy(\.isWhitespace) }

    private static func trimmed(_ line: String) -> String { line.trimmingCharacters(in: .whitespaces) }

    /// Leading whitespace width; a tab counts as 4 columns.
    static func indentWidth(_ line: String) -> Int {
        var w = 0
        for c in line {
            if c == " " { w += 1 } else if c == "\t" { w += 4 } else { break }
        }
        return w
    }

    private static func stripIndent(_ line: String, upTo n: Int) -> String {
        var s = Substring(line)
        var left = n
        while left > 0, let c = s.first, c == " " || c == "\t" {
            left -= c == "\t" ? 4 : 1
            s = s.dropFirst()
        }
        return String(s)
    }

    private static func fenceOpen(_ line: String) -> (char: Character, count: Int, language: String?, indent: Int)? {
        let t = trimmed(line)
        guard let c = t.first, c == "`" || c == "~" else { return nil }
        let run = t.prefix { $0 == c }.count
        guard run >= 3 else { return nil }
        let info = t.dropFirst(run).trimmingCharacters(in: .whitespaces)
        if c == "`", info.contains("`") { return nil }   // ```inline``` on one line isn't a fence
        let lang = info.split(separator: " ").first.map(String.init)
        return (c, run, (lang?.isEmpty ?? true) ? nil : lang, indentWidth(line))
    }

    private static func isFenceClose(_ line: String, char: Character, count: Int) -> Bool {
        let t = trimmed(line)
        let run = t.prefix { $0 == char }.count
        return run >= count && run == t.count
    }

    /// `---`, `***`, `___` (3 or more, spaces allowed between). Zero allocations.
    private static func isRule(_ line: String) -> Bool {
        guard indentWidth(line) < 4 else { return false }
        var marker: Character?
        var count = 0
        for ch in line where !ch.isWhitespace {
            if let m = marker {
                guard ch == m else { return false }
            } else {
                guard ch == "-" || ch == "*" || ch == "_" else { return false }
                marker = ch
            }
            count += 1
        }
        return count >= 3
    }

    private static func heading(_ line: String) -> (level: Int, text: String)? {
        guard indentWidth(line) < 4 else { return nil }
        let t = trimmed(line)
        let hashes = t.prefix { $0 == "#" }.count
        guard (1...6).contains(hashes) else { return nil }
        let rest = t.dropFirst(hashes)
        guard rest.isEmpty || rest.first == " " || rest.first == "\t" else { return nil }
        var text = rest.trimmingCharacters(in: .whitespaces)
        // Optional closing hashes: `## Title ##` (no regex).
        if text.hasSuffix("#") {
            var end = text.endIndex
            while end > text.startIndex, text[text.index(before: end)] == "#" {
                end = text.index(before: end)
            }
            if end == text.startIndex {
                text = ""
            } else if text[text.index(before: end)].isWhitespace {
                while end > text.startIndex, text[text.index(before: end)].isWhitespace {
                    end = text.index(before: end)
                }
                text = String(text[..<end])
            }
        }
        return (hashes, text)
    }

    /// The text of a `>` line (one optional space after the marker dropped), or nil.
    private static func quoteLine(_ line: String) -> String? {
        let t = line.drop { $0 == " " || $0 == "\t" }
        guard t.first == ">" else { return nil }
        var rest = t.dropFirst()
        if rest.first == " " { rest = rest.dropFirst() }
        return String(rest)
    }

    private static func listItem(_ line: String) -> (indent: Int, marker: RichListItem.Marker, text: String)? {
        let indent = indentWidth(line)
        let t = line.drop { $0 == " " || $0 == "\t" }
        guard let first = t.first else { return nil }
        if first == "-" || first == "*" || first == "+" {
            let rest = t.dropFirst()
            guard let sp = rest.first, sp == " " || sp == "\t" else { return nil }
            return (indent, .bullet, rest.trimmingCharacters(in: .whitespaces))
        }
        let digits = t.prefix { $0.isASCII && $0.isNumber }
        guard (1...9).contains(digits.count) else { return nil }
        let after = t.dropFirst(digits.count)
        guard let delim = after.first, delim == "." || delim == ")" else { return nil }
        let rest = after.dropFirst()
        guard let sp = rest.first, sp == " " || sp == "\t" else { return nil }
        return (indent, .number(Int(digits) ?? 1), rest.trimmingCharacters(in: .whitespaces))
    }

    /// The nesting level for an item at `indent`, given the indents of the open levels. Two or more
    /// columns past the current level opens a new one; less returns to the closest enclosing level.
    private static func nest(_ indent: Int, _ indents: inout [Int]) -> Int {
        while let last = indents.last, indent < last - 1, indents.count > 1 { indents.removeLast() }
        if let last = indents.last {
            if indent >= last + 2 { indents.append(indent) }
        } else {
            indents.append(indent)
        }
        return min(indents.count - 1, 8)
    }

    // MARK: Images

    /// Videos Clawban can show inline from a remote URL; local files also take any other `.movie` type.
    static let videoExtensions: Set<String> = ["mp4", "m4v", "mov", "webm", "mkv", "avi"]

    private static let nonImageMediaExtensions: Set<String> = videoExtensions.union([
        "mp3", "wav", "m4a", "ogg", "flac", "aac",
        "pdf",
    ])

    /// Cheap pre-check so text without image or video syntax skips scanning completely.
    static func mayContainMedia(_ text: String) -> Bool {
        if text.contains("![") { return true }
        if text.range(of: "<img", options: .caseInsensitive) != nil
            || text.range(of: "<video", options: .caseInsensitive) != nil { return true }
        // A plain link to a video file: `[clip](/tmp/clip.mp4)`.
        guard text.contains("](") else { return false }
        return videoExtensions.contains { text.range(of: "." + $0, options: .caseInsensitive) != nil }
    }

    /// Splits `text` around embedded markdown images and videos (`![alt](dest)`, linked images `[![alt](dest)](link)`,
    /// HTML `<img ...>` and `<video ...>` tags), skipping inline backtick code spans and escaped `\![` markers.
    /// A plain link to a video file (`[clip](/tmp/clip.mp4)`) stays in the text and gets its player after it.
    /// Other destinations (audio, relative paths, `t3-context://`, templates) stay in text untouched.
    static func splitMedia(in text: String) -> [RichInlinePiece] {
        guard mayContainMedia(text) else { return [.text(text)] }

        var pieces: [RichInlinePiece] = []
        var linkedVideos: [RichVideo] = []     // videos the text only links to: shown after it
        var textStart = text.startIndex
        var foundMedia = false
        var i = text.startIndex

        func flushText(upTo end: String.Index) {
            let chunk = text[textStart..<end].trimmingCharacters(in: .whitespacesAndNewlines)
            if !chunk.isEmpty { pieces.append(.text(chunk)) }
        }

        while i < text.endIndex {
            let c = text[i]
            if c == "`" {
                i = advancePastCodeSpan(in: text, from: i)
                continue
            }
            if c == "\\" {
                let next = text.index(after: i)
                i = next < text.endIndex ? text.index(after: next) : next
                continue
            }
            if c == "[", let linked = parseLinkedImage(in: text, from: i) {
                flushText(upTo: i)
                pieces.append(.image(linked.image))
                foundMedia = true
                i = linked.end
                textStart = i
                continue
            }
            if c == "[", let link = parseVideoLink(in: text, from: i) {
                if !linkedVideos.contains(where: { $0.source == link.video.source }) { linkedVideos.append(link.video) }
                i = link.end            // the link text stays where it is
                continue
            }
            if c == "!", let parsed = parseMarkdownImage(in: text, from: i) {
                flushText(upTo: i)
                pieces.append(parsed.piece)
                foundMedia = true
                i = parsed.end
                textStart = i
                continue
            }
            if c == "<", let html = parseHTMLMedia(in: text, from: i) {
                flushText(upTo: i)
                pieces.append(html.piece)
                foundMedia = true
                i = html.end
                textStart = i
                continue
            }
            i = text.index(after: i)
        }

        guard foundMedia || !linkedVideos.isEmpty else { return [.text(text)] }
        flushText(upTo: text.endIndex)
        for video in linkedVideos {
            // A video the text embeds (`![](…)`) already has its player.
            let embedded = pieces.contains { if case .video(let v) = $0 { v.source == video.source } else { false } }
            if !embedded { pieces.append(.video(video)) }
        }
        return pieces
    }

    /// The destination of a markdown link or image: `raw` without its `<…>` wrapper or optional title.
    private static func destination(from raw: String) -> String? {
        let trimmed = raw.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else { return nil }

        let dest: String
        if trimmed.hasPrefix("<") {
            guard let close = trimmed.firstIndex(of: ">") else { return nil }
            let afterOpen = trimmed.index(after: trimmed.startIndex)
            dest = String(trimmed[afterOpen..<close]).trimmingCharacters(in: .whitespaces)
            let tail = trimmed[trimmed.index(after: close)...].trimmingCharacters(in: .whitespaces)
            if !tail.isEmpty, !isQuotedTitle(tail) { return nil }
        } else {
            dest = stripOptionalTitle(trimmed)
        }
        return dest.isEmpty ? nil : dest
    }

    /// An `http(s)` destination as a URL (no whitespace, with a host).
    private static func webURL(_ dest: String) -> URL? {
        let lower = dest.lowercased()
        guard lower.hasPrefix("https://") || lower.hasPrefix("http://"),
              !dest.contains(where: \.isWhitespace),
              let url = URL(string: dest),
              let host = url.host, !host.isEmpty else { return nil }
        return url
    }

    /// A `file://`, absolute or `~/` destination as a file URL when `accepts` likes the file.
    private static func fileURL(_ dest: String, accepts: (URL) -> Bool) -> URL? {
        let lower = dest.lowercased()
        if lower.hasPrefix("file://") {
            let url: URL?
            if let direct = URL(string: dest), direct.isFileURL {
                url = direct
            } else {
                let encoded = dest.addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed)
                url = encoded.flatMap(URL.init(string:)).flatMap { $0.isFileURL ? $0 : nil }
            }
            guard let url, accepts(url) else { return nil }
            return url
        }

        if dest.hasPrefix("/") || dest.hasPrefix("~/") {
            let expanded = dest.hasPrefix("~/") ? (dest as NSString).expandingTildeInPath : dest
            var url = URL(fileURLWithPath: expanded)
            if !FileManager.default.fileExists(atPath: url.path),
               expanded.contains("%"),
               let decoded = expanded.removingPercentEncoding,
               decoded != expanded {
                let decodedURL = URL(fileURLWithPath: decoded)
                if FileManager.default.fileExists(atPath: decodedURL.path) || accepts(decodedURL) {
                    url = decodedURL
                }
            }
            guard accepts(url) else { return nil }
            return url
        }

        return nil
    }

    /// Resolves a raw image destination string (local absolute/`~`/`file://` image path or `http(s)` URL) to a `RichImage.Source`.
    static func imageSource(from raw: String) -> RichImage.Source? {
        guard let dest = destination(from: raw) else { return nil }
        if let url = webURL(dest) {
            let ext = url.pathExtension.lowercased()
            if !ext.isEmpty, nonImageMediaExtensions.contains(ext) { return nil }
            return .remote(url)
        }
        return fileURL(dest, accepts: isSupportedLocalImage).map { .local($0) }
    }

    /// Resolves a raw destination string to a video: a local absolute/`~`/`file://` video file, or an `http(s)` URL
    /// that names one. The file needn't exist: the player says so when it can't open it.
    static func videoSource(from raw: String) -> RichVideo.Source? {
        guard let dest = destination(from: raw) else { return nil }
        if let url = webURL(dest) {
            return videoExtensions.contains(url.pathExtension.lowercased()) ? .remote(url) : nil
        }
        return fileURL(dest, accepts: isSupportedLocalVideo).map { .local($0) }
    }

    static func isSupportedLocalVideo(_ url: URL) -> Bool {
        let ext = url.pathExtension.lowercased()
        if videoExtensions.contains(ext) { return true }
        guard !ext.isEmpty, let type = UTType(filenameExtension: ext) else { return false }
        return type.conforms(to: .movie)
    }

    static func isSupportedLocalImage(_ url: URL) -> Bool {
        let ext = url.pathExtension.lowercased()
        guard !ext.isEmpty, let type = UTType(filenameExtension: ext) else { return false }
        return type.conforms(to: .image)
    }

    private static func advancePastCodeSpan(in text: String, from start: String.Index) -> String.Index {
        var openEnd = start
        var run = 0
        while openEnd < text.endIndex, text[openEnd] == "`" {
            openEnd = text.index(after: openEnd)
            run += 1
        }
        var j = openEnd
        while j < text.endIndex {
            if text[j] == "`" {
                var closeEnd = j
                var closeRun = 0
                while closeEnd < text.endIndex, text[closeEnd] == "`" {
                    closeEnd = text.index(after: closeEnd)
                    closeRun += 1
                }
                if closeRun == run { return closeEnd }
                j = closeEnd
            } else {
                j = text.index(after: j)
            }
        }
        return openEnd
    }

    /// Parses `[![alt](imgDest)](linkDest)` when `imgDest` is a valid image source.
    private static func parseLinkedImage(in text: String, from start: String.Index) -> (image: RichImage, end: String.Index)? {
        let afterOpen = text.index(after: start)
        guard afterOpen < text.endIndex, text[afterOpen] == "!" else { return nil }
        guard let inner = parseMarkdownImage(in: text, from: afterOpen), case .image(let image) = inner.piece else { return nil }
        guard inner.end < text.endIndex, text[inner.end] == "]" else { return nil }
        let afterCloseBracket = text.index(after: inner.end)
        guard afterCloseBracket < text.endIndex, text[afterCloseBracket] == "(" else { return nil }
        guard let closeParen = matchingParen(in: text, from: afterCloseBracket) else { return nil }
        return (image, text.index(after: closeParen))
    }

    /// Parses `![alt](dest)` on a single line when `dest` resolves to a valid image or video source.
    private static func parseMarkdownImage(in text: String, from start: String.Index) -> (piece: RichInlinePiece, end: String.Index)? {
        let openBracket = text.index(after: start)
        guard openBracket < text.endIndex, text[openBracket] == "[" else { return nil }

        // Scan alt text up to matching `]` on the same line.
        var j = text.index(after: openBracket)
        var bracketDepth = 1
        while j < text.endIndex {
            let ch = text[j]
            if ch == "\n" || ch == "\r" { return nil }
            if ch == "\\" {
                let next = text.index(after: j)
                j = next < text.endIndex ? text.index(after: next) : next
                continue
            }
            if ch == "[" { bracketDepth += 1 }
            else if ch == "]" {
                bracketDepth -= 1
                if bracketDepth == 0 { break }
            }
            j = text.index(after: j)
        }
        guard j < text.endIndex, bracketDepth == 0 else { return nil }
        let alt = String(text[text.index(after: openBracket)..<j])

        let openParen = text.index(after: j)
        guard openParen < text.endIndex, text[openParen] == "(" else { return nil }
        guard let closeParen = matchingParen(in: text, from: openParen) else { return nil }
        let rawDest = String(text[text.index(after: openParen)..<closeParen])
        let end = text.index(after: closeParen)
        if let source = imageSource(from: rawDest) { return (.image(RichImage(alt: alt, source: source)), end) }
        if let source = videoSource(from: rawDest) { return (.video(RichVideo(alt: alt, source: source)), end) }
        return nil
    }

    /// Parses `[label](dest)` on a single line when `dest` resolves to a video.
    private static func parseVideoLink(in text: String, from start: String.Index) -> (video: RichVideo, end: String.Index)? {
        var j = text.index(after: start)
        var depth = 1
        while j < text.endIndex {
            let ch = text[j]
            if ch == "\n" || ch == "\r" { return nil }
            if ch == "\\" {
                let next = text.index(after: j)
                j = next < text.endIndex ? text.index(after: next) : next
                continue
            }
            if ch == "[" { depth += 1 }
            else if ch == "]" {
                depth -= 1
                if depth == 0 { break }
            }
            j = text.index(after: j)
        }
        guard j < text.endIndex, depth == 0 else { return nil }
        let label = String(text[text.index(after: start)..<j])
        let openParen = text.index(after: j)
        guard openParen < text.endIndex, text[openParen] == "(",
              let closeParen = matchingParen(in: text, from: openParen),
              let source = videoSource(from: String(text[text.index(after: openParen)..<closeParen])) else { return nil }
        return (RichVideo(alt: label, source: source), text.index(after: closeParen))
    }

    /// Finds the closing `)` for `(` at `openParen` on the same line, respecting `<...>`, quoted titles and balanced `(...)`.
    private static func matchingParen(in text: String, from openParen: String.Index) -> String.Index? {
        var j = text.index(after: openParen)
        var depth = 1
        var seenNonSpace = false
        var prevWasSpace = false
        var inAngle = false
        var quote: Character?
        while j < text.endIndex {
            let ch = text[j]
            if ch == "\n" || ch == "\r" { return nil }
            if ch == "\\" {
                let next = text.index(after: j)
                j = next < text.endIndex ? text.index(after: next) : next
                seenNonSpace = true
                prevWasSpace = false
                continue
            }
            if let q = quote {
                if ch == q { quote = nil }
            } else if inAngle {
                if ch == ">" { inAngle = false }
            } else {
                if !seenNonSpace && ch == "<" {
                    inAngle = true
                } else if prevWasSpace && (ch == "\"" || ch == "'") {
                    quote = ch
                } else if ch == "(" {
                    depth += 1
                } else if ch == ")" {
                    depth -= 1
                    if depth == 0 { return j }
                }
            }
            if ch == " " || ch == "\t" {
                prevWasSpace = true
            } else {
                seenNonSpace = true
                prevWasSpace = false
            }
            j = text.index(after: j)
        }
        return nil
    }

    /// Parses `<img ... src="..." ...>` or `<video ... src="..." ...>` when `src` resolves to an image or a video.
    private static func parseHTMLMedia(in text: String, from start: String.Index) -> (piece: RichInlinePiece, end: String.Index)? {
        let rest = text[start...]
        let isImage = rest.prefix(4).lowercased() == "<img"
        let isVideo = !isImage && rest.prefix(6).lowercased() == "<video"
        guard isImage || isVideo else { return nil }
        let afterTag = text.index(start, offsetBy: isImage ? 4 : 6, limitedBy: text.endIndex) ?? text.endIndex
        guard afterTag < text.endIndex, text[afterTag].isWhitespace || text[afterTag] == "/" || (isVideo && text[afterTag] == ">")
        else { return nil }

        var j = afterTag
        var quote: Character?
        while j < text.endIndex {
            let ch = text[j]
            if let q = quote {
                if ch == q { quote = nil }
            } else if ch == "\"" || ch == "'" {
                quote = ch
            } else if ch == ">" {
                break
            }
            j = text.index(after: j)
        }
        guard j < text.endIndex, text[j] == ">" else { return nil }
        let tag = String(text[start...j])
        guard let src = PRBody.attribute("src", in: tag).map(PRBody.decodeEntities) else { return nil }
        let alt = (PRBody.attribute("alt", in: tag) ?? PRBody.attribute("title", in: tag)).map(PRBody.decodeEntities) ?? ""
        var end = text.index(after: j)
        if isImage {
            guard let source = imageSource(from: src) else { return nil }
            return (.image(RichImage(alt: alt, source: source)), end)
        }
        guard let source = videoSource(from: src) else { return nil }
        // `<video src="…"></video>`: take the closing tag too.
        if let close = text[end...].range(of: "</video>", options: [.caseInsensitive, .anchored]) { end = close.upperBound }
        return (.video(RichVideo(alt: alt, source: source)), end)
    }

    private static func isQuotedTitle(_ s: String) -> Bool {
        guard s.count >= 2, let first = s.first, let last = s.last else { return false }
        return (first == "\"" && last == "\"") || (first == "'" && last == "'")
    }

    private static func stripOptionalTitle(_ s: String) -> String {
        guard let last = s.last, last == "\"" || last == "'", s.count >= 3 else { return s }
        var idx = s.index(before: s.endIndex)
        while idx > s.startIndex {
            idx = s.index(before: idx)
            if s[idx] == last {
                // Skip escaped quote.
                if idx > s.startIndex, s[s.index(before: idx)] == "\\" { continue }
                if idx > s.startIndex {
                    let prev = s[s.index(before: idx)]
                    if prev == " " || prev == "\t" {
                        return String(s[..<idx]).trimmingCharacters(in: .whitespaces)
                    }
                }
                break
            }
        }
        return s
    }
}
