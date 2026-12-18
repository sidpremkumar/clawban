import SwiftUI

extension AppStore {
    /// Changes a review board's settings and view state; nothing is saved when `edit` changes nothing.
    func updateReview(_ boardID: UUID, _ edit: (inout PRReviewConfig) -> Void) {
        guard var b = board(boardID), var r = b.review else { return }
        let before = r
        edit(&r)
        guard r != before else { return }
        b.review = r
        updateBoard(b)
    }

    /// Makes the board a PR review board (its cards stay, and the toolbar switches to them), or gives it back.
    /// The sidebar's PR boards: "Needs My Review" (review requests) and "My PRs" (what I opened). One of each.
    @discardableResult
    func addPRBoard(_ preset: PRPreset) -> Board {
        if let have = data.boards.first(where: { $0.review?.preset == preset }) {
            selectedBoardID = have.id
            return have
        }
        var b = Board(name: preset.boardName, symbol: preset.symbol, columns: Board.personalColumns())
        var r = PRReviewConfig()
        r.queries = preset.queries
        r.preset = preset
        if preset == .mine { r.showsOwn = true }
        b.review = r
        return addBoard(b)
    }

    /// Review boards made before the sidebar had a PR Review section move into it: the first one that reads review
    /// requests becomes "Needs My Review", the first that reads only my own PRs becomes "My PRs". Nothing else about the
    /// board changes (name, cards, searches, chats), and a board that doesn't fit a free slot stays under Boards.
    func adoptExistingReviewBoards() {
        for b in data.boards {
            guard let r = b.review, r.preset == nil else { continue }
            let own = r.queries.contains { $0.contains("author:@me") } && !r.queries.contains { $0.contains("review-requested") }
            let preset: PRPreset = own ? .mine : .needsReview
            guard !data.boards.contains(where: { $0.review?.preset == preset }) else { continue }
            updateReview(b.id) { $0.preset = preset }
        }
    }

    func setReviewBoard(_ boardID: UUID, enabled: Bool) {
        guard var b = board(boardID) else { return }
        if enabled {
            guard b.review == nil else { return }
            var r = PRReviewConfig()
            b.review = r
        } else {
            guard b.review != nil else { return }
            b.review = nil
        }
        updateBoard(b)
    }
}

