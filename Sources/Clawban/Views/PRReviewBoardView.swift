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
    var initialTab: PRDetailView.Tab = .conversation
    var initialStripOpen: Bool = false
    var initialReviewOpen: Bool = false
    var initialComposingLine: Int? = nil
    @State private var model: PRReviewModel
    @State private var addOpen = false
    /// How wide the chat column is: dragged by its left edge, kept between launches.
    @AppStorage("review.chatWidth") private var chatWidth = 400.0
    @State private var dragStartWidth: Double?
    @State private var totalWidth: CGFloat = 0
    @State private var settingsOpen = false

    init(
        board: Board,
        openBoardSettings: @escaping () -> Void = {},
        initialTab: PRDetailView.Tab = .conversation,
        initialStripOpen: Bool = false,
        initialReviewOpen: Bool = false,
        initialComposingLine: Int? = nil
    ) {
        self.board = board
        self.openBoardSettings = openBoardSettings
        self.initialTab = initialTab
        self.initialStripOpen = initialStripOpen
        self.initialReviewOpen = initialReviewOpen
        self.initialComposingLine = initialComposingLine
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
                PRDetailView(
                    board: board,
                    key: key,
                    model: model,
                    initialTab: initialTab,
                    initialStripOpen: initialStripOpen,
                    initialReviewOpen: initialReviewOpen,
                    initialComposingLine: initialComposingLine
                )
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
            // The queue is read again every 45 seconds while the board is on screen.
            while !Task.isCancelled {
                await model.refreshQueue(config: store.board(board.id)?.review ?? config)
                markSeen()
                // The PR on show stays put when the queue reorders: the first one is picked once.
                if store.board(board.id)?.review?.selected == nil, let first = model.visibleQueue(config: config).first {
                    store.updateReview(board.id) { $0.selected = first.key }
                }
                try? await Task.sleep(for: .seconds(45))
            }
        }
        .onChange(of: config.queries) { Task { await model.refreshQueue(config: config, force: true) } }
        .onChange(of: config.pinned) { Task { await model.refreshQueue(config: config, force: true) } }
        .sheet(isPresented: $addOpen) { PRAddSheet(board: board, model: model) }
        .sheet(isPresented: $settingsOpen) { PRReviewSettingsSheet(boardID: board.id) }
    }

    /// The first read counts everything as seen (nothing starts out flagged); afterwards the PR on show is kept seen.
    private func markSeen() {
        let queue = model.visibleQueue(config: config)
        guard model.queueLoaded, !queue.isEmpty else { return }
        store.updateReview(board.id) { r in
            if r.seen == nil { r.seen = Dictionary(uniqueKeysWithValues: queue.map { ($0.id, $0.updatedAt ?? .now) }) }
            else if let sel = r.selected, let pr = queue.first(where: { $0.key == sel }) { r.seen?[pr.id] = pr.updatedAt ?? .now }
        }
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
                Text("Reading your pull requests…")
                    .dsFont(.body)
                    .foregroundStyle(Theme.textDim)
            } else {
                Image(systemName: "arrow.triangle.pull")
                    .uiFont(size: 28)
                    .foregroundStyle(Theme.textFaint)
                Text("No pull requests to review")
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                Text("Add one by its link, or change what this board searches for.")
                    .dsFont(.body)
                    .foregroundStyle(Theme.textDim)
                HStack(spacing: 8) {
                    Button("Add a PR…") { addOpen = true }
                        .buttonStyle(ActionButtonStyle(tier: .primary))
                    Button("Search Settings…") { settingsOpen = true }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
                .padding(.top, 2)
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
    private var collapsed: Set<String> { Set(config.collapsedRepos ?? []) }

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }

    /// The shown PRs by repo (the user's order first, then A to Z); inside a repo: not reviewed first, then by section, then
    /// the newest. Nothing you do in the list (opening a PR, starting a chat) reorders it: updated PRs are only flagged.
    private var repoGroups: [(repo: String, rows: [PRSummary])] {
        let order = PRQueueSection.allCases
        let byRepo = Dictionary(grouping: shown, by: { $0.key.repo })
        return config.orderedRepos(Array(byRepo.keys)).map { repo in
            (repo, (byRepo[repo] ?? []).sorted {
                let a = order.firstIndex(of: PRQueueSection.of($0)) ?? 0, b = order.firstIndex(of: PRQueueSection.of($1)) ?? 0
                if $0.viewerReviewed != $1.viewerReviewed { return !$0.viewerReviewed }
                return a != b ? a < b : ($0.updatedAt ?? .distantPast) > ($1.updatedAt ?? .distantPast)
            })
        }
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
            Text("REVIEW BUDDIES")
                .dsFont(.micro)
                .tracking(0.5)
                .foregroundStyle(Theme.textFaint)
                .padding(.horizontal, 12).padding(.top, 8).padding(.bottom, 2)
            ForEach(config.liveBuddies) { b in
                let on = config.activeBuddy == b.id
                Button {
                    store.updateReview(board.id) { $0.activeBuddy = b.id; $0.chatHidden = nil }
                } label: {
                    HStack(spacing: 6) {
                        Text(b.emoji)
                        Text(b.name)
                            .dsFont(.body, weight: on ? .semibold : .regular)
                            .foregroundStyle(Theme.text)
                            .lineLimit(1)
                        Spacer()
                        if !b.prs.isEmpty {
                            Text(verbatim: "\(b.prs.count) PR\(b.prs.count == 1 ? "" : "s")")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textFaint)
                        }
                    }
                    .padding(.horizontal, 8).padding(.vertical, 5)
                    .background(on ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                    .overlay(
                        RoundedRectangle(cornerRadius: DS.Radius.md)
                            .strokeBorder(on ? Theme.selectionBorder : .clear, lineWidth: 1)
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .padding(.horizontal, 6)
                .help("Talk to \(b.name)")
            }
            if !config.retiredBuddies.isEmpty {
                DisclosureGroup("Retired (\(config.retiredBuddies.count))") {
                    ForEach(config.retiredBuddies) { b in
                        HStack {
                            Text(b.title).dsFont(.meta).lineLimit(1)
                            Spacer()
                            Button("Bring Back") {
                                store.updateReview(board.id) { r in
                                    if let i = r.buddies?.firstIndex(where: { $0.id == b.id }) { r.buddies?[i].retiredAt = nil }
                                }
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                        }
                        .foregroundStyle(Theme.textDim)
                    }
                }
                .dsFont(.meta).foregroundStyle(Theme.textFaint)
                .padding(.horizontal, 12).padding(.top, 4)
            }
            Rectangle().fill(Theme.hairline).frame(height: 1).padding(.top, 6)
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            WorkspaceHeader {
                HStack(spacing: 6) {
                    Text("Pull requests")
                        .dsFont(.title)
                        .foregroundStyle(Theme.text)
                    MonoBadge(text: "\(model.visibleQueue(config: config).count)")
                }
            } trailing: {
                HStack(spacing: 2) {
                    if model.loadingQueue {
                        Spinner(color: Theme.textDim, size: 10)
                            .padding(.trailing, 4)
                    }
                    Button { Task { await model.refreshQueue(config: config, force: true) } } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .help("Read the queue again")
                    Button { addOpen = true } label: { Image(systemName: "plus") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                        .help("Add a PR by its link")
                    Button { settingsOpen = true } label: { Image(systemName: "slider.horizontal.3") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                        .help("What this board searches for")
                }
            }

            HStack(spacing: 5) {
                Image(systemName: "magnifyingglass")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.textFaint)
                TextField("Search pull requests", text: $search)
                    .textFieldStyle(.plain)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.text)
                if !search.isEmpty {
                    Button { search = "" } label: {
                        Image(systemName: "xmark.circle.fill")
                            .dsFont(.micro)
                            .foregroundStyle(Theme.textFaint)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 8).padding(.vertical, 5)
            .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
            .padding(.horizontal, 8).padding(.vertical, 7)

            Rectangle().fill(Theme.hairline).frame(height: 1)
            if let e = model.queueError {
                Label(e, systemImage: "exclamationmark.triangle.fill")
                    .dsFont(.meta).foregroundStyle(Theme.amberText).lineLimit(4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(10)
            }
            if !config.allBuddies.isEmpty { buddies }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(repoGroups, id: \.repo) { group in
                        PRRepoHeader(board: board, repo: group.repo, count: group.rows.count,
                                     updated: group.rows.filter { config.isUpdated($0) }.count,
                                     shownRepos: repoGroups.map(\.repo),
                                     collapsed: collapsed.contains(group.repo)) {
                            store.updateReview(board.id) { r in
                                var set = Set(r.collapsedRepos ?? [])
                                if set.contains(group.repo) { set.remove(group.repo) } else { set.insert(group.repo) }
                                r.collapsedRepos = set.isEmpty ? nil : set.sorted()
                            }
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
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .padding(.horizontal, 10).padding(.top, 12)
                    }
                }
                .padding(.bottom, 12)
            }
        }
        .background(Theme.sidebar)
    }
}

/// A repo's flat Linear group heading in the queue: click to fold it, the eye to hide the whole repo.
private struct PRRepoHeader: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var repo: String
    var count: Int
    var updated = 0
    /// The repos as the queue shows them now, top to bottom: a drag rewrites the order from this.
    var shownRepos: [String] = []
    var collapsed: Bool
    var toggle: () -> Void
    @State private var hovering = false
    @State private var dropTarget = false

    /// `dragged` lands just above this repo. The whole shown order is saved, so the rest stay where they are.
    private func drop(_ dragged: String) {
        guard dragged != repo, shownRepos.contains(dragged) else { return }
        let list = PRReviewConfig.moving(dragged, before: repo, in: shownRepos)
        store.updateReview(board.id) { $0.repoOrder = list }
    }

    private func move(_ change: (inout [String]) -> Void) {
        store.updateReview(board.id) { r in
            var list = r.repoOrder ?? []
            change(&list)
            r.repoOrder = list.isEmpty ? nil : list
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 5) {
                Image(systemName: "chevron.right")
                    .dsFont(.micro, weight: .bold)
                    .foregroundStyle(Theme.textFaint)
                    .rotationEffect(.degrees(collapsed ? 0 : 90))
                    .frame(width: 10)
                Text(repo)
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
                if updated > 0 {
                    Text(verbatim: "\(updated) new")
                        .dsFont(.mono, weight: .semibold)
                        .foregroundStyle(Theme.accent)
                }
                Spacer(minLength: 4)
                if hovering {
                    Button {
                        store.updateReview(board.id) { $0.hiddenRepos = ($0.hiddenRepos ?? []) + [repo] }
                    } label: { Image(systemName: "eye.slash") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                        .help("Hide \(repo) from the queue")
                }
                Text(verbatim: "\(count)")
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textFaint)
            }
            .padding(.horizontal, 10).padding(.top, 10).padding(.bottom, 5)
            Rectangle().fill(Theme.hairline).frame(height: 0.5).padding(.horizontal, 8)
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: toggle)
        .onHover { hovering = $0 }
        .overlay(alignment: .top) {
            if dropTarget { Rectangle().fill(Theme.accent).frame(height: 2).padding(.horizontal, 8) }
        }
        .draggable(repo) {
            Text(repo)
                .dsFont(.meta, weight: .semibold)
                .padding(.horizontal, 10).padding(.vertical, 5)
                .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        }
        .dropDestination(for: String.self) { items, _ in
            guard let first = items.first else { return false }
            drop(first)
            return true
        } isTargeted: { dropTarget = $0 }
        .help("Drag to move this repo")
        .contextMenu {
            Button("Move to Top") { move { $0.removeAll { $0 == repo }; $0.insert(repo, at: 0) } }
            if let order = board.review?.repoOrder, order.contains(repo) {
                if let i = order.firstIndex(of: repo), i > 0 {
                    Button("Move Up") { move { $0.swapAt(i, i - 1) } }
                }
                if let i = order.firstIndex(of: repo), i < order.count - 1 {
                    Button("Move Down") { move { $0.swapAt(i, i + 1) } }
                }
                Button("Reset Repo Order to A to Z") { move { $0.removeAll() } }
            }
            Divider()
            Button("Hide \(repo)") { store.updateReview(board.id) { $0.hiddenRepos = ($0.hiddenRepos ?? []) + [repo] } }
        }
    }
}

enum PRTimeAgo {
    /// "now", "5m ago", "3h ago", "2d ago", then the date, as in the Claude Code session list.
    static func short(_ date: Date?, now: Date = .now) -> String? {
        guard let date else { return nil }
        let s = Int(now.timeIntervalSince(date))
        if s < 60 { return "now" }
        if s < 3600 { return "\(s / 60)m ago" }
        if s < 86400 { return "\(s / 3600)h ago" }
        if s < 7 * 86400 { return "\(s / 86400)d ago" }
        return date.formatted(.dateTime.month(.abbreviated).day())
    }

    /// Dense tabular age for queue rows: "now", "2m", "3h", "4d", or abbreviated date.
    static func compact(_ date: Date?, now: Date = .now) -> String? {
        guard let date else { return nil }
        let s = Int(now.timeIntervalSince(date))
        if s < 60 { return "now" }
        if s < 3600 { return "\(s / 60)m" }
        if s < 86400 { return "\(s / 3600)h" }
        if s < 7 * 86400 { return "\(s / 86400)d" }
        return date.formatted(.dateTime.month(.abbreviated).day())
    }
}

private struct PRQueueRow: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var pr: PRSummary
    var isSelected: Bool
    @State private var hovering = false
    @AppStorage(ReviewBots.storageKey) private var botsRaw = ReviewBots.defaultRaw
    private var updated: Bool { (board.review ?? PRReviewConfig()).isUpdated(pr) }
    private var botThreads: Int { ReviewBots.unresolved(pr, bots: ReviewBots.decode(botsRaw)) }
    private var hasChat: Bool { (board.review ?? PRReviewConfig()).hasChat(pr.key) }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                if updated {
                    StatusDot(color: Theme.accent, size: 6)
                        .help("Updated since you last looked")
                }
                Text(pr.title)
                    .dsFont(.body, weight: updated || isSelected ? .semibold : .medium)
                    .foregroundStyle(Theme.text)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
            }

            HStack(spacing: 5) {
                PRStateIcon(state: PRStyle.prState(pr), size: 10)
                Text(verbatim: "#\(pr.key.number)")
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
                    .fixedSize()
                if let login = pr.author?.login {
                    Text(login)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                        .lineLimit(1)
                }
                Spacer(minLength: 4)
                HStack(spacing: 4) {
                    if pr.state == "OPEN", let ci = pr.ci {
                        let ciGlyph = ci == "SUCCESS" ? "✓" : (ci == "PENDING" || ci == "EXPECTED") ? "⋯" : "✗"
                        Text(verbatim: ciGlyph)
                            .foregroundStyle(PRStyle.ciTextColor(ci))
                            .help("CI: \(ci.lowercased())")
                    }
                    if botThreads > 0 {
                        Text(verbatim: "✗\(botThreads)")
                            .foregroundStyle(Theme.amberText)
                            .help("\(botThreads) unresolved thread\(botThreads == 1 ? "" : "s") from \(ReviewBots.decode(botsRaw).sorted().map(ReviewBots.name).joined(separator: ", "))")
                    }
                    if pr.comments > 0 {
                        HStack(spacing: 2) {
                            Image(systemName: "text.bubble").dsFont(.micro)
                            Text(verbatim: "\(pr.comments)")
                        }
                        .foregroundStyle(Theme.textFaint)
                    }
                    if let ago = PRTimeAgo.compact(pr.updatedAt) {
                        if pr.ci != nil || botThreads > 0 || pr.comments > 0 {
                            Text("·").foregroundStyle(Theme.textFaint)
                        }
                        Text(verbatim: ago)
                            .foregroundStyle(Theme.textFaint)
                            .help("Last updated \(pr.updatedAt?.formatted() ?? "")")
                    }
                    if hasChat {
                        Image(systemName: "bubble.left.fill")
                            .dsFont(.micro)
                            .foregroundStyle(Theme.accent)
                            .help("You have a chat about this PR")
                    }
                }
                .dsFont(.mono)
                .fixedSize()
            }

            if hasMetaChips {
                HStack(spacing: 4) {
                    if pr.isDraft {
                        PRPill(text: "Draft", symbol: nil, tint: Theme.textDim, filled: false)
                    }
                    if pr.reviewDecision == "APPROVED" {
                        PRPill(text: "Approved", symbol: "checkmark", tint: Theme.green, filled: false)
                    } else if pr.reviewDecision == "CHANGES_REQUESTED" {
                        PRPill(text: "Changes", symbol: "exclamationmark", tint: Theme.redText, filled: false)
                    } else if pr.viewerReviewed {
                        PRPill(text: "Reviewed", symbol: "checkmark", tint: Theme.textDim, filled: false)
                    }
                    ForEach(pr.labels.prefix(2), id: \.name) {
                        PRPill(text: $0.name, symbol: nil, tint: PRStyle.color(hex: $0.colorHex), filled: false)
                    }
                    if pr.labels.count > 2 {
                        Text(verbatim: "+\(pr.labels.count - 2)")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textFaint)
                    }
                }
                .lineLimit(1)
            }
        }
        .opacity(pr.viewerReviewed && !isSelected ? 0.62 : 1)
        .padding(.horizontal, 9).padding(.vertical, 7)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(isSelected ? Theme.selectionFill : hovering ? Theme.ink.opacity(0.04) : .clear,
                    in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.md)
                .strokeBorder(isSelected ? Theme.selectionBorder : .clear, lineWidth: 1)
        )
        .padding(.horizontal, 6).padding(.vertical, 1)
        .contentShape(Rectangle())
        .modifier(MateMentionHint(active: true, cornerRadius: DS.Radius.md))
        .onHover { hovering = $0 }
        .onTapGesture {
            if PRMention.ifCommandHeld(pr.key.url, board: board, store: store) { return }
            store.updateReview(board.id) {
                $0.selected = pr.key
                $0.seen = ($0.seen ?? [:]).merging([pr.id: pr.updatedAt ?? .now]) { $1 }
            }
        }
        .contextMenu {
            Button("Open on GitHub") { PRActions.openOnGitHub(pr.key.url) }
            Button("Copy Link") { PRActions.copy(pr.key.url) }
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

    private var hasMetaChips: Bool {
        pr.isDraft || pr.reviewDecision == "APPROVED" || pr.reviewDecision == "CHANGES_REQUESTED"
            || pr.viewerReviewed || !pr.labels.isEmpty
    }
}

