import CoreGraphics
import Foundation

/// A GitHub-style pipe table. Every row has exactly `header.count` cells.
struct MarkdownTable: Equatable {
    enum Alignment: Equatable { case leading, center, trailing }

    var header: [String]
    var alignments: [Alignment]
    var rows: [[String]]

    /// Column widths that fit `available`: columns narrower than their fair share keep their natural width,
    /// the rest split what's left evenly. O(Cols log Cols) single sweep instead of O(Cols^2).
    static func columnWidths(ideal: [CGFloat], available: CGFloat, floor: CGFloat) -> [CGFloat] {
        guard ideal.reduce(0, +) > available else { return ideal }
        var widths = ideal
        let sortedIndices = ideal.indices.sorted { ideal[$0] < ideal[$1] }
        var remaining = available
        var left = sortedIndices.count
        var i = 0
        while i < sortedIndices.count {
            let share = remaining / CGFloat(left)
            let k = sortedIndices[i]
            if ideal[k] <= share {
                widths[k] = ideal[k]
                remaining -= ideal[k]
                left -= 1
                i += 1
            } else {
                for j in i..<sortedIndices.count {
                    let idx = sortedIndices[j]
                    widths[idx] = max(share, min(ideal[idx], floor))
                }
                break
            }
        }
        return widths
    }
}

/// A message split into runs of (inline) markdown text and tables.
enum MarkdownBlock: Equatable {
    case text(String)
    case table(MarkdownTable)
}

enum MarkdownBlocks {
    /// Pulls GFM tables out of `text`. A table needs its separator row, so a header that's still streaming
    /// stays text. Text without a table comes back untouched; fenced code is never parsed.
    static func parse(_ text: String) -> [MarkdownBlock] {
        guard text.contains("|") else { return [.text(text)] }
        let lines = text.components(separatedBy: "\n")
        var blocks: [MarkdownBlock] = []
        var pending: [String] = []
        var inFence = false
        var i = 0

        func flush() {
            // Blank lines around a table are the block spacing's job.
            var start = 0
            while start < pending.count && isBlank(pending[start]) { start += 1 }
            var end = pending.count
            while end > start && isBlank(pending[end - 1]) { end -= 1 }
            if start < end { blocks.append(.text(pending[start..<end].joined(separator: "\n"))) }
            pending.removeAll(keepingCapacity: true)
        }

        while i < lines.count {
            let line = lines[i]
            if isFence(line) { inFence.toggle() }
            if !inFence, i + 1 < lines.count, let header = cells(line),
               let alignments = separator(lines[i + 1]), alignments.count == header.count {
                var rows: [[String]] = []
                var j = i + 2
                // Unlike GFM, a line without a pipe ends the table rather than becoming a row.
                while j < lines.count, !isBlank(lines[j]), !isFence(lines[j]), let row = cells(lines[j]) {
                    rows.append(fit(row, header.count))
                    j += 1
                }
                flush()
                blocks.append(.table(MarkdownTable(header: header, alignments: alignments, rows: rows)))
                i = j
                continue
            }
            pending.append(line)
            i += 1
        }
        guard !blocks.isEmpty else { return [.text(text)] }
        flush()
        return blocks
    }

    /// The cells of a pipe row, or nil if it has no unescaped pipe. Outer pipes are optional; `\|` is a literal pipe.
    static func cells(_ line: String) -> [String]? {
        guard line.contains("|") else { return nil }
        let s = line.trimmingCharacters(in: .whitespacesAndNewlines)
        let chars = Array(s)
        var out: [String] = []
        var cur = ""
        var sawPipe = false
        var k = 0
        while k < chars.count {
            let c = chars[k]
            if c == "\\", k + 1 < chars.count, chars[k + 1] == "|" {
                cur.append("|")
                k += 2
                continue
            }
            if c == "|" {
                out.append(cur)
                cur = ""
                sawPipe = true
            } else {
                cur.append(c)
            }
            k += 1
        }
        out.append(cur)
        guard sawPipe else { return nil }
        if s.hasPrefix("|") { out.removeFirst() }
        if s.hasSuffix("|") && !s.hasSuffix("\\|"), !out.isEmpty { out.removeLast() }
        guard !out.isEmpty else { return nil }
        return out.map { $0.trimmingCharacters(in: .whitespaces) }
    }

    /// The column alignments of a separator row like `|---|:--:|--:|`, or nil if it isn't one.
    static func separator(_ line: String) -> [MarkdownTable.Alignment]? {
        guard let cells = cells(line) else { return nil }
        var out: [MarkdownTable.Alignment] = []
        for c in cells {
            let left = c.hasPrefix(":"), right = c.hasSuffix(":")
            let dashes = c.dropFirst(left ? 1 : 0).dropLast(right && c.count > 1 ? 1 : 0)
            guard !dashes.isEmpty, dashes.allSatisfy({ $0 == "-" }) else { return nil }
            out.append(left && right ? .center : right ? .trailing : .leading)
        }
        return out
    }

    private static func fit(_ row: [String], _ n: Int) -> [String] {
        row.count >= n ? Array(row.prefix(n)) : row + Array(repeating: "", count: n - row.count)
    }

    private static func isBlank(_ line: String) -> Bool {
        line.allSatisfy(\.isWhitespace)
    }

    private static func isFence(_ line: String) -> Bool {
        let t = line.trimmingCharacters(in: .whitespaces)
        return t.hasPrefix("```") || t.hasPrefix("~~~")
    }
}