/// A PR review board: the queue on the left, the PR in the middle, and the chat about it on the right.
struct PRReviewBoardView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    /// Opens Board Settings (the chat needs a T3 project).
    var openBoardSettings: () -> Void = {}
    @State private var model: PRReviewModel
    @State private var addOpen = false
    /// How wide the chat column is: dragged by its left edge, kept between launches.
    @AppStorage("review.chatWidth") private var chatWidth = 400.0
    @State private var dragStartWidth: Double?
    @State private var totalWidth: CGFloat = 0
    @State private var settingsOpen = false

    init(board: Board, openBoardSettings: @escaping () -> Void = {}) {
        self.board = board
        self.openBoardSettings = openBoardSettings
        _model = State(initialValue: PRReviewModel.forBoard(board.id))
    }

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }

    /// The PR on show: the one picked, else the newest in the queue.
    private var selected: PRKey? {
        if let k = config.selected { return k }
        return model.visibleQueue(config: config).first?.key
    }

    var body: some View {
        HStack(spacing: 0) {
            PRQueueSidebar(board: board, model: model, selected: selected, addOpen: $addOpen, settingsOpen: $settingsOpen)
                .frame(width: 290)
            Rectangle().fill(Theme.hairline).frame(width: 1)
            if let key = selected {
                PRDetailView(board: board, key: key, model: model)
                    .id(key.id)
                    .frame(maxWidth: .infinity)
            } else {
                emptyState.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            // A review buddy is a chat in its own right, so the column stays when no PR is open.
            if config.showsChat, selected != nil || config.shownBuddy != nil {
                chatResizeHandle
                PRChatPane(board: board, key: selected, model: model, openBoardSettings: openBoardSettings)
                    .id(config.shownBuddy?.id.uuidString ?? selected?.id ?? "chat")
                    .frame(width: shownChatWidth)
            }
        }
        .background(Theme.canvas)
        .background(GeometryReader { g in Color.clear.onAppear { totalWidth = g.size.width }.onChange(of: g.size.width) { totalWidth = $1 } })
        .task(id: board.id) {
            // The queue is read again every minute while the board is on screen.
            while !Task.isCancelled {
                await model.refreshQueue(config: store.board(board.id)?.review ?? config)
                // The PR on show stays put when the queue reorders: the first one is picked once.
                if store.board(board.id)?.review?.selected == nil, let first = model.visibleQueue(config: config).first {
                    store.updateReview(board.id) { $0.selected = first.key }
                }
                try? await Task.sleep(for: .seconds(60))
            }
        }
        .onChange(of: config.queries) { Task { await model.refreshQueue(config: config, force: true) } }
        .onChange(of: config.pinned) { Task { await model.refreshQueue(config: config, force: true) } }
        .sheet(isPresented: $addOpen) { PRAddSheet(board: board, model: model) }
        .sheet(isPresented: $settingsOpen) { PRReviewSettingsSheet(boardID: board.id) }
    }

    /// The chat can grow until the PR keeps 360 points beside the queue.
    private var maxChatWidth: Double { max(320, Double(totalWidth) - 290 - 360) }
    private var shownChatWidth: Double { min(max(chatWidth, 320), maxChatWidth) }

    private var chatResizeHandle: some View {
        Rectangle().fill(Theme.hairline).frame(width: 1)
            .overlay {
                Color.clear.frame(width: 9).contentShape(Rectangle())
                    .onHover { inside in if inside { NSCursor.resizeLeftRight.push() } else { NSCursor.pop() } }
                    .gesture(DragGesture(minimumDistance: 1, coordinateSpace: .global)
                        .onChanged { v in
                            let start = dragStartWidth ?? shownChatWidth
                            dragStartWidth = start
                            chatWidth = min(max(start - v.translation.width, 320), maxChatWidth)
                        }
                        .onEnded { _ in dragStartWidth = nil })
                    .onTapGesture(count: 2) { chatWidth = 400 }
                    .help("Drag to resize the chat. Double-click to reset.")
            }
    }

    private var emptyState: some View {
        VStack(spacing: 10) {
            if model.loadingQueue || !model.queueLoaded {
                ProgressView().controlSize(.small)
                Text("Reading your pull requests…").uiFont(.callout).foregroundStyle(Theme.textDim)
            } else {
                Image(systemName: "arrow.triangle.pull").uiFont(size: 30).foregroundStyle(Theme.textFaint)
                Text("No pull requests to review").uiFont(size: 15, weight: .semibold)
                Text("Add one by its link, or change what this board searches for.")
                    .uiFont(.callout).foregroundStyle(Theme.textDim)
                HStack {
                    Button("Add a PR…") { addOpen = true }
                    Button("Search Settings…") { settingsOpen = true }
                }
            }
        }
        .padding(40)
    }
}

// MARK: Queue

