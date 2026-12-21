import SwiftUI

/// Determines the single filled primary CTA in `PRReviewBar` so no two actions ever compete visually.
enum PRReviewPrimaryCTA: Equatable {
    case submitReview
    case merge
    case review
    case none

    static func isMergeBlocked(_ detail: PRDetail) -> Bool {
        detail.mergeState == "BLOCKED" || detail.mergeState == "BEHIND" || detail.mergeState == "DIRTY"
            || detail.mergeable == "CONFLICTING"
    }

    static func isReadyToMerge(_ detail: PRDetail) -> Bool {
        detail.isOpen
            && detail.summary.reviewDecision == "APPROVED"
            && detail.failing == 0
            && !isMergeBlocked(detail)
    }

    static func resolve(detail: PRDetail, reviewFormOpen: Bool, pendingDraftCount: Int) -> PRReviewPrimaryCTA {
        guard detail.isOpen else { return .none }
        if reviewFormOpen || pendingDraftCount > 0 { return .submitReview }
        if isReadyToMerge(detail) { return .merge }
        return .review
    }
}

/// One PR: 2-band header + collapsible Maple CI/meta strip, Conversation/Files tabs, and single-CTA review bar.
struct PRDetailView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.uiTextScale) private var textScale
    var board: Board
    var key: PRKey
    var model: PRReviewModel
    var initialComposingLine: Int? = nil
    @State private var tab: Tab
    @State private var stripOpen: Bool
    @State private var copiedLink = false
    private let initialReviewOpen: Bool

    enum Tab: String { case conversation = "Conversation", files = "Files" }

    init(
        board: Board,
        key: PRKey,
        model: PRReviewModel,
        initialTab: Tab = .conversation,
        initialStripOpen: Bool = false,
        initialReviewOpen: Bool = false,
        initialComposingLine: Int? = nil
    ) {
        self.board = board
        self.key = key
        self.model = model
        self.initialComposingLine = initialComposingLine
        self.initialReviewOpen = initialReviewOpen
        _tab = State(initialValue: initialTab)
        _stripOpen = State(initialValue: initialStripOpen)
    }

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }

    var body: some View {
        VStack(spacing: 0) {
            if let d = model.detail(key) {
                headerBandOne(d)
                headerBandTwo(d)
                mapleCIStrip(d)
                Rectangle().fill(Theme.hairline).frame(height: 1)
                switch tab {
                case .conversation: PRConversationView(board: board, key: key, detail: d, model: model, showFiles: { tab = .files })
                case .files: PRFilesView(board: board, key: key, detail: d, model: model, initialComposingLine: initialComposingLine)
                }
                Rectangle().fill(Theme.hairline).frame(height: 1)
                PRReviewBar(board: board, key: key, detail: d, model: model, initialReviewOpen: initialReviewOpen)
            } else if let e = model.detailErrors[key.id] {
                VStack(spacing: 10) {
                    Label(e, systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.body)
                        .foregroundStyle(Theme.amberText)
                    Button("Try Again") { Task { await model.loadDetail(key, force: true) } }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(Theme.canvas)
        .task(id: key.id) {
            await model.loadDetail(key, force: true)
            await model.loadFiles(key)
            // Checks move while the PR is open: read again every 20 seconds.
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(20))
                guard model.detail(key)?.isOpen ?? true else { continue }
                await model.loadDetail(key, force: true)
            }
        }
        .onChange(of: tab) { if tab == .files { Task { await model.loadFiles(key) } } }
        .onReceive(NotificationCenter.default.publisher(for: .showPRFile)) { note in
            guard let path = note.object as? String else { return }
            model.selectedFile[key.id] = path
            tab = .files
        }
    }

    // MARK: Band 1 (36pt WorkspaceHeader)

    private func headerBandOne(_ d: PRDetail) -> some View {
        let s = d.summary
        return WorkspaceHeader {
            HStack(spacing: 7) {
                PRStateIcon(state: PRStyle.prState(s), size: 12)
                Text(s.title)
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .textSelection(.enabled)
                    .help(s.title)
                Text(verbatim: "#\(s.key.number)")
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(Theme.textFaint)
                    .fixedSize()
            }
        } trailing: {
            HStack(spacing: 4) {
                if model.loadingDetail.contains(key.id) {
                    Spinner(color: Theme.textDim, size: 10)
                        .padding(.trailing, 2)
                }
                Button {
                    PRActions.copy(s.key.url)
                    copiedLink = true
                    Task { try? await Task.sleep(for: .seconds(1.2)); copiedLink = false }
                } label: {
                    Image(systemName: copiedLink ? "checkmark" : "link")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon, tint: copiedLink ? Theme.green : nil))
                .help("Copy the link")

                Button {
                    PRActions.openOnGitHub(s.key.url)
                } label: {
                    Image(systemName: "arrow.up.forward.square")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Open on GitHub")

                Button {
                    store.updateReview(board.id) { $0.chatHidden = $0.showsChat ? true : nil }
                } label: {
                    Image(systemName: "sidebar.right")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon, isSelected: config.showsChat))
                .help(config.showsChat ? "Hide the chat" : "Talk through this PR with T3")
            }
        }
    }

    // MARK: Band 2 (Compact meta + Conversation | Files tab toggle)

    private func headerBandTwo(_ d: PRDetail) -> some View {
        let s = d.summary
        let fileCount = model.files(key).isEmpty ? s.changedFiles : model.files(key).count
        return VStack(spacing: 0) {
            HStack(spacing: 7) {
                PRPill(text: PRStyle.stateText(s), symbol: nil, tint: PRStyle.stateColor(s), filled: false)
                PRAvatar(person: s.author, size: 16)
                Text(s.author?.login ?? "unknown")
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                    .fixedSize()
                HStack(spacing: 4) {
                    Text(verbatim: d.headRef)
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textDim)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1.5)
                        .background(Theme.ink.opacity(Theme.isDark ? 0.05 : 0.06), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.hairline, lineWidth: 0.5))
                    Image(systemName: "arrow.right")
                        .dsFont(.micro)
                        .foregroundStyle(Theme.textFaint)
                    Text(verbatim: d.baseRef)
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textDim)
                        .lineLimit(1)
                        .fixedSize()
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1.5)
                        .background(Theme.ink.opacity(Theme.isDark ? 0.05 : 0.06), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.hairline, lineWidth: 0.5))
                }
                if s.reviewDecision == "APPROVED" {
                    PRPill(text: "Approved", symbol: "checkmark", tint: Theme.green, filled: false)
                } else if s.reviewDecision == "CHANGES_REQUESTED" {
                    PRPill(text: "Changes", symbol: "exclamationmark", tint: Theme.redText, filled: false)
                }
                let updated = PRStyle.ago(s.updatedAt)
                if !updated.isEmpty {
                    Text(updated)
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .fixedSize()
                }
                Spacer(minLength: 8)
                tabToggle(fileCount: fileCount, additions: s.additions, deletions: s.deletions)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 4)
            .frame(minHeight: UIZoom.scaled(32, by: textScale))
            .background(Theme.canvas)

            Rectangle().fill(Theme.hairline).frame(height: 1)
        }
    }

    private func tabToggle(fileCount: Int, additions: Int, deletions: Int) -> some View {
        HStack(spacing: 2) {
            tabSegment(isActive: tab == .conversation) {
                tab = .conversation
            } label: {
                Text("Conversation")
                    .dsFont(.meta, weight: tab == .conversation ? .semibold : .medium)
                    .foregroundStyle(tab == .conversation ? Theme.text : Theme.textDim)
            }

            tabSegment(isActive: tab == .files) {
                tab = .files
            } label: {
                HStack(spacing: 4) {
                    Text("Files")
                        .dsFont(.meta, weight: tab == .files ? .semibold : .medium)
                        .foregroundStyle(tab == .files ? Theme.text : Theme.textDim)
                    Text(verbatim: "\(fileCount)")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                    Text(verbatim: "+\(additions)")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.green)
                    Text(verbatim: "−\(deletions)")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.redText)
                }
            }
        }
        .padding(2)
        .background(Theme.ink.opacity(Theme.isDark ? 0.05 : 0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
        .fixedSize()
    }

    private func tabSegment<Label: View>(isActive: Bool, action: @escaping () -> Void, @ViewBuilder label: () -> Label) -> some View {
        Button(action: action) {
            label()
                .padding(.horizontal, 8)
                .padding(.vertical, 3)
                .background(isActive ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .strokeBorder(isActive ? Theme.selectionBorder : .clear, lineWidth: 1)
                )
                .contentShape(RoundedRectangle(cornerRadius: DS.Radius.sm))
        }
        .buttonStyle(.plain)
    }

    // MARK: Collapsible Maple CI / Meta Strip (28pt default)

    private func mapleCIStrip(_ d: PRDetail) -> some View {
        let rev = PRReviewerCounts.of(d.reviewerStates)
        return VStack(spacing: 0) {
            HStack(spacing: 6) {
                Button {
                    withAnimation(Theme.snappy) { stripOpen.toggle() }
                } label: {
                    HStack(spacing: 6) {
                        // CI summary
                        HStack(spacing: 4) {
                            Text("CI")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textFaint)
                            if d.checks.isEmpty {
                                Text("—")
                                    .dsFont(.mono)
                                    .foregroundStyle(Theme.textFaint)
                            } else {
                                if d.failing > 0 {
                                    Text(verbatim: "✗\(d.failing)")
                                        .dsFont(.mono, weight: .semibold)
                                        .foregroundStyle(Theme.redText)
                                }
                                if d.pendingChecks > 0 {
                                    Text(verbatim: "⋯\(d.pendingChecks)")
                                        .dsFont(.mono, weight: .semibold)
                                        .foregroundStyle(Theme.amberText)
                                }
                                if d.passed > 0 {
                                    Text(verbatim: "✓\(d.passed)")
                                        .dsFont(.mono)
                                        .foregroundStyle(Theme.green)
                                }
                                if d.skipped > 0 && d.failing == 0 && d.pendingChecks == 0 && d.passed == 0 {
                                    Text(verbatim: "−\(d.skipped)")
                                        .dsFont(.mono)
                                        .foregroundStyle(Theme.textFaint)
                                }
                            }
                            Image(systemName: stripOpen ? "chevron.down" : "chevron.right")
                                .dsFont(.micro, weight: .bold)
                                .foregroundStyle(Theme.textFaint)
                        }
                        .fixedSize()

                        Text("·")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textFaint)

                        // Reviewer summary
                        HStack(spacing: 4) {
                            Text("Rev")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textFaint)
                            if rev.total == 0 {
                                Text("0")
                                    .dsFont(.mono)
                                    .foregroundStyle(Theme.textFaint)
                            } else {
                                if rev.approved > 0 {
                                    Text(verbatim: "✓\(rev.approved)")
                                        .dsFont(.mono, weight: .semibold)
                                        .foregroundStyle(Theme.green)
                                }
                                if rev.changesRequested > 0 {
                                    Text(verbatim: "!\(rev.changesRequested)")
                                        .dsFont(.mono, weight: .semibold)
                                        .foregroundStyle(Theme.redText)
                                }
                                if rev.requested > 0 {
                                    Text(verbatim: "⋯\(rev.requested)")
                                        .dsFont(.mono)
                                        .foregroundStyle(Theme.amberText)
                                }
                                if rev.commented > 0 && rev.approved == 0 && rev.changesRequested == 0 && rev.requested == 0 {
                                    Text(verbatim: "\(rev.commented)")
                                        .dsFont(.mono)
                                        .foregroundStyle(Theme.textDim)
                                }
                            }
                        }
                        .fixedSize()

                        // Labels summary
                        if !d.labels.isEmpty {
                            Text("·")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textFaint)
                            HStack(spacing: 4) {
                                ForEach(d.labels.prefix(3), id: \.name) { l in
                                    PRPill(text: l.name, symbol: nil, tint: PRStyle.color(hex: l.colorHex), filled: false)
                                }
                                if d.labels.count > 3 {
                                    Text(verbatim: "+\(d.labels.count - 3)")
                                        .dsFont(.mono)
                                        .foregroundStyle(Theme.textFaint)
                                }
                            }
                        }

                        Spacer(minLength: 4)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(stripOpen ? "Collapse CI, reviewers and labels" : "Expand CI checks, reviewers and labels")

                Button {
                    Task { await model.loadDetail(key, force: true) }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Read the checks again")
            }
            .padding(.horizontal, 12)
            .frame(minHeight: UIZoom.scaled(28, by: textScale))
            .background(Theme.column.opacity(Theme.isDark ? 0.55 : 0.45))

            if stripOpen {
                Rectangle().fill(Theme.hairline).frame(height: 1)
                VStack(alignment: .leading, spacing: 8) {
                    PRReviewersRow(key: d.summary.key, detail: d, model: model)
                    if d.labels.count > 3 {
                        HStack(spacing: 5) {
                            Text("Labels")
                                .dsFont(.micro)
                                .foregroundStyle(Theme.textFaint)
                            ForEach(d.labels, id: \.name) { l in
                                PRPill(text: l.name, symbol: nil, tint: PRStyle.color(hex: l.colorHex), filled: false)
                            }
                            Spacer(minLength: 0)
                        }
                    }
                    if !d.checks.isEmpty {
                        Rectangle().fill(Theme.hairline).frame(height: 1)
                        ScrollView {
                            VStack(alignment: .leading, spacing: 1) {
                                ForEach(sorted(d.checks)) { c in
                                    PRCheckRow(board: board, key: key, check: c, model: model)
                                }
                            }
                        }
                        .frame(height: min(190, CGFloat(d.checks.count) * 26 + 4))
                    } else {
                        Text("No CI checks reported yet.")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(Theme.column.opacity(Theme.isDark ? 0.35 : 0.25))
            }
        }
    }

    /// Failing first, then pending, passed, skipped.
    private func sorted(_ checks: [PRCheck]) -> [PRCheck] {
        func rank(_ c: PRCheck) -> Int {
            switch c.outcome { case .failed: return 0; case .pending: return 1; case .passed: return 2; case .skipped: return 3 }
        }
        return checks.sorted { (rank($0), $0.name) < (rank($1), $1.name) }
    }
}

extension Notification.Name {
    /// Show this file (the object is its path) in the open PR's Files tab.
    static let showPRFile = Notification.Name("clawban.showPRFile")
}

private struct PRCheckRow: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var check: PRCheck
    var model: PRReviewModel
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: PRStyle.outcomeSymbol(check.outcome))
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(PRStyle.outcomeTextColor(check.outcome))
                .frame(width: 16)
            Text(check.name)
                .dsFont(.body)
                .foregroundStyle(Theme.text)
                .lineLimit(1)
            Text(check.source)
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(1)
            if check.required {
                PRPill(text: "required", symbol: nil, tint: Theme.textDim, filled: false)
            }
            Spacer()
            if hovering, check.outcome == .failed, check.url?.contains("/actions/runs/") == true {
                Button("Rerun failed") { Task { await model.rerun(key, check: check) } }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
            Text(PRStyle.duration(check.duration))
                .dsFont(.mono)
                .foregroundStyle(Theme.textFaint)
        }
        .padding(.vertical, 3).padding(.horizontal, 6)
        .background(hovering ? Theme.ink.opacity(0.05) : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.sm))
        .contentShape(Rectangle())
        .modifier(MateMentionHint(active: true, cornerRadius: DS.Radius.sm))
        .onHover { hovering = $0 }
        .onTapGesture {
            if PRMention.ifCommandHeld(PRReviewChat.checkReference(check), board: board, store: store) { return }
            if let u = check.url.flatMap(URL.init(string:)) { NSWorkspace.shared.open(u) }
        }
        .help(check.url == nil ? check.name : "Open the check (⌘-click to mention it in the chat)")
    }
}

