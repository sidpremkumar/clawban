import SwiftUI

/// The Files tab: the changed files as a tree, and one file's diff with its review threads.
struct PRFilesView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var detail: PRDetail
    var model: PRReviewModel
    @State private var filter = ""
    @State private var folded: Set<String> = []

    private var files: [PRFile] { model.files(key) }
    private var viewed: Set<String> { Set(board.review?.viewed?[key.id] ?? []) }
    private var selectedPath: String? { model.selectedFile[key.id] }

    var body: some View {
        HStack(spacing: 0) {
            tree.frame(width: 270)
            Rectangle().fill(Theme.hairline).frame(width: 1)
            Group {
                if let path = selectedPath, let file = files.first(where: { $0.path == path }) {
                    PRFileDiffView(board: board, key: key, detail: detail, file: file, model: model,
                                   isViewed: viewed.contains(file.path),
                                   toggleViewed: { toggleViewed(file.path) },
                                   step: { step($0) })
                        .id(file.path)
                } else if model.loadingFiles.contains(key.id) {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let e = model.fileErrors[key.id] {
                    VStack(spacing: 8) {
                        Label(e, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Theme.amber)
                        Button("Try Again") { Task { await model.loadFiles(key, force: true) } }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    Text("Pick a file").foregroundStyle(Theme.textFaint).frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        }
    }

    // MARK: Tree

    private var tree: some View {
        let shown = PRFileTree.filtered(files, filter)
        let rows = PRFileTree.rows(PRFileTree.build(shown), folded: filter.isEmpty ? folded : [])
        let threadsByPath = Dictionary(grouping: detail.threads, by: \.path)
        return VStack(spacing: 0) {
            HStack(spacing: 6) {
                Image(systemName: "line.3.horizontal.decrease").foregroundStyle(Theme.textFaint)
                TextField("Filter files", text: $filter).textFieldStyle(.plain)
                if model.loadingFiles.contains(key.id) { ProgressView().controlSize(.mini) }
                Button { Task { await model.loadFiles(key, force: true) } } label: { Image(systemName: "arrow.clockwise") }
                    .buttonStyle(.borderless).help("Read the files again")
            }
            .uiFont(.callout)
            .padding(.horizontal, 10).padding(.vertical, 8)
            HStack {
                Text("\(files.count) files").foregroundStyle(Theme.textDim)
                Text("\(viewed.intersection(Set(files.map(\.path))).count) viewed").foregroundStyle(Theme.textFaint)
                Spacer()
                Text("+\(files.reduce(0) { $0 + $1.additions })").foregroundStyle(Theme.green)
                Text("−\(files.reduce(0) { $0 + $1.deletions })").foregroundStyle(Theme.red)
            }
            .uiFont(size: 11).padding(.horizontal, 12).padding(.bottom, 6)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if model.filesTruncated.contains(key.id) {
                Label("Showing the first 500 files only.", systemImage: "exclamationmark.triangle")
                    .uiFont(.caption).foregroundStyle(Theme.amber).padding(8)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(rows, id: \.node.id) { row in
                        PRFileTreeRow(
                            board: board, node: row.node, depth: row.depth,
                            isSelected: row.node.file?.path == selectedPath,
                            isFolded: folded.contains(row.node.id),
                            isViewed: row.node.file.map { viewed.contains($0.path) } ?? false,
                            threads: row.node.file.map { threadsByPath[$0.path]?.count ?? 0 } ?? 0,
                            toggleFold: {
                                if folded.contains(row.node.id) { folded.remove(row.node.id) } else { folded.insert(row.node.id) }
                            },
                            select: { model.selectedFile[key.id] = row.node.id }
                        )
                    }
                }
                .padding(.vertical, 4)
            }
        }
        .background(Theme.sidebar)
    }

    private func toggleViewed(_ path: String) {
        store.updateReview(board.id) {
            var all = $0.viewed ?? [:]
            var set = Set(all[key.id] ?? [])
            if set.contains(path) { set.remove(path) } else { set.insert(path) }
            all[key.id] = set.sorted()
            $0.viewed = all
        }
    }

    private func step(_ delta: Int) {
        guard let path = selectedPath, let i = files.firstIndex(where: { $0.path == path }) else { return }
        let j = i + delta
        if files.indices.contains(j) { model.selectedFile[key.id] = files[j].path }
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
    var threads: Int
    var toggleFold: () -> Void
    var select: () -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 5) {
            if let f = node.file {
                Image(systemName: "doc.text").foregroundStyle(Theme.textFaint).frame(width: 14)
                Text(node.name).lineLimit(1).truncationMode(.middle)
                    .foregroundStyle(isViewed ? Theme.textFaint : Theme.text)
                Spacer(minLength: 4)
                if threads > 0 {
                    Label("\(threads)", systemImage: "text.bubble.fill").labelStyle(.titleAndIcon)
                        .foregroundStyle(Theme.accent).uiFont(size: 10)
                }
                if isViewed { Image(systemName: "checkmark").uiFont(size: 9, weight: .bold).foregroundStyle(Theme.green) }
                Text(f.statusLetter).uiFont(size: 10, weight: .bold)
                    .foregroundStyle(f.status == "added" ? Theme.green : f.status == "removed" ? Theme.red : Theme.textFaint)
                    .frame(width: 12)
            } else {
                Image(systemName: isFolded ? "chevron.right" : "chevron.down").uiFont(size: 9, weight: .bold)
                    .foregroundStyle(Theme.textFaint).frame(width: 14)
                Image(systemName: "folder.fill").foregroundStyle(Theme.textFaint)
                Text(node.name).lineLimit(1).truncationMode(.head).foregroundStyle(Theme.textDim)
                Spacer(minLength: 4)
            }
        }
        .uiFont(size: 12)
        .padding(.leading, CGFloat(depth) * 12 + 8).padding(.trailing, 8).padding(.vertical, 3)
        .background(RoundedRectangle(cornerRadius: 5).fill(isSelected ? Theme.sidebarRowSelected : hovering ? Theme.sidebarRowHover : .clear))
        .padding(.horizontal, 4)
        .contentShape(Rectangle())
        .modifier(MateMentionHint(active: true, cornerRadius: 5))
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

private struct PRFileDiffView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var detail: PRDetail
    var file: PRFile
    var model: PRReviewModel
    var isViewed: Bool
    var toggleViewed: () -> Void
    var step: (Int) -> Void

    @State private var lines: [PRDiffLine] = []
    @State private var limit = 500
    @State private var composing: LineSelection?
    @State private var lastClicked: (side: String, line: Int)?

    /// A plain VStack builds every row it is given (LazyVStack is banned in this app), so a long diff shows in steps.
    private static let initialLimit = 500

    private var threads: [PRThread] { detail.threads.filter { $0.path == file.path } }
    private var drafts: [PRDraftComment] { (model.drafts[key.id] ?? []).filter { $0.path == file.path } }

    var body: some View {
        VStack(spacing: 0) {
            header
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if file.patch == nil || file.patch?.isEmpty == true {
                VStack(spacing: 8) {
                    Image(systemName: "doc.badge.ellipsis").uiFont(size: 26).foregroundStyle(Theme.textFaint)
                    Text(file.additions + file.deletions == 0 ? "No content changes (renamed or mode change)."
                         : "GitHub doesn't show this diff (binary, or too large).").foregroundStyle(Theme.textDim)
                    Button("Open on GitHub") {
                        if let u = URL(string: "\(key.url)/files") { NSWorkspace.shared.open(u) }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 0) {
                            ForEach(outdatedThreads) { t in
                                PRThreadView(board: board, key: key, thread: t, model: model).padding(10)
                            }
                            ForEach(lines.prefix(limit)) { row in
                                PRDiffRow(board: board, file: file, row: row,
                                          selected: isSelected(row),
                                          comment: { shift in startComment(row, extend: shift) })
                                    .id(row.id)
                                if let a = row.anchor {
                                    ForEach(threads(at: a)) { t in
                                        PRThreadView(board: board, key: key, thread: t, model: model)
                                            .padding(.horizontal, 12).padding(.vertical, 6)
                                    }
                                    ForEach(drafts.filter { $0.side == a.side && $0.line == a.line }) { d in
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
                                Button("Show \(min(800, lines.count - limit)) more lines (\(lines.count - limit) hidden)") { limit += 800 }
                                    .padding(12)
                            }
                        }
                    }
                    .onChange(of: model.jumpLine[key.id]) { _, line in
                        guard let line else { return }
                        if let row = lines.first(where: { $0.anchor?.side == "RIGHT" && $0.anchor?.line == line }) {
                            if row.id >= limit { limit = row.id + 200 }
                            withAnimation { proxy.scrollTo(row.id, anchor: .center) }
                        }
                        model.jumpLine[key.id] = nil
                    }
                }
            }
        }
        .task(id: file.path + (file.patch?.count.description ?? "")) {
            lines = PRDiff.parse(file.patch ?? "")
            limit = Self.initialLimit
            composing = nil
        }
    }

    private var outdatedThreads: [PRThread] { threads.filter { $0.line == nil } }

    private func threads(at a: (side: String, line: Int)) -> [PRThread] {
        threads.filter { $0.line == a.line && $0.side == a.side }
    }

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
            Text(file.path).font(.system(size: 12.5, weight: .semibold, design: .monospaced)).lineLimit(1).truncationMode(.head)
                .textSelection(.enabled)
            if let old = file.previousPath { Text("← \(old)").uiFont(.caption).foregroundStyle(Theme.textFaint).lineLimit(1) }
            Text("+\(file.additions)").foregroundStyle(Theme.green)
            Text("−\(file.deletions)").foregroundStyle(Theme.red)
            Spacer()
            Button { step(-1) } label: { Image(systemName: "chevron.up") }.help("Previous file")
            Button { step(1) } label: { Image(systemName: "chevron.down") }.help("Next file")
            Button {
                PRMention.send(PRReviewChat.fileReference(file.path), board: board, store: store)
            } label: { Image(systemName: "at") }.help("Mention this file in the chat")
            Toggle(isOn: Binding(get: { isViewed }, set: { _ in toggleViewed() })) { Text("Viewed") }
                .toggleStyle(.checkbox)
        }
        .uiFont(size: 12)
        .buttonStyle(.borderless)
        .padding(.horizontal, 14).padding(.vertical, 8)
        .background(Theme.column)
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
        .modifier(MateMentionHint(active: row.anchor != nil, cornerRadius: 0))
        .onHover { hovering = $0 }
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
            Image(systemName: "text.bubble.fill").foregroundStyle(Theme.amber)
            VStack(alignment: .leading, spacing: 2) {
                Text("Pending — sent with your review").uiFont(.caption).foregroundStyle(Theme.amber)
                Text(draft.body).uiFont(.callout)
            }
            Spacer()
            Button(action: remove) { Image(systemName: "trash") }.buttonStyle(.borderless)
        }
        .padding(8)
        .background(RoundedRectangle(cornerRadius: 6).fill(Theme.amber.opacity(0.08)))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.amber.opacity(0.4)))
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
        VStack(alignment: .leading, spacing: 6) {
            Text(selection.lo == selection.hi ? "Comment on line \(selection.hi)" : "Comment on lines \(selection.lo)–\(selection.hi)")
                .uiFont(size: 12, weight: .semibold)
            TextEditor(text: $text)
                .font(.system(size: 13)).frame(height: 76).scrollContentBackground(.hidden)
                .padding(6).background(RoundedRectangle(cornerRadius: 6).fill(Theme.card))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.accent.opacity(0.6)))
                .focused($focused)
            HStack {
                if let error { Text(error).uiFont(.caption).foregroundStyle(Theme.red).lineLimit(2) }
                Spacer()
                Button("Cancel", action: cancel)
                Button("Add to Review") { queue(text) }.disabled(trimmed.isEmpty)
                Button {
                    posting = true
                    Task { _ = await post(text); posting = false }
                } label: { posting ? AnyView(ProgressView().controlSize(.mini)) : AnyView(Text("Comment Now")) }
                .buttonStyle(.borderedProminent).disabled(trimmed.isEmpty || posting)
            }
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 8).fill(Theme.column))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Theme.cardBorder))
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
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(Theme.green)
                        Text("Resolved thread · \(thread.comments.first?.author?.login ?? "") · \(thread.comments.count) comment\(thread.comments.count == 1 ? "" : "s")")
                            .foregroundStyle(Theme.textDim)
                        Spacer()
                        Text("Show").foregroundStyle(Theme.accent)
                    }
                    .uiFont(.caption).padding(8)
                }
                .buttonStyle(.plain)
            } else {
                ForEach(Array(thread.comments.enumerated()), id: \.element.id) { i, c in
                    HStack(alignment: .top, spacing: 8) {
                        PRAvatar(person: c.author, size: 24)
                        VStack(alignment: .leading, spacing: 4) {
                            HStack(spacing: 6) {
                                Text(c.author?.login ?? "ghost").uiFont(size: 12.5, weight: .semibold)
                                Text(PRStyle.ago(c.date)).uiFont(.caption).foregroundStyle(Theme.textFaint)
                                if i == 0, thread.outdated { PRPill(text: "outdated", symbol: nil, tint: Theme.textDim, filled: false) }
                            }
                            PRMarkdown(markdown: c.body)
                        }
                        Spacer(minLength: 0)
                    }
                    .padding(10)
                    .contentShape(Rectangle())
                    .modifier(MateMentionHint(active: true, cornerRadius: 6))
                    .onTapGesture {
                        _ = PRMention.ifCommandHeld(
                            PRReviewChat.commentReference(author: c.author?.login, path: thread.path, line: thread.line, body: c.body),
                            board: board, store: store)
                    }
                    if i < thread.comments.count - 1 { Rectangle().fill(Theme.hairline).frame(height: 1) }
                }
                Rectangle().fill(Theme.hairline).frame(height: 1)
                if replying {
                    VStack(alignment: .leading, spacing: 6) {
                        TextEditor(text: $reply)
                            .font(.system(size: 13)).frame(height: 64).scrollContentBackground(.hidden)
                            .padding(6).background(RoundedRectangle(cornerRadius: 6).fill(Theme.card))
                            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairlineStrong))
                        HStack {
                            Spacer()
                            Button("Cancel") { replying = false; reply = "" }
                            Button("Reply") {
                                let text = reply
                                Task { if await model.reply(key, threadID: thread.id, body: text) { reply = ""; replying = false } }
                            }
                            .buttonStyle(.borderedProminent)
                            .disabled(reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.isBusy(key))
                        }
                    }
                    .padding(10)
                } else {
                    HStack(spacing: 10) {
                        Button("Reply") { replying = true }
                        Button(thread.resolved ? "Reopen" : "Resolve conversation") {
                            Task { await model.setResolved(key, threadID: thread.id, resolved: !thread.resolved) }
                        }
                        .disabled(model.isBusy(key))
                        Spacer()
                    }
                    .buttonStyle(.borderless).uiFont(size: 12)
                    .padding(.horizontal, 10).padding(.vertical, 6)
                }
            }
        }
        .background(Theme.card)
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(thread.resolved ? Theme.cardBorder : Theme.accent.opacity(0.5)))
    }
}