private struct PRQueueSidebar: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var model: PRReviewModel
    var selected: PRKey?
    @Binding var addOpen: Bool
    @Binding var settingsOpen: Bool
    @State private var search = ""
    @State private var collapsed: Set<String> = []

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }

    /// The shown PRs by repo (A to Z); inside a repo, those that need you first, then the newest.
    private var repoGroups: [(repo: String, rows: [PRSummary])] {
        let order = PRQueueSection.allCases
        return Dictionary(grouping: shown, by: { $0.key.repo }).map { repo, rows in
            (repo, rows.sorted {
                let a = order.firstIndex(of: PRQueueSection.of($0)) ?? 0, b = order.firstIndex(of: PRQueueSection.of($1)) ?? 0
                if $0.viewerReviewed != $1.viewerReviewed { return !$0.viewerReviewed }
                let c0 = config.hasChat($0.key), c1 = config.hasChat($1.key)
                if c0 != c1 { return c0 }
                return a != b ? a < b : ($0.updatedAt ?? .distantPast) > ($1.updatedAt ?? .distantPast)
            })
        }.sorted { $0.repo.lowercased() < $1.repo.lowercased() }
    }

    private var shown: [PRSummary] {
        let all = model.visibleQueue(config: config)
        let q = search.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return all }
        return all.filter {
            $0.title.lowercased().contains(q) || $0.key.id.lowercased().contains(q) || ($0.author?.login.lowercased().contains(q) ?? false)
        }
    }

    /// The review buddies, one row each: click to talk to one (it opens the chat column).
    private var buddies: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text("Review buddies").uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.textFaint)
                .padding(.horizontal, 12).padding(.top, 8).padding(.bottom, 2)
            ForEach(config.allBuddies) { b in
                let on = config.activeBuddy == b.id
                Button {
                    store.updateReview(board.id) { $0.activeBuddy = b.id; $0.chatHidden = nil }
                } label: {
                    HStack(spacing: 6) {
                        Text(b.emoji)
                        Text(b.name).lineLimit(1)
                        Spacer()
                        Text(b.prs.isEmpty ? "" : "\(b.prs.count) PR\(b.prs.count == 1 ? "" : "s")").uiFont(.caption).foregroundStyle(Theme.textFaint)
                    }
                    .uiFont(.callout)
                    .padding(.horizontal, 10).padding(.vertical, 5)
                    .background(RoundedRectangle(cornerRadius: 6).fill(on ? Theme.card : .clear))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .padding(.horizontal, 6)
                .help("Talk to \(b.name)")
            }
            Rectangle().fill(Theme.hairline).frame(height: 1).padding(.top, 6)
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                Text("Pull requests").uiFont(size: 13, weight: .semibold)
                Text("\(model.visibleQueue(config: config).count)").uiFont(.caption).foregroundStyle(Theme.textFaint)
                Spacer()
                if model.loadingQueue { ProgressView().controlSize(.mini) }
                Button { Task { await model.refreshQueue(config: config, force: true) } } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .help("Read the queue again")
                Button { addOpen = true } label: { Image(systemName: "plus") }.help("Add a PR by its link")
                Button { settingsOpen = true } label: { Image(systemName: "slider.horizontal.3") }.help("What this board searches for")
            }
            .buttonStyle(.borderless)
            .padding(.horizontal, 12).padding(.vertical, 9)
            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass").foregroundStyle(Theme.textFaint)
                TextField("Search pull requests", text: $search).textFieldStyle(.plain)
            }
            .uiFont(.callout)
            .padding(.horizontal, 8).padding(.vertical, 5)
            .background(RoundedRectangle(cornerRadius: 6).fill(Theme.card))
            .padding(.horizontal, 10).padding(.bottom, 8)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if let e = model.queueError {
                Label(e, systemImage: "exclamationmark.triangle.fill")
                    .uiFont(.caption).foregroundStyle(Theme.amber).lineLimit(4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(10)
            }
            if !config.allBuddies.isEmpty { buddies }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(repoGroups, id: \.repo) { group in
                        PRRepoHeader(board: board, repo: group.repo, count: group.rows.count,
                                     collapsed: collapsed.contains(group.repo)) {
                            if collapsed.contains(group.repo) { collapsed.remove(group.repo) } else { collapsed.insert(group.repo) }
                        }
                        if !collapsed.contains(group.repo) {
                            ForEach(group.rows) { pr in
                                PRQueueRow(board: board, pr: pr, isSelected: pr.key == selected)
                            }
                        }
                    }
                    if let hidden = config.hiddenRepos, !hidden.isEmpty {
                        Button("\(hidden.count) hidden repo\(hidden.count == 1 ? "" : "s"): show again") {
                            store.updateReview(board.id) { $0.hiddenRepos = nil }
                        }
                        .buttonStyle(.borderless).uiFont(.caption).foregroundStyle(Theme.textDim)
                        .padding(.horizontal, 12).padding(.top, 12)
                    }
                }
                .padding(.bottom, 12)
            }
        }
        .background(Theme.sidebar)
    }
}

/// A repo's heading in the queue: click to fold it, the eye to hide the whole repo.
private struct PRRepoHeader: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var repo: String
    var count: Int
    var collapsed: Bool
    var toggle: () -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: "chevron.right").uiFont(size: 9, weight: .bold).rotationEffect(.degrees(collapsed ? 0 : 90))
            Text(repo).uiFont(size: 11.5, weight: .semibold).lineLimit(1)
            Text("\(count)").uiFont(size: 11).foregroundStyle(Theme.textFaint)
            Spacer()
            if hovering {
                Button {
                    store.updateReview(board.id) { $0.hiddenRepos = ($0.hiddenRepos ?? []) + [repo] }
                } label: { Image(systemName: "eye.slash") }
                    .buttonStyle(.borderless).help("Hide \(repo) from the queue")
            }
        }
        .foregroundStyle(Theme.textDim)
        .padding(.horizontal, 12).padding(.top, 12).padding(.bottom, 4)
        .contentShape(Rectangle())
        .onTapGesture(perform: toggle)
        .onHover { hovering = $0 }
        .contextMenu {
            Button("Hide \(repo)") { store.updateReview(board.id) { $0.hiddenRepos = ($0.hiddenRepos ?? []) + [repo] } }
        }
    }
}

