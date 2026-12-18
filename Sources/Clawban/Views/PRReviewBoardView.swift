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
    func setReviewBoard(_ boardID: UUID, enabled: Bool) {
        guard var b = board(boardID) else { return }
        if enabled {
            guard b.review == nil else { return }
            var r = PRReviewConfig()
            // PRs the board's agents already opened are the first things to review.
            r.pinned = Board.cardPRKeys(cards(in: boardID))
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
        return model.visibleQueue(hidden: config.hidden).first?.key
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
                if config.showsChat {
                    Rectangle().fill(Theme.hairline).frame(width: 1)
                    PRChatPane(board: board, key: key, model: model, openBoardSettings: openBoardSettings)
                        .id(key.id)
                        .frame(width: 400)
                }
            } else {
                emptyState.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(Theme.canvas)
        .task(id: board.id) {
            // The queue is read again every minute while the board is on screen.
            while !Task.isCancelled {
                await model.refreshQueue(config: store.board(board.id)?.review ?? config)
                // The PR on show stays put when the queue reorders: the first one is picked once.
                if store.board(board.id)?.review?.selected == nil, let first = model.visibleQueue(hidden: config.hidden).first {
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

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }

    private var shown: [PRSummary] {
        let all = model.visibleQueue(hidden: config.hidden)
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
                        Text("\(b.prs.count) PR\(b.prs.count == 1 ? "" : "s")").uiFont(.caption).foregroundStyle(Theme.textFaint)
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
                Text("\(model.visibleQueue(hidden: config.hidden).count)").uiFont(.caption).foregroundStyle(Theme.textFaint)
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
                    ForEach(PRQueueSection.allCases) { section in
                        let rows = shown.filter { PRQueueSection.of($0) == section }
                        if !rows.isEmpty {
                            Text("\(section.rawValue)  \(rows.count)")
                                .uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.textFaint)
                                .padding(.horizontal, 12).padding(.top, 12).padding(.bottom, 4)
                            ForEach(rows) { pr in
                                PRQueueRow(board: board, pr: pr, isSelected: pr.key == selected)
                            }
                        }
                    }
                }
                .padding(.bottom, 12)
            }
        }
        .background(Theme.sidebar)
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
            }
        }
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
                     + "For example: review-requested:@me, author:@me, repo:owner/name label:needs-review.")
                    .uiFont(.caption).foregroundStyle(Theme.textDim)
                TextEditor(text: $queries)
                    .font(.system(size: 12, design: .monospaced))
                    .frame(height: 84)
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairlineStrong))
            }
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
        }
        dismiss()
    }
}
