import SwiftUI

/// The Files tab: the changed files as a tree, and one file's diff with its review threads.
struct PRFilesView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var detail: PRDetail
    var model: PRReviewModel
    var initialComposingLine: Int? = nil
    @State private var filter = ""
    @State private var folded: Set<String> = []
    /// The files whose diff is unfolded. Viewed files fold themselves, like GitHub.
    @State private var open: Set<String> = []
    @State private var openedInitially = false
    @State private var scrollRequest: ScrollRequest?

    private struct ScrollRequest: Equatable { var path: String; var token = UUID() }
    /// A plain VStack builds every row it is given (LazyVStack is banned in this app), so only this many diff lines
    /// start unfolded; the rest of the files start folded and open on click.
    private static let initialLineBudget = 600
    /// A file bigger than this never opens by itself (a huge or wholly deleted file would build thousands of rows at once).
    private static let maxAutoOpenLines = 300

    private var files: [PRFile] { model.files(key) }
    private var viewed: Set<String> { Set(board.review?.viewed?[key.id] ?? []) }
    private var selectedPath: String? { model.selectedFile[key.id] }

    var body: some View {
        HStack(spacing: 0) {
            tree.frame(width: 270)
            Rectangle().fill(Theme.hairline).frame(width: 1)
            diffs
        }
        .task(id: files.count) { openInitialFiles() }
        .onChange(of: selectedPath) { _, path in
            guard let path else { return }
            open.insert(path)
            scrollRequest = ScrollRequest(path: path)
        }
    }

    /// Every file's diff in one scrolling column, each folding by its header.
    private var diffs: some View {
        Group {
            if !files.isEmpty {
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 12) {
                            ForEach(files) { file in
                                PRFileDiffView(board: board, key: key, detail: detail, file: file, model: model,
                                               isOpen: open.contains(file.path),
                                               toggleOpen: { toggleOpen(file.path) },
                                               isViewed: viewed.contains(file.path),
                                               toggleViewed: { toggleViewed(file.path) },
                                               step: { step(file.path, $0) },
                                               scrollTo: { id in withAnimation { proxy.scrollTo(id, anchor: .center) } },
                                               initialComposingLine: file.path == files.first?.path ? initialComposingLine : nil)
                                    .id(Self.headerID(file.path))
                            }
                        }
                        .padding(12)
                    }
                    .onChange(of: scrollRequest) { _, r in
                        guard let r else { return }
                        /* Wait one tick: a file opened by this click lays out before we scroll to its header. */
                        Task { @MainActor in
                            try? await Task.sleep(for: .milliseconds(30))
                            withAnimation { proxy.scrollTo(Self.headerID(r.path), anchor: .top) }
                        }
                    }
                }
            } else if model.loadingFiles.contains(key.id) {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if let e = model.fileErrors[key.id] {
                VStack(spacing: 8) {
                    Label(e, systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.body)
                        .foregroundStyle(Theme.amberText)
                    Button("Try Again") { Task { await model.loadFiles(key, force: true) } }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                Text("No changed files")
                    .dsFont(.body)
                    .foregroundStyle(Theme.textFaint)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
    }

    static func headerID(_ path: String) -> String { "file:" + path }

    /// Unfold files from the top until the line budget is spent; viewed files stay folded.
    private func openInitialFiles() {
        guard !openedInitially, !files.isEmpty else { return }
        openedInitially = true
        var budget = Self.initialLineBudget
        for f in files where !viewed.contains(f.path) {
            let size = f.additions + f.deletions + 12
            guard size <= Self.maxAutoOpenLines, budget - size >= 0 else { continue }
            budget -= size
            open.insert(f.path)
        }
        if let p = selectedPath { open.insert(p); scrollRequest = ScrollRequest(path: p) }
    }

    private func toggleOpen(_ path: String) {
        if open.contains(path) { open.remove(path) } else { open.insert(path) }
    }

    // MARK: Tree

    private var tree: some View {
        let shown = PRFileTree.filtered(files, filter)
        let rows = PRFileTree.rows(PRFileTree.build(shown), folded: filter.isEmpty ? folded : [])
        let threadsByPath = Dictionary(grouping: detail.threads, by: \.path)
        return VStack(spacing: 0) {
            HStack(spacing: 6) {
                HStack(spacing: 5) {
                    Image(systemName: "line.3.horizontal.decrease")
                        .dsFont(.micro)
                        .foregroundStyle(Theme.textFaint)
                    TextField("Filter files", text: $filter)
                        .textFieldStyle(.plain)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.text)
                    if !filter.isEmpty {
                        Button { filter = "" } label: {
                            Image(systemName: "xmark.circle.fill")
                                .dsFont(.micro)
                                .foregroundStyle(Theme.textFaint)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 7)
                .padding(.vertical, 4.5)
                .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))

                if model.loadingFiles.contains(key.id) {
                    Spinner(color: Theme.textDim, size: 10)
                }
                Button { Task { await model.loadFiles(key, force: true) } } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Read the files again")
            }
            .padding(.horizontal, 8).padding(.vertical, 7)

            HStack(spacing: 6) {
                Text(verbatim: "\(files.count) files").foregroundStyle(Theme.textDim)
                Text(verbatim: "\(viewed.intersection(Set(files.map(\.path))).count) viewed").foregroundStyle(Theme.textFaint)
                Spacer()
                Text(verbatim: "+\(files.reduce(0) { $0 + $1.additions })").foregroundStyle(Theme.green)
                Text(verbatim: "−\(files.reduce(0) { $0 + $1.deletions })").foregroundStyle(Theme.redText)
            }
            .dsFont(.mono)
            .padding(.horizontal, 10).padding(.bottom, 6)

            Rectangle().fill(Theme.hairline).frame(height: 1)
            if model.filesTruncated.contains(key.id) {
                Label("Showing the first 500 files only.", systemImage: "exclamationmark.triangle")
                    .dsFont(.meta).foregroundStyle(Theme.amberText).padding(8)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 1) {
                    ForEach(rows, id: \.node.id) { row in
                        PRFileTreeRow(
                            board: board, node: row.node, depth: row.depth,
                            isSelected: row.node.file?.path == selectedPath,
                            isFolded: folded.contains(row.node.id),
                            isViewed: row.node.file.map { viewed.contains($0.path) } ?? false,
                            folderViewed: row.node.isFolder ? folderCount(row.node.id) : nil,
                            toggleFolderViewed: { toggleFolderViewed(row.node.id) },
                            threads: row.node.file.map { threadsByPath[$0.path]?.count ?? 0 } ?? 0,
                            toggleFold: {
                                if folded.contains(row.node.id) { folded.remove(row.node.id) } else { folded.insert(row.node.id) }
                            },
                            select: {
                                let path = row.node.id
                                open.insert(path)
                                model.selectedFile[key.id] = path
                                scrollRequest = ScrollRequest(path: path)
                            }
                        )
                    }
                }
                .padding(.vertical, 4)
            }
        }
        .background(Theme.sidebar)
    }

    /// How many of the files under a folder are viewed, and how many there are.
    private func folderCount(_ folder: String) -> (viewed: Int, total: Int) {
        let under = files.filter { $0.path.hasPrefix(folder + "/") }
        return (under.filter { viewed.contains($0.path) }.count, under.count)
    }

    /// Mark every file under a folder viewed (folding them), or, when all already are, clear them.
    private func toggleFolderViewed(_ folder: String) {
        let paths = files.map(\.path).filter { $0.hasPrefix(folder + "/") }
        guard !paths.isEmpty else { return }
        let allViewed = paths.allSatisfy { viewed.contains($0) }
        store.updateReview(board.id) {
            var all = $0.viewed ?? [:]
            var set = Set(all[key.id] ?? [])
            if allViewed { set.subtract(paths) } else { set.formUnion(paths) }
            all[key.id] = set.sorted()
            $0.viewed = all
        }
        if allViewed { open.formUnion(paths) } else { open.subtract(paths) }
    }

    private func toggleViewed(_ path: String) {
        store.updateReview(board.id) {
            var all = $0.viewed ?? [:]
            var set = Set(all[key.id] ?? [])
            if set.contains(path) { set.remove(path) } else { set.insert(path) }
            all[key.id] = set.sorted()
            $0.viewed = all
        }
        // Marking a file viewed folds it; unmarking opens it again.
        if viewed.contains(path) { open.remove(path) } else { open.insert(path) }
    }

    private func step(_ from: String, _ delta: Int) {
        guard let i = files.firstIndex(where: { $0.path == from }) else { return }
        let j = i + delta
        guard files.indices.contains(j) else { return }
        let path = files[j].path
        open.insert(path)
        model.selectedFile[key.id] = path
        scrollRequest = ScrollRequest(path: path)
    }
}

