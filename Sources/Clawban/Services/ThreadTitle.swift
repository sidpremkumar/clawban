import Foundation

/// T3 thread titles Clawban starts are marked `[🦞 <board name>] …` so they stand out in T3 Code.
/// Card titles never carry the mark: compare and copy thread titles through `stripped`.
enum ThreadTitle {
    static let marker = "🦞"

    /// The board name as it goes in the mark: brackets become parentheses and whitespace runs one space, so
    /// `stripped` can always find the end of the mark whatever the board is called.
    static func safeBoardName(_ name: String) -> String {
        let cleaned = name.replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")")
            .components(separatedBy: .whitespacesAndNewlines).filter { !$0.isEmpty }.joined(separator: " ")
        return cleaned.isEmpty ? "Clawban" : cleaned
    }

    static func prefix(board: String) -> String { "[\(marker) \(safeBoardName(board))] " }

    /// `title` with the board's mark, replacing any mark it already has.
    static func prefixed(_ title: String, board: String) -> String {
        prefix(board: board) + stripped(title)
    }

    /// `title` without any leading `[🦞 …]` marks or Markdown heading `#`s (prompts start with `# <title>`, and
    /// T3 names a CLI thread from the prompt's first line), trimmed.
    static func stripped(_ title: String) -> String {
        var t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let head = "[\(marker)"
        while t.hasPrefix(head), let close = t.firstIndex(of: "]") {
            t = String(t[t.index(after: close)...]).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        let hashes = t.prefix { $0 == "#" }
        if !hashes.isEmpty, t.dropFirst(hashes.count).first?.isWhitespace == true {
            t = String(t.dropFirst(hashes.count)).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return t
    }

    static func isPrefixed(_ title: String) -> Bool {
        title.trimmingCharacters(in: .whitespacesAndNewlines).hasPrefix("[\(marker)")
    }
}