// MARK: Conversation

private struct PRConversationView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var detail: PRDetail
    var model: PRReviewModel
    var showFiles: () -> Void
    @State private var draft = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                // The description.
                card(author: detail.summary.author, date: detail.summary.updatedAt, title: "opened this pull request") {
                    if detail.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Text("No description provided.").foregroundStyle(Theme.textFaint).dsFont(.body)
                    } else {
                        PRMarkdown(markdown: detail.body, html: detail.bodyHTML)
                    }
                }
                .modifier(MateMentionHint(active: true))
                .onTapGesture { _ = PRMention.ifCommandHeld("the description of \(key.url)", board: board, store: store) }

                let open = detail.threads.filter { !$0.resolved }.count
                if !detail.threads.isEmpty {
                    Button(action: showFiles) {
                        Label("\(detail.threads.count) review thread\(detail.threads.count == 1 ? "" : "s")"
                              + (open > 0 ? ", \(open) unresolved" : ", all resolved"), systemImage: "text.bubble")
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                }

                ForEach(detail.timeline) { item in
                    switch item.kind {
                    case .comment:
                        card(author: item.author, date: item.date, title: "commented", url: item.url) {
                            PRMarkdown(markdown: item.body, html: item.bodyHTML)
                        }
                        .modifier(MateMentionHint(active: true))
                        .onTapGesture {
                            _ = PRMention.ifCommandHeld(PRReviewChat.commentReference(author: item.author?.login, path: nil, line: nil, body: item.body),
                                                        board: board, store: store)
                        }
                    case .review(let state):
                        let r = PRStyle.reviewSymbol(state)
                        card(author: item.author, date: item.date, title: r.text, url: item.url,
                             accent: PRStyle.reviewColor(state), symbol: r.symbol) {
                            if !item.body.isEmpty { PRMarkdown(markdown: item.body, html: item.bodyHTML) }
                        }
                    }
                }

                composer
            }
            .padding(16)
            .frame(maxWidth: 860, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
    }

    private func card<Content: View>(author: PRPerson?, date: Date?, title: String, url: String? = nil,
                                     accent: Color? = nil, symbol: String? = nil,
                                     @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                PRAvatar(person: author, size: 22)
                Text(author?.login ?? "ghost")
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.text)
                if let symbol {
                    Image(systemName: symbol)
                        .dsFont(.meta, weight: .semibold)
                        .foregroundStyle(accent ?? Theme.textDim)
                }
                Text(title)
                    .dsFont(.meta)
                    .foregroundStyle(accent ?? Theme.textDim)
                Text(PRStyle.ago(date))
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textFaint)
                Spacer()
                if let url, let u = URL(string: url) {
                    Button { NSWorkspace.shared.open(u) } label: { Image(systemName: "arrow.up.forward") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                        .help("Open on GitHub")
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 7)
            .background(Theme.column)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            content().padding(12).frame(maxWidth: .infinity, alignment: .leading)
        }
        .background(Theme.card)
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.cardBorder))
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Leave a comment")
                .dsFont(.meta, weight: .semibold)
                .foregroundStyle(Theme.textDim)
            TextEditor(text: $draft)
                .dsFont(.body)
                .frame(minHeight: 70, maxHeight: 160)
                .scrollContentBackground(.hidden)
                .padding(6)
                .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong))
            HStack {
                if let m = model.actionMessage[key.id] {
                    Text(m.text)
                        .dsFont(.meta)
                        .foregroundStyle(m.isError ? Theme.redText : Theme.green)
                        .lineLimit(3)
                }
                Spacer()
                // Secondary tier so posting a conversation comment never competes visually with PRReviewBar's sole primary CTA.
                Button("Post comment") {
                    let text = draft
                    Task { if await model.comment(key, body: text) { draft = "" } }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.isBusy(key))
                .keyboardShortcut(.return, modifiers: .command)
            }
        }
        .padding(.top, 6)
    }
}