/// A small label chip in a queue row, in the label's own GitHub color.
private struct PRLabelChip: View {
    var text: String
    var tint: Color
    var body: some View {
        Text(text).uiFont(size: 10, weight: .medium).lineLimit(1)
            .foregroundStyle(tint)
            .padding(.horizontal, 6).padding(.vertical, 1)
            .background(Capsule().fill(tint.opacity(0.16)))
    }
}

private struct PRQueueRow: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var pr: PRSummary
    var isSelected: Bool
    @State private var hovering = false

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            PRAvatar(person: pr.author, size: 22).padding(.top, 1)
            VStack(alignment: .leading, spacing: 3) {
                Text(pr.title).uiFont(size: 12.5, weight: .medium).lineLimit(2).multilineTextAlignment(.leading)
                HStack(spacing: 6) {
                    Text("\(pr.key.name) #\(pr.key.number)").lineLimit(1)
                    Spacer(minLength: 0)
                    if (board.review ?? PRReviewConfig()).hasChat(pr.key) {
                        Image(systemName: "bubble.left.fill").foregroundStyle(Theme.accent).help("You have a chat about this PR")
                    }
                    if pr.viewerReviewed { Label("Reviewed", systemImage: "checkmark").labelStyle(.titleAndIcon) }
                    if pr.comments > 0 {
                        Label("\(pr.comments)", systemImage: "text.bubble").labelStyle(.titleAndIcon)
                    }
                    if let ci = pr.ci {
                        Image(systemName: ci == "SUCCESS" ? "checkmark.circle.fill" : ci == "PENDING" ? "clock.fill" : "xmark.circle.fill")
                            .foregroundStyle(PRStyle.ciColor(ci))
                            .help("CI: \(ci.lowercased())")
                    }
                    if pr.reviewDecision == "APPROVED" {
                        Image(systemName: "hand.thumbsup.fill").foregroundStyle(Theme.green).help("Approved")
                    } else if pr.reviewDecision == "CHANGES_REQUESTED" {
                        Image(systemName: "exclamationmark.circle.fill").foregroundStyle(Theme.red).help("Changes requested")
                    }
                }
                .uiFont(size: 11).foregroundStyle(Theme.textDim)
                if pr.isDraft || !pr.labels.isEmpty {
                    HStack(spacing: 4) {
                        if pr.isDraft { PRLabelChip(text: "Draft", tint: Theme.textDim) }
                        ForEach(pr.labels.prefix(3), id: \.name) { PRLabelChip(text: $0.name, tint: PRStyle.color(hex: $0.colorHex)) }
                        if pr.labels.count > 3 { Text("+\(pr.labels.count - 3)").uiFont(size: 10).foregroundStyle(Theme.textFaint) }
                    }
                }
            }
        }
        .opacity(pr.viewerReviewed && !isSelected ? 0.45 : 1)
        .padding(.horizontal, 10).padding(.vertical, 7)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 7).fill(isSelected ? Theme.sidebarRowSelected : hovering ? Theme.sidebarRowHover : .clear))
        .padding(.horizontal, 6)
        .contentShape(Rectangle())
        .modifier(MateMentionHint(active: true, cornerRadius: 7))
        .onHover { hovering = $0 }
        .onTapGesture {
            if PRMention.ifCommandHeld(pr.key.url, board: board, store: store) { return }
            store.updateReview(board.id) { $0.selected = pr.key }
        }
        .contextMenu {
            Button("Open on GitHub") { if let u = URL(string: pr.key.url) { NSWorkspace.shared.open(u) } }
            Button("Copy Link") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(pr.key.url, forType: .string)
            }
            Divider()
            Button("Hide from Queue") {
                store.updateReview(board.id) {
                    $0.hidden = ($0.hidden ?? []) + [pr.key]
                    $0.pinned.removeAll { $0 == pr.key }
                    if $0.selected == pr.key { $0.selected = nil }
                }
            }
        }
    }
}

// MARK: Sheets