// MARK: Sheets

private struct PRAddSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var board: Board
    var model: PRReviewModel
    @State private var text = ""
    @State private var resolving = false
    @State private var resolveError: String?

    private var key: PRKey? { PRKey(text) }
    private var linearReview: Bool { key == nil && LinearReviewRef.slug(text) != nil }
    private var cardKeys: [PRKey] {
        let have = Set((board.review?.pinned ?? []).map(\.id))
        return Board.cardPRKeys(store.cards(in: board.id)).filter { !have.contains($0.id) }
    }

    var body: some View {
        SheetChrome(
            title: "Add a Pull Request",
            systemImage: "arrow.triangle.pull",
            subtitle: "Paste a GitHub PR link (or owner/repo#123), or a Linear review link. It joins the queue even when no search finds it.",
            onCancel: { dismiss() },
            primaryTitle: "Add",
            primaryDisabled: (key == nil && !linearReview) || resolving,
            onPrimary: add
        ) {
            VStack(alignment: .leading, spacing: 10) {
                TextField("https://github.com/owner/repo/pull/123", text: $text)
                    .dsFont(.mono)
                    .panelField()
                    .onSubmit(add)
                if let e = resolveError {
                    Text(e).dsFont(.meta).foregroundStyle(Theme.amberText)
                }
                if !text.isEmpty, key == nil, !linearReview {
                    Text("That isn't a pull request link.").dsFont(.meta).foregroundStyle(Theme.amberText)
                }
                if !cardKeys.isEmpty {
                    Button("Add the \(cardKeys.count) PR\(cardKeys.count == 1 ? "" : "s") this board's cards opened") {
                        store.updateReview(board.id) { $0.pinned += cardKeys }
                        dismiss()
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
            }
            .padding(16)
        } footerLeading: {
            if resolving { ProgressView().controlSize(.small) }
        }
        .frame(minWidth: 460, idealWidth: 460, minHeight: 220)
    }

    private func add() {
        resolveError = nil
        if let key { finish(key); return }
        guard linearReview else { return }
        resolving = true
        let link = text
        Task {
            defer { resolving = false }
            do { finish(try await PRReviewClient.resolveLinearReview(url: link, gh: model.gh)) }
            catch { resolveError = error.localizedDescription }
        }
    }

    private func finish(_ key: PRKey) {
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
    @AppStorage(ReviewBots.storageKey) private var botsRaw = ReviewBots.defaultRaw

    var body: some View {
        SheetChrome(
            title: "Review Board Settings",
            systemImage: "slider.horizontal.3",
            subtitle: "What fills this board's queue, and the buttons in the review bar.",
            onCancel: { dismiss() },
            primaryTitle: "Save",
            onPrimary: save
        ) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    VStack(alignment: .leading, spacing: 5) {
                        Text("Searches").dsFont(.meta, weight: .semibold).foregroundStyle(Theme.text)
                        Text("One GitHub search per line, in the pull request search syntax (is:pr is added for you). "
                             + "For example: review-requested:@me, repo:owner/name label:needs-review.")
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                        TextEditor(text: $queries)
                            .dsFont(.mono)
                            .frame(height: 84)
                            .scrollContentBackground(.hidden)
                            .padding(6)
                            .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong))
                    }

                    Toggle("Also show PRs I wrote when a search finds them", isOn: $showsOwn)
                        .dsFont(.body)

                    VStack(alignment: .leading, spacing: 5) {
                        Text("Flag unresolved comments from").dsFont(.meta, weight: .semibold).foregroundStyle(Theme.text)
                        FlowLayout(spacing: 6) {
                            ForEach(ReviewBots.known, id: \.login) { bot in
                                let on = ReviewBots.decode(botsRaw).contains(bot.login)
                                Button(bot.name) { botsRaw = ReviewBots.toggled(botsRaw, bot.login) }
                                    .buttonStyle(ActionButtonStyle(tier: .secondary, tint: on ? Theme.accent : nil, isSelected: on))
                            }
                        }
                        Text("A count shows on each PR in the queue that has unresolved threads these bots opened.")
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("Review bar buttons").dsFont(.meta, weight: .semibold).foregroundStyle(Theme.text)
                            Spacer()
                            Button { actions.append(ReviewAction(title: "", symbol: nil, command: "")) } label: {
                                Label("Add", systemImage: "plus")
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                        }
                        Text("A button runs a shell command for the open PR, in your login shell, and shows how it went. "
                             + "Shared by every PR board on this Mac. Fill-ins (quoted for you): "
                             + ReviewAction.placeholderHelp.map(\.token).joined(separator: " ")
                             + ", or $PR_URL $PR_NUMBER $REPO $OWNER $REPO_NAME $HEAD_BRANCH $BASE_BRANCH $PR_TITLE.")
                            .dsFont(.meta).foregroundStyle(Theme.textDim)
                        ForEach($actions) { $a in
                            HStack(spacing: 6) {
                                Menu {
                                    ForEach(ReviewAction.iconChoices, id: \.self) { name in
                                        Button { a.symbol = name } label: { Label(name, systemImage: name) }
                                    }
                                } label: {
                                    Image(systemName: ReviewAction.symbol(a.symbol))
                                }
                                .menuStyle(.button)
                                .buttonStyle(ActionButtonStyle(tier: .icon))
                                .menuIndicator(.hidden)
                                .fixedSize()

                                TextField("Label", text: $a.title)
                                    .dsFont(.body)
                                    .panelField()
                                    .frame(width: 120)
                                TextField("gh pr review {number} --repo {repo} --approve", text: $a.command)
                                    .dsFont(.mono)
                                    .panelField()
                                Button { actions.removeAll { $0.id == a.id } } label: { Image(systemName: "trash") }
                                    .buttonStyle(ActionButtonStyle(tier: .icon))
                                    .help("Remove button")
                            }
                        }
                    }

                    if let hidden = store.board(boardID)?.review?.hidden, !hidden.isEmpty {
                        Button("Show \(hidden.count) hidden PR\(hidden.count == 1 ? "" : "s") again") {
                            store.updateReview(boardID) { $0.hidden = nil }
                        }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                    }
                }
                .padding(16)
            }
        } footerLeading: {
            Button("Stop Using as a Review Board…", role: .destructive) { confirmOff = true }
                .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.redText))
        }
        .frame(minWidth: 620, idealWidth: 620, minHeight: 460, idealHeight: 540)
        .onAppear {
            guard !loaded, let r = store.board(boardID)?.review else { return }
            queries = r.queries.joined(separator: "\n")
            actions = ReviewAction.effective(boardActions: r.actions)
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
        ReviewAction.save(kept)
        store.updateReview(boardID) {
            $0.queries = list.isEmpty ? PRReviewConfig.defaultQueries : list
            $0.actions = nil
            $0.showsOwn = showsOwn ? true : nil
        }
        dismiss()
    }
}