private struct PRFileTreeRow: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var node: PRFileNode
    var depth: Int
    var isSelected: Bool
    var isFolded: Bool
    var isViewed: Bool
    /// For a folder: the viewed and total files under it.
    var folderViewed: (viewed: Int, total: Int)?
    var toggleFolderViewed: () -> Void
    var threads: Int
    var toggleFold: () -> Void
    var select: () -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 5) {
            if let f = node.file {
                Image(systemName: "doc.text")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.textFaint)
                    .frame(width: 14)
                Text(node.name)
                    .dsFont(.meta, weight: isSelected ? .semibold : .medium)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .foregroundStyle(isViewed ? Theme.textFaint : Theme.text)
                Spacer(minLength: 4)
                if threads > 0 {
                    Label("\(threads)", systemImage: "text.bubble.fill")
                        .labelStyle(.titleAndIcon)
                        .foregroundStyle(Theme.accent)
                        .dsFont(.mono)
                }
                if isViewed {
                    Image(systemName: "checkmark")
                        .dsFont(.micro, weight: .bold)
                        .foregroundStyle(Theme.green)
                }
                Text(f.statusLetter)
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(f.status == "added" ? Theme.green : f.status == "removed" ? Theme.redText : Theme.textFaint)
                    .frame(width: 12)
            } else {
                Image(systemName: isFolded ? "chevron.right" : "chevron.down")
                    .dsFont(.micro, weight: .bold)
                    .foregroundStyle(Theme.textFaint)
                    .frame(width: 14)
                Image(systemName: "folder.fill")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.textFaint)
                Text(node.name)
                    .dsFont(.meta)
                    .lineLimit(1)
                    .truncationMode(.head)
                    .foregroundStyle(Theme.textDim)
                Spacer(minLength: 4)
                if let c = folderViewed, c.total > 0 {
                    let all = c.viewed == c.total
                    if c.viewed > 0 && !all {
                        Text(verbatim: "\(c.viewed)/\(c.total)")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textFaint)
                    }
                    if all || c.viewed > 0 || hovering {
                        Button(action: toggleFolderViewed) {
                            Image(systemName: all ? "checkmark.circle.fill" : "circle")
                                .dsFont(.micro)
                                .foregroundStyle(all ? Theme.green : Theme.textFaint)
                        }
                        .buttonStyle(.plain)
                        .help(all ? "Mark the files in this folder not viewed" : "Mark every file in this folder viewed")
                    }
                }
            }
        }
        .padding(.leading, CGFloat(depth) * 12 + 8).padding(.trailing, 8).padding(.vertical, 3.5)
        .background(isSelected ? Theme.selectionFill : hovering ? Theme.ink.opacity(0.05) : .clear,
                    in: RoundedRectangle(cornerRadius: DS.Radius.sm))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.sm)
                .strokeBorder(isSelected ? Theme.selectionBorder : .clear, lineWidth: 1)
        )
        .padding(.horizontal, 4)
        .contentShape(Rectangle())
        .modifier(MateMentionHint(active: true, cornerRadius: DS.Radius.sm))
        .onHover { hovering = $0 }
        .onTapGesture {
            if PRMention.ifCommandHeld(PRReviewChat.fileReference(node.id), board: board, store: store) { return }
            if node.isFolder { toggleFold() } else { select() }
        }
        .help(node.id)
    }
}