private struct PRAddSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var board: Board
    var model: PRReviewModel
    @State private var text = ""

    private var key: PRKey? { PRKey(text) }
    private var cardKeys: [PRKey] {
        let have = Set((board.review?.pinned ?? []).map(\.id))
        return Board.cardPRKeys(store.cards(in: board.id)).filter { !have.contains($0.id) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            SheetHeader(title: "Add a Pull Request", systemImage: "arrow.triangle.pull",
                        subtitle: "Paste a GitHub PR link (or owner/repo#123). It joins the queue even when no search finds it.")
            TextField("https://github.com/owner/repo/pull/123", text: $text)
                .textFieldStyle(.roundedBorder)
                .onSubmit(add)
            if !text.isEmpty, key == nil {
                Text("That isn't a pull request link.").uiFont(.caption).foregroundStyle(Theme.amber)
            }
            if !cardKeys.isEmpty {
                Button("Add the \(cardKeys.count) PR\(cardKeys.count == 1 ? "" : "s") this board's cards opened") {
                    store.updateReview(board.id) { $0.pinned += cardKeys }
                    dismiss()
                }
            }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Add", action: add).keyboardShortcut(.defaultAction).disabled(key == nil)
            }
        }
        .padding(20)
        .frame(width: 460)
    }

    private func add() {
        guard let key else { return }
        store.updateReview(board.id) {
            if !$0.pinned.contains(key) { $0.pinned.append(key) }
            $0.hidden?.removeAll { $0 == key }
            $0.selected = key
        }
        dismiss()
    }
}

private struct PRReviewSettingsSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var boardID: UUID
    @State private var queries = ""
    @State private var showsOwn = false
    @State private var actions: [ReviewAction] = []
    @State private var loaded = false
    @State private var confirmOff = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetHeader(title: "Review Board Settings", systemImage: "slider.horizontal.3",
                        subtitle: "What fills this board's queue, and the buttons in the review bar.")
            VStack(alignment: .leading, spacing: 4) {
                Text("Searches").uiFont(size: 12, weight: .semibold)
                Text("One GitHub search per line, in the pull request search syntax (is:pr is added for you). "
                     + "For example: review-requested:@me, repo:owner/name label:needs-review.")
                    .uiFont(.caption).foregroundStyle(Theme.textDim)
                TextEditor(text: $queries)
                    .font(.system(size: 12, design: .monospaced))
                    .frame(height: 84)
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairlineStrong))
            }
            Toggle("Also show PRs I wrote when a search finds them", isOn: $showsOwn)
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("Review bar buttons").uiFont(size: 12, weight: .semibold)
                    Spacer()
                    Button { actions.append(ReviewAction(title: "", symbol: nil, command: "")) } label: { Label("Add", systemImage: "plus") }
                        .buttonStyle(.borderless)
                }
                Text("A button runs a shell command for the open PR. {url}, {number} and {repo} are filled in and quoted.")
                    .uiFont(.caption).foregroundStyle(Theme.textDim)
                ForEach($actions) { $a in
                    HStack {
                        TextField("Label", text: $a.title).frame(width: 120)
                        TextField("gh pr review {number} --repo {repo} --approve", text: $a.command)
                            .font(.system(size: 12, design: .monospaced))
                        Button { actions.removeAll { $0.id == a.id } } label: { Image(systemName: "trash") }
                            .buttonStyle(.borderless)
                    }
                    .textFieldStyle(.roundedBorder)
                }
            }
            if let hidden = store.board(boardID)?.review?.hidden, !hidden.isEmpty {
                Button("Show \(hidden.count) hidden PR\(hidden.count == 1 ? "" : "s") again") {
                    store.updateReview(boardID) { $0.hidden = nil }
                }
            }
            Divider()
            HStack {
                Button("Stop Using as a Review Board…", role: .destructive) { confirmOff = true }
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Save") { save() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 620)
        .onAppear {
            guard !loaded, let r = store.board(boardID)?.review else { return }
            queries = r.queries.joined(separator: "\n")
            actions = r.actions ?? []
            showsOwn = r.showsOwn == true
            loaded = true
        }
        .confirmationDialog("Turn this back into a regular board?", isPresented: $confirmOff) {
            Button("Stop Using as a Review Board", role: .destructive) {
                store.setReviewBoard(boardID, enabled: false)
                dismiss()
            }
        } message: {
            Text("The board's cards are untouched. Your PR list, searches and buttons are forgotten.")
        }
    }

    private func save() {
        let list = queries.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        let kept = actions.filter { !$0.title.trimmingCharacters(in: .whitespaces).isEmpty && !$0.command.trimmingCharacters(in: .whitespaces).isEmpty }
        store.updateReview(boardID) {
            $0.queries = list.isEmpty ? PRReviewConfig.defaultQueries : list
            $0.actions = kept.isEmpty ? nil : kept
            $0.showsOwn = showsOwn ? true : nil
        }
        dismiss()
    }
}
