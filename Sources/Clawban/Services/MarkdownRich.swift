import Foundation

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
            if !paragraph.isEmpty { blocks.append(.paragraph(paragraph.joined(separator: "\n"))) }
            paragraph = []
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
}