// MARK: Diff

/// Lines of the diff the user selected to comment on.
private struct LineSelection: Equatable {
    var side: String
    var start: Int
    var end: Int
    var lo: Int { min(start, end) }
    var hi: Int { max(start, end) }
}

/// One file in the scrolling diff: a header that folds it, then its diff with the review threads.
private struct PRFileDiffView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var detail: PRDetail
    var file: PRFile
    var model: PRReviewModel
    var isOpen: Bool
    var toggleOpen: () -> Void
    var isViewed: Bool
    var toggleViewed: () -> Void
    var step: (Int) -> Void
    var scrollTo: (String) -> Void
    var initialComposingLine: Int? = nil

    @State private var lines: [PRDiffLine] = []
    @State private var limit = 500
    @State private var composing: LineSelection?
    @State private var lastClicked: (side: String, line: Int)?

    /// A plain VStack builds every row it is given (LazyVStack is banned in this app), so a long diff shows in steps.
    private static let initialLimit = 200
    private static let step = 300

    private var threads: [PRThread] { detail.threads.filter { $0.path == file.path } }
    private var drafts: [PRDraftComment] { (model.drafts[key.id] ?? []).filter { $0.path == file.path } }
    private func rowID(_ row: PRDiffLine) -> String { "\(file.path)#\(row.id)" }

    var body: some View {
        VStack(spacing: 0) {
            header
            if isOpen {
                Rectangle().fill(Theme.hairline).frame(height: 1)
                content
            }
        }
        .background(Theme.canvas)
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong))
        .task(id: "\(file.path)\(file.patch?.count ?? 0)\(isOpen)") {
            guard isOpen else { return }
            if lines.isEmpty || file.patch?.count != nil {
                // Parsing a big patch is off the main thread, so opening a PR never freezes the window.
                let patch = file.patch ?? ""
                let parsed = await Task.detached(priority: .userInitiated) { PRDiff.parse(patch) }.value
                guard !Task.isCancelled else { return }
                lines = parsed
                limit = Self.initialLimit
                if let line = initialComposingLine {
                    composing = LineSelection(side: "RIGHT", start: line, end: line)
                } else {
                    composing = nil
                }
            }
            // A citation from the chat can arrive before the diff is read: finish the jump now.
            if let line = model.jumpLine[key.id], model.selectedFile[key.id] == file.path {
                try? await Task.sleep(for: .milliseconds(80))
                jump(to: line)
            }
        }
        .onChange(of: model.jumpLine[key.id]) { _, line in
            guard let line, model.selectedFile[key.id] == file.path, isOpen, !lines.isEmpty else { return }
            jump(to: line)
        }
    }

    private func jump(to line: Int) {
        if let row = lines.first(where: { $0.anchor?.side == "RIGHT" && $0.anchor?.line == line }) {
            if row.id >= limit { limit = row.id + Self.step }
            scrollTo(rowID(row))
        }
        model.jumpLine[key.id] = nil
    }

    @ViewBuilder private var content: some View {
        if file.patch == nil || file.patch?.isEmpty == true {
            HStack(spacing: 10) {
                Image(systemName: "doc.badge.ellipsis").foregroundStyle(Theme.textFaint)
                Text(file.additions + file.deletions == 0 ? "No content changes (renamed or mode change)."
                     : "GitHub doesn't show this diff (binary, or too large).")
                    .dsFont(.body)
                    .foregroundStyle(Theme.textDim)
                Button("Open on GitHub") {
                    if let u = URL(string: "\(key.url)/files") { NSWorkspace.shared.open(u) }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
            .padding(14)
        } else {
            // Looked up once per render, not once per row (a row searched every thread and draft before).
            let threadsAt = Dictionary(grouping: threads.filter { $0.line != nil }, by: { "\($0.side)\($0.line ?? 0)" })
            let draftsAt = Dictionary(grouping: drafts, by: { "\($0.side)\($0.line)" })
            VStack(alignment: .leading, spacing: 0) {
                ForEach(outdatedThreads) { t in
                    PRThreadView(board: board, key: key, thread: t, model: model).padding(10)
                }
                ForEach(lines.prefix(limit)) { row in
                    PRDiffRow(board: board, file: file, row: row,
                              selected: isSelected(row),
                              comment: { shift in startComment(row, extend: shift) })
                        .id(rowID(row))
                    if let a = row.anchor {
                        ForEach(threadsAt["\(a.side)\(a.line)"] ?? []) { t in
                            PRThreadView(board: board, key: key, thread: t, model: model)
                                .padding(.horizontal, 12).padding(.vertical, 6)
                        }
                        ForEach(draftsAt["\(a.side)\(a.line)"] ?? []) { d in
                            PRDraftRow(draft: d, remove: { model.removeDraft(key, id: d.id) })
                                .padding(.horizontal, 12).padding(.vertical, 4)
                        }
                        if let c = composing, c.side == a.side, c.hi == a.line {
                            PRLineComposer(path: file.path, selection: c,
                                           cancel: { composing = nil },
                                           queue: { body in
                                               model.queueComment(key, draft(c, body))
                                               composing = nil
                                           },
                                           post: { body in
                                               let ok = await model.postLineComment(key, draft(c, body))
                                               if ok { composing = nil }
                                               return ok
                                           },
                                           error: model.actionMessage[key.id].flatMap { $0.isError ? $0.text : nil })
                                .padding(.horizontal, 12).padding(.vertical, 6)
                        }
                    }
                }
                if lines.count > limit {
                    Button("Show \(min(Self.step, lines.count - limit)) more lines (\(lines.count - limit) hidden)") { limit += Self.step }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .padding(12)
                }
            }
        }
    }

    private var outdatedThreads: [PRThread] { threads.filter { $0.line == nil } }


    private func isSelected(_ row: PRDiffLine) -> Bool {
        guard let c = composing, let a = row.anchor, a.side == c.side else { return false }
        return a.line >= c.lo && a.line <= c.hi
    }

    private func startComment(_ row: PRDiffLine, extend: Bool) {
        guard let a = row.anchor else { return }
        if extend, let c = composing, c.side == a.side {
            composing = LineSelection(side: a.side, start: c.start, end: a.line)
        } else {
            composing = LineSelection(side: a.side, start: a.line, end: a.line)
        }
    }

    private func draft(_ c: LineSelection, _ body: String) -> PRDraftComment {
        PRDraftComment(path: file.path, line: c.hi, startLine: c.lo == c.hi ? nil : c.lo, side: c.side, body: body)
    }

    private var header: some View {
        HStack(spacing: 8) {
            Image(systemName: "chevron.right")
                .dsFont(.micro, weight: .bold)
                .foregroundStyle(Theme.textFaint)
                .rotationEffect(.degrees(isOpen ? 90 : 0))
                .frame(width: 12)
            Text(file.path)
                .dsFont(.mono, weight: .semibold)
                .lineLimit(1)
                .truncationMode(.head)
                .foregroundStyle(isViewed ? Theme.textDim : Theme.text)
                .textSelection(.enabled)
            if let old = file.previousPath {
                Text("← \(old)")
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
            }
            HStack(spacing: 4) {
                Text(verbatim: "+\(file.additions)").foregroundStyle(Theme.green)
                Text(verbatim: "−\(file.deletions)").foregroundStyle(Theme.redText)
            }
            .dsFont(.mono)
            .fixedSize()
            if !threads.isEmpty {
                Label("\(threads.count)", systemImage: "text.bubble.fill")
                    .labelStyle(.titleAndIcon)
                    .dsFont(.mono)
                    .foregroundStyle(Theme.accent)
            }
            Spacer(minLength: 4)
            HStack(spacing: 2) {
                Button { step(-1) } label: { Image(systemName: "chevron.up") }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .help("Previous file")
                Button { step(1) } label: { Image(systemName: "chevron.down") }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .help("Next file")
                Button {
                    PRMention.send(PRReviewChat.fileReference(file.path), board: board, store: store)
                } label: { Image(systemName: "at") }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .help("Mention this file in the chat")
            }
            Toggle(isOn: Binding(get: { isViewed }, set: { _ in toggleViewed() })) {
                Text("Viewed").dsFont(.meta).foregroundStyle(Theme.textDim)
            }
            .toggleStyle(.checkbox)
            .help("Mark as viewed, which folds the file")
        }
        .padding(.horizontal, 10).padding(.vertical, 6)
        .background(Theme.column)
        .contentShape(Rectangle())
        .onTapGesture {
            if PRMention.ifCommandHeld(PRReviewChat.fileReference(file.path), board: board, store: store) { return }
            toggleOpen()
        }
    }
}

private struct PRDiffRow: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var file: PRFile
    var row: PRDiffLine
    var selected: Bool
    var comment: (_ extend: Bool) -> Void
    @State private var hovering = false

    private var tint: Color {
        switch row.kind {
        case .added: return Theme.green.opacity(0.14)
        case .removed: return Theme.red.opacity(0.14)
        case .hunk: return Theme.blue.opacity(0.10)
        default: return .clear
        }
    }

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            if row.kind == .hunk {
                Text(row.text).foregroundStyle(Theme.blue).padding(.leading, 12).padding(.vertical, 2)
            } else {
                ZStack(alignment: .leading) {
                    HStack(spacing: 0) {
                        Text(row.old.map(String.init) ?? "").frame(width: 42, alignment: .trailing)
                        Text(row.new.map(String.init) ?? "").frame(width: 42, alignment: .trailing)
                    }
                    .foregroundStyle(Theme.textFaint)
                    if hovering, row.anchor != nil {
                        Button { comment(NSEvent.modifierFlags.contains(.shift)) } label: {
                            Image(systemName: "plus.square.fill").foregroundStyle(Theme.accent)
                        }
                        .buttonStyle(.plain).help("Comment on this line (shift-click to extend)")
                    }
                }
                .frame(width: 92)
                Text(row.kind == .added ? "+" : row.kind == .removed ? "−" : " ")
                    .foregroundStyle(row.kind == .added ? Theme.green : row.kind == .removed ? Theme.red : Theme.textFaint)
                    .frame(width: 16)
                Text(verbatim: row.text.isEmpty ? " " : row.text)
                    .foregroundStyle(row.kind == .note ? Theme.textFaint : Theme.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.trailing, 12)
            }
        }
        .font(.system(size: 12, design: .monospaced))
        .padding(.vertical, 0.5)
        .background(selected ? Theme.accent.opacity(0.2) : tint)
        .contentShape(Rectangle())
        .modifier(MateMentionHint(active: row.anchor != nil, cornerRadius: 0, onHoverChange: { hovering = $0 }))
        .onTapGesture {
            guard let a = row.anchor else { return }
            _ = PRMention.ifCommandHeld(PRReviewChat.lineReference(path: file.path, from: a.line, to: a.line), board: board, store: store)
        }
    }
}