// MARK: Review bar

/// The bar under the PR: custom secondary actions on the left, and strictly ONE filled primary CTA on the right
/// (`Submit Review` when `reviewForm` is open or drafts are pending; `Merge` when open + approved + mergeable;
/// otherwise `Review`), paired with a quiet hairline secondary sibling.
private struct PRReviewBar: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var detail: PRDetail
    var model: PRReviewModel
    @AppStorage("review.mergeMethod") private var methodRaw = PRMergeMethod.squash.rawValue
    @State private var reviewOpen: Bool
    @State private var verdict: PRReviewVerdict = .comment
    @State private var reviewBody = ""
    @State private var armed = false
    @State private var runner = ReviewActionRunner.shared
    @AppStorage(ReviewAction.storageKey) private var actionsRaw = ""

    init(board: Board, key: PRKey, detail: PRDetail, model: PRReviewModel, initialReviewOpen: Bool = false) {
        self.board = board
        self.key = key
        self.detail = detail
        self.model = model
        _reviewOpen = State(initialValue: initialReviewOpen)
    }
    /// `actionsRaw` is read so the bar redraws when the shared list is saved.
    private var actions: [ReviewAction] {
        _ = actionsRaw
        return ReviewAction.effective(boardActions: board.review?.actions)
    }

    private var method: PRMergeMethod { PRMergeMethod(rawValue: methodRaw) ?? .squash }
    private var drafts: [PRDraftComment] { model.drafts[key.id] ?? [] }
    private var isMine: Bool { detail.summary.author?.login == detail.viewer }
    private var primaryCTA: PRReviewPrimaryCTA {
        PRReviewPrimaryCTA.resolve(detail: detail, reviewFormOpen: reviewOpen, pendingDraftCount: drafts.count)
    }

    var body: some View {
        VStack(spacing: 0) {
            if let m = model.actionMessage[key.id], !reviewOpen {
                HStack(spacing: 6) {
                    Image(systemName: m.isError ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                    Text(m.text).lineLimit(3)
                    Spacer()
                    Button { model.actionMessage[key.id] = nil } label: { Image(systemName: "xmark") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                }
                .dsFont(.meta)
                .foregroundStyle(m.isError ? Theme.redText : Theme.green)
                .padding(.horizontal, 12).padding(.vertical, 5)
                .background((m.isError ? Theme.red : Theme.green).opacity(0.08))
            }
            ForEach(runner.outcomes(for: key.id), id: \.actionID) { o in
                HStack(alignment: .top, spacing: 6) {
                    Image(systemName: o.succeeded ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    VStack(alignment: .leading, spacing: 2) {
                        Text(o.succeeded ? "\(o.label): done" : "\(o.label) \(o.failure ?? "failed")")
                            .dsFont(.meta, weight: .semibold)
                        if !o.output.isEmpty {
                            Text(o.output)
                                .dsFont(.mono)
                                .lineLimit(6)
                                .textSelection(.enabled)
                        }
                    }
                    Spacer()
                    Button { runner.dismiss(key.id, o.actionID) } label: { Image(systemName: "xmark") }
                        .buttonStyle(ActionButtonStyle(tier: .icon))
                }
                .dsFont(.meta)
                .foregroundStyle(o.succeeded ? Theme.green : Theme.redText)
                .padding(.horizontal, 12).padding(.vertical, 5)
                .background((o.succeeded ? Theme.green : Theme.red).opacity(0.08))
            }
            if reviewOpen {
                reviewForm
                Rectangle().fill(Theme.hairline).frame(height: 1)
            }
            HStack(spacing: 8) {
                customActionControls
                Spacer(minLength: 8)
                if detail.isOpen {
                    if !drafts.isEmpty, !reviewOpen {
                        Button {
                            withAnimation(Theme.snappy) { reviewOpen = true }
                        } label: {
                            Label("Submit Review (\(drafts.count))", systemImage: "text.bubble.fill")
                        }
                        .buttonStyle(ActionButtonStyle(tier: .primary))
                        .help("Review and submit \(drafts.count) pending comment\(drafts.count == 1 ? "" : "s")")
                    } else {
                        Button {
                            withAnimation(Theme.snappy) { reviewOpen.toggle() }
                        } label: {
                            Label(reviewOpen ? "Hide Review" : "Review", systemImage: "checkmark.bubble")
                        }
                        .buttonStyle(ActionButtonStyle(
                            tier: primaryCTA == .review ? .primary : .secondary,
                            isSelected: reviewOpen
                        ))
                    }
                    mergeButton(isPrimary: primaryCTA == .merge)
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
        .background(Theme.toolbar)
    }

    @ViewBuilder
    private var customActionControls: some View {
        let inlineLimit = 3
        let inline = Array(actions.prefix(inlineLimit))
        let overflow = actions.count > inlineLimit ? Array(actions.dropFirst(inlineLimit)) : []
        ForEach(inline) { a in
            Button { run(a) } label: {
                if runner.isRunning(key.id, a.id) {
                    ProgressView().controlSize(.mini)
                } else {
                    Label(a.title, systemImage: ReviewAction.symbol(a.symbol))
                }
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .disabled(runner.isRunning(key.id, a.id))
            .help(a.resolved(for: key, detail: detail))
        }
        if !overflow.isEmpty {
            Menu {
                ForEach(overflow) { a in
                    Button { run(a) } label: {
                        Label(a.title, systemImage: ReviewAction.symbol(a.symbol))
                    }
                    .disabled(runner.isRunning(key.id, a.id))
                }
            } label: {
                Label("Actions", systemImage: "terminal")
            }
            .menuStyle(.button)
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .menuIndicator(.hidden)
        }
    }

    private var reviewForm: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("Finish your review")
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.text)
                Spacer()
                Button { withAnimation(Theme.snappy) { reviewOpen = false } } label: { Image(systemName: "xmark") }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .help("Close review form")
            }
            TextEditor(text: $reviewBody)
                .dsFont(.body)
                .frame(height: 70)
                .scrollContentBackground(.hidden)
                .padding(6)
                .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong))
            if !drafts.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(drafts) { c in
                        HStack(spacing: 6) {
                            Image(systemName: "text.bubble")
                                .dsFont(.micro)
                                .foregroundStyle(Theme.textFaint)
                            Text(verbatim: "\(c.path):\(c.line)")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textDim)
                            Text(c.body)
                                .dsFont(.meta)
                                .lineLimit(1)
                                .foregroundStyle(Theme.textDim)
                            Spacer()
                            Button { model.removeDraft(key, id: c.id) } label: { Image(systemName: "trash") }
                                .buttonStyle(ActionButtonStyle(tier: .icon))
                                .help("Remove pending comment")
                        }
                    }
                }
            }
            HStack(spacing: 8) {
                verdictPicker
                Spacer()
                Button("Submit Review") {
                    let body = reviewBody
                    Task { if await model.submitReview(key, verdict: verdict, body: body) { reviewBody = ""; reviewOpen = false } }
                }
                .buttonStyle(ActionButtonStyle(tier: .primary))
                .disabled(model.isBusy(key) || (verdict == .comment && drafts.isEmpty
                                                && reviewBody.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                          || (verdict == .requestChanges && drafts.isEmpty
                              && reviewBody.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty))
            }
            if let m = model.actionMessage[key.id], m.isError {
                Text(m.text)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.redText)
                    .lineLimit(3)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
        .background(Theme.column)
    }

    private var verdictPicker: some View {
        let choices: [(PRReviewVerdict, String)] = isMine
            ? [(.comment, "Comment")]
            : [(.comment, "Comment"), (.approve, "Approve"), (.requestChanges, "Request changes")]
        return HStack(spacing: 2) {
            ForEach(choices, id: \.0) { choice, title in
                let active = verdict == choice
                Button {
                    verdict = choice
                } label: {
                    Text(title)
                        .dsFont(.meta, weight: active ? .semibold : .medium)
                        .foregroundStyle(active ? Theme.text : Theme.textDim)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3.5)
                        .background(active ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                        .overlay(
                            RoundedRectangle(cornerRadius: DS.Radius.sm)
                                .strokeBorder(active ? Theme.selectionBorder : .clear, lineWidth: 1)
                        )
                        .contentShape(RoundedRectangle(cornerRadius: DS.Radius.sm))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(2)
        .background(Theme.ink.opacity(Theme.isDark ? 0.05 : 0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
    }

    /// The merge button: a click arms it, a second one merges; the arrow picks the method.
    /// Uses solid primary fill ONLY when `isPrimary` is true; otherwise renders as a quiet hairline secondary control.
    private func mergeButton(isPrimary: Bool) -> some View {
        let blocked = PRReviewPrimaryCTA.isMergeBlocked(detail)
        let admin = blocked && detail.canMergeAsAdmin
        let canMerge = !blocked || admin
        let semanticTint: Color = admin ? Theme.redText : Theme.green
        let bgFill: Color = {
            if isPrimary {
                return canMerge ? Theme.green.opacity(0.92) : Theme.textFaint.opacity(0.35)
            }
            if armed {
                return (admin ? Theme.red : Theme.green).opacity(0.12)
            }
            return Theme.ink.opacity(0.03)
        }()
        let fg: Color = {
            if isPrimary {
                return Theme.onColor(Theme.green)
            }
            if !canMerge { return Theme.textFaint }
            return (admin || armed) ? semanticTint : Theme.text
        }()
        let borderColor: Color = {
            if isPrimary { return .clear }
            if armed || admin { return semanticTint.opacity(0.45) }
            return Theme.hairlineStrong
        }()
        let dividerColor: Color = isPrimary ? fg.opacity(0.35) : borderColor
        let labelText = armed
            ? "Confirm: \(admin ? "admin " : "")\(method.title.lowercased())"
            : admin ? "Merge (admin)" : "Merge"

        return HStack(spacing: 0) {
            Button {
                if armed {
                    armed = false
                    Task { await model.merge(key, method: method, admin: admin) }
                } else {
                    armed = true
                    Task { try? await Task.sleep(for: .seconds(4)); armed = false }
                }
            } label: {
                Label(labelText, systemImage: "arrow.triangle.merge")
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(fg)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4.5)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!canMerge || model.isBusy(key))

            Rectangle().fill(dividerColor).frame(width: 1, height: 14)

            Menu {
                ForEach(PRMergeMethod.allCases) { m in
                    Button { methodRaw = m.rawValue } label: {
                        if m == method { Label(m.title, systemImage: "checkmark") } else { Text(m.title) }
                    }
                }
            } label: {
                Image(systemName: "chevron.down")
                    .dsFont(.micro, weight: .semibold)
                    .foregroundStyle(fg)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 4.5)
                    .contentShape(Rectangle())
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
        }
        .background(bgFill, in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.md)
                .strokeBorder(borderColor, lineWidth: isPrimary ? 0 : 1)
        )
        .opacity(canMerge ? 1 : 0.55)
        .help(canMerge ? "Merge with the method chosen by the arrow" : "GitHub says this can't be merged yet (\(detail.mergeState.lowercased()))")
    }

    private func run(_ a: ReviewAction) {
        runner.run(a, key: key, detail: detail) { await model.loadDetail(key, force: true) }
    }
}
