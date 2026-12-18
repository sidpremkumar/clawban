import Foundation

/// One row of a file's diff.
struct PRDiffLine: Identifiable, Hashable {
    enum Kind { case context, added, removed, hunk, note }
    var id: Int
    var kind: Kind
    var old: Int?
    var new: Int?
    var text: String

    /// The side and line number a comment on this row attaches to: removed lines are on the left, everything else on
    /// the right. Hunk headers and notes take no comment.
    var anchor: (side: String, line: Int)? {
        switch kind {
        case .removed: return old.map { ("LEFT", $0) }
        case .added, .context: return new.map { ("RIGHT", $0) }
        case .hunk, .note: return nil
        }
    }
}

enum PRDiff {
    /// A GitHub file patch (`@@ -1,4 +1,5 @@` hunks) as rows with old and new line numbers.
    static func parse(_ patch: String) -> [PRDiffLine] {
        var out: [PRDiffLine] = []
        var old = 0, new = 0
        for raw in patch.split(separator: "\n", omittingEmptySubsequences: false) {
            let line = String(raw)
            if line.hasPrefix("@@") {
                if let (o, n) = hunkStart(line) { old = o; new = n }
                out.append(PRDiffLine(id: out.count, kind: .hunk, old: nil, new: nil, text: line))
            } else if line.hasPrefix("+") {
                out.append(PRDiffLine(id: out.count, kind: .added, old: nil, new: new, text: String(line.dropFirst())))
                new += 1
            } else if line.hasPrefix("-") {
                out.append(PRDiffLine(id: out.count, kind: .removed, old: old, new: nil, text: String(line.dropFirst())))
                old += 1
            } else if line.hasPrefix("\\") {
                out.append(PRDiffLine(id: out.count, kind: .note, old: nil, new: nil, text: line))
            } else if out.isEmpty && line.isEmpty {
                continue
            } else {
                out.append(PRDiffLine(id: out.count, kind: .context, old: old, new: new, text: String(line.dropFirst(line.hasPrefix(" ") ? 1 : 0))))
                old += 1
                new += 1
            }
        }
        // A patch ends with a newline, which splits into one empty context row too many.
        if let last = out.last, last.kind == .context, last.text.isEmpty, patch.hasSuffix("\n") { out.removeLast() }
        return out
    }

    /// The first old and new line of `@@ -12,4 +14,6 @@ …`.
    static func hunkStart(_ header: String) -> (Int, Int)? {
        let parts = header.split(separator: " ")
        guard parts.count >= 3, parts[1].hasPrefix("-"), parts[2].hasPrefix("+") else { return nil }
        func first(_ s: Substring) -> Int? { Int(s.dropFirst().split(separator: ",").first ?? "") }
        guard let o = first(parts[1]), let n = first(parts[2]) else { return nil }
        return (o, n)
    }

    /// The text of the rows from `start` to `end` on a side, as a quote for the chat.
    static func excerpt(_ lines: [PRDiffLine], side: String, from start: Int, to end: Int) -> String {
        lines.filter { row in
            guard let a = row.anchor, a.side == side else { return false }
            return a.line >= start && a.line <= end
        }.map { ($0.kind == .added ? "+" : $0.kind == .removed ? "-" : " ") + $0.text }.joined(separator: "\n")
    }
}

/// The file tree beside a PR's diff: folders that hold only one folder run together (`src/lib/github`).
struct PRFileNode: Identifiable, Hashable {
    var id: String
    var name: String
    var file: PRFile?
    var children: [PRFileNode] = []
    var isFolder: Bool { file == nil }

    /// Files and additions/deletions under this node.
    var fileCount: Int { file != nil ? 1 : children.reduce(0) { $0 + $1.fileCount } }
}

enum PRFileTree {
    static func build(_ files: [PRFile]) -> [PRFileNode] {
        final class Box {
            var name: String
            var path: String
            var file: PRFile?
            var kids: [String: Box] = [:]
            init(name: String, path: String) { self.name = name; self.path = path }
        }
        let root = Box(name: "", path: "")
        for f in files {
            var node = root
            let parts = f.path.split(separator: "/").map(String.init)
            for (i, part) in parts.enumerated() {
                let path = parts[...i].joined(separator: "/")
                if let next = node.kids[part] {
                    node = next
                } else {
                    let next = Box(name: part, path: path)
                    node.kids[part] = next
                    node = next
                }
                if i == parts.count - 1 { node.file = f }
            }
        }
        func convert(_ b: Box) -> PRFileNode {
            var kids = b.kids.values.map(convert)
            // Folders first, then files, each by name.
            kids.sort { ($0.isFolder ? 0 : 1, $0.name.lowercased()) < ($1.isFolder ? 0 : 1, $1.name.lowercased()) }
            var node = PRFileNode(id: b.path, name: b.name, file: b.file, children: kids)
            // A folder with one folder in it shows as one row.
            while node.isFolder, node.children.count == 1, node.children[0].isFolder {
                let only = node.children[0]
                node = PRFileNode(id: only.id, name: node.name.isEmpty ? only.name : node.name + "/" + only.name,
                                  file: nil, children: only.children)
            }
            return node
        }
        let top = convert(root)
        // The root itself holds the top level; a lone top-level folder was merged into `top` by the loop above.
        if top.name.isEmpty { return top.children }
        return [top]
    }

    /// The rows to draw: each node with its depth, skipping what is under a folded folder.
    static func rows(_ nodes: [PRFileNode], folded: Set<String>, depth: Int = 0) -> [(node: PRFileNode, depth: Int)] {
        var out: [(PRFileNode, Int)] = []
        for n in nodes {
            out.append((n, depth))
            if n.isFolder, !folded.contains(n.id) { out += rows(n.children, folded: folded, depth: depth + 1) }
        }
        return out
    }

    /// Paths of the files under `nodes` that match `filter` (case-insensitive substring); all when empty.
    static func filtered(_ files: [PRFile], _ filter: String) -> [PRFile] {
        let f = filter.trimmingCharacters(in: .whitespaces).lowercased()
        return f.isEmpty ? files : files.filter { $0.path.lowercased().contains(f) }
    }
}