private struct PRDraftRow: View {
    var draft: PRDraftComment
    var remove: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: "text.bubble.fill")
                .dsFont(.meta)
                .foregroundStyle(Theme.amberText)
                .padding(.top, 1)
            VStack(alignment: .leading, spacing: 2) {
                Text("Pending — sent with your review")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.amberText)
                Text(draft.body)
                    .dsFont(.body)
                    .foregroundStyle(Theme.text)
            }
            Spacer()
            Button(action: remove) { Image(systemName: "trash") }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Remove pending comment")
        }
        .padding(8)
        .background(Theme.amber.opacity(0.08), in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.amber.opacity(0.4)))
    }
}

private struct PRLineComposer: View {
    var path: String
    var selection: LineSelection
    var cancel: () -> Void
    var queue: (String) -> Void
    var post: (String) async -> Bool
    var error: String?
    @State private var text = ""
    @State private var posting = false
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(selection.lo == selection.hi ? "Comment on line \(selection.hi)" : "Comment on lines \(selection.lo)–\(selection.hi)")
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(Theme.text)
            TextEditor(text: $text)
                .dsFont(.body)
                .frame(height: 76)
                .scrollContentBackground(.hidden)
                .padding(6)
                .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(focused ? Theme.focusRing : Theme.hairlineStrong))
                .focused($focused)
            HStack(spacing: 6) {
                if let error {
                    Text(error)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.redText)
                        .lineLimit(2)
                }
                Spacer()
                Button("Cancel", action: cancel)
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                Button("Add to Review") { queue(text) }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .disabled(trimmed.isEmpty)
                Button {
                    posting = true
                    Task { _ = await post(text); posting = false }
                } label: {
                    if posting {
                        ProgressView().controlSize(.mini)
                    } else {
                        Text("Comment Now")
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .primary))
                .disabled(trimmed.isEmpty || posting)
            }
        }
        .padding(10)
        .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.cardBorder))
        .onAppear { focused = true }
    }

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
}

// MARK: Threads

/// A review thread: its comments with avatars, a reply box, and resolve.
struct PRThreadView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var thread: PRThread
    var model: PRReviewModel
    @State private var replying = false
    @State private var reply = ""
    @State private var showResolved = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if thread.resolved, !showResolved {
                Button { showResolved = true } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "checkmark.circle.fill")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.green)
                        Text("Resolved thread · \(thread.comments.first?.author?.login ?? "") · \(thread.comments.count) comment\(thread.comments.count == 1 ? "" : "s")")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                        Spacer()
                        Text("Show")
                            .dsFont(.meta, weight: .semibold)
                            .foregroundStyle(Theme.accent)
                    }
                    .padding(8)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            } else {
                ForEach(Array(thread.comments.enumerated()), id: \.element.id) { i, c in
                    HStack(alignment: .top, spacing: 8) {
                        PRAvatar(person: c.author, size: 22)
                        VStack(alignment: .leading, spacing: 4) {
                            HStack(spacing: 6) {
                                Text(c.author?.login ?? "ghost")
                                    .dsFont(.body, weight: .semibold)
                                    .foregroundStyle(Theme.text)
                                Text(PRStyle.ago(c.date))
                                    .dsFont(.mono)
                                    .foregroundStyle(Theme.textFaint)
                                if i == 0, thread.outdated {
                                    PRPill(text: "outdated", symbol: nil, tint: Theme.textDim, filled: false)
                                }
                            }
                            PRMarkdown(markdown: c.body)
                        }
                        Spacer(minLength: 0)
                    }
                    .padding(10)
                    .contentShape(Rectangle())
                    .modifier(MateMentionHint(active: true, cornerRadius: DS.Radius.md))
                    .onTapGesture {
                        _ = PRMention.ifCommandHeld(
                            PRReviewChat.commentReference(author: c.author?.login, path: thread.path, line: thread.line, body: c.body),
                            board: board, store: store)
                    }
                    if i < thread.comments.count - 1 { Rectangle().fill(Theme.hairline).frame(height: 1) }
                }
                Rectangle().fill(Theme.hairline).frame(height: 1)
                if replying {
                    VStack(alignment: .leading, spacing: 8) {
                        TextEditor(text: $reply)
                            .dsFont(.body)
                            .frame(height: 64)
                            .scrollContentBackground(.hidden)
                            .padding(6)
                            .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong))
                        HStack(spacing: 6) {
                            Spacer()
                            Button("Cancel") { replying = false; reply = "" }
                                .buttonStyle(ActionButtonStyle(tier: .secondary))
                            Button("Reply") {
                                let text = reply
                                Task { if await model.reply(key, threadID: thread.id, body: text) { reply = ""; replying = false } }
                            }
                            .buttonStyle(ActionButtonStyle(tier: .primary))
                            .disabled(reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.isBusy(key))
                        }
                    }
                    .padding(10)
                } else {
                    HStack(spacing: 6) {
                        Button("Reply") { replying = true }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                        Button(thread.resolved ? "Reopen" : "Resolve conversation") {
                            Task { await model.setResolved(key, threadID: thread.id, resolved: !thread.resolved) }
                        }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(model.isBusy(key))
                        Spacer()
                    }
                    .padding(.horizontal, 10).padding(.vertical, 7)
                }
            }
        }
        .background(Theme.card)
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(thread.resolved ? Theme.cardBorder : Theme.selectionBorder))
    }
}
