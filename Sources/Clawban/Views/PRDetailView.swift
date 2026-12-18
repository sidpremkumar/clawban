import SwiftUI

/// One PR: its header and CI, the Conversation and Files tabs, and the review bar.
struct PRDetailView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var model: PRReviewModel
    @State private var tab: Tab = .conversation
    @State private var checksOpen: Bool?

    enum Tab: String { case conversation = "Conversation", files = "Files" }

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }

    var body: some View {
        VStack(spacing: 0) {
            if let d = model.detail(key) {
                header(d)
                Rectangle().fill(Theme.hairline).frame(height: 1)
                switch tab {
                case .conversation: PRConversationView(board: board, key: key, detail: d, model: model, showFiles: { tab = .files })
                case .files: PRFilesView(board: board, key: key, detail: d, model: model)
                }
                Rectangle().fill(Theme.hairline).frame(height: 1)
                PRReviewBar(board: board, key: key, detail: d, model: model)
            } else if let e = model.detailErrors[key.id] {
                VStack(spacing: 10) {
                    Label(e, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Theme.amber)
                    Button("Try Again") { Task { await model.loadDetail(key, force: true) } }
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

    // MARK: Header

    @ViewBuilder
    private func header(_ d: PRDetail) -> some View {
        let s = d.summary
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(s.title).uiFont(size: 17, weight: .semibold).lineLimit(2).textSelection(.enabled)
                Text("#\(s.key.number)").uiFont(size: 15).foregroundStyle(Theme.textFaint)
                Spacer(minLength: 8)
                if model.loadingDetail.contains(key.id) { ProgressView().controlSize(.mini) }
                Button {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(s.key.url, forType: .string)
                } label: { Image(systemName: "link") }
                    .help("Copy the link")
                Button { if let u = URL(string: s.key.url) { NSWorkspace.shared.open(u) } } label: { Image(systemName: "arrow.up.forward.square") }
                    .help("Open on GitHub")
                Button {
                    store.updateReview(board.id) { $0.chatHidden = $0.showsChat ? true : nil }
                } label: { Image(systemName: "sidebar.right") }
                    .help(config.showsChat ? "Hide the chat" : "Talk through this PR with T3")
            }
            .buttonStyle(.borderless)
            HStack(spacing: 8) {
                PRPill(text: PRStyle.stateText(s), symbol: PRStyle.stateSymbol(s), tint: PRStyle.stateColor(s))
                PRAvatar(person: s.author, size: 20)
                Text(s.author?.login ?? "unknown").uiFont(size: 12.5, weight: .semibold)
                Text(d.headRef).lineLimit(1).truncationMode(.middle)
                    .font(.system(size: 11.5, design: .monospaced)).foregroundStyle(Theme.textDim)
                    .padding(.horizontal, 6).padding(.vertical, 2).background(RoundedRectangle(cornerRadius: 4).fill(Theme.card))
                Image(systemName: "arrow.right").uiFont(size: 10).foregroundStyle(Theme.textFaint)
                Text(d.baseRef).lineLimit(1)
                    .font(.system(size: 11.5, design: .monospaced)).foregroundStyle(Theme.textDim)
                    .padding(.horizontal, 6).padding(.vertical, 2).background(RoundedRectangle(cornerRadius: 4).fill(Theme.card))
                Spacer(minLength: 0)
                if s.reviewDecision == "APPROVED" { PRPill(text: "Approved", symbol: "checkmark", tint: Theme.green, filled: false) }
                if s.reviewDecision == "CHANGES_REQUESTED" { PRPill(text: "Changes requested", symbol: "exclamationmark", tint: Theme.red, filled: false) }
                Text(PRStyle.ago(s.updatedAt)).uiFont(.caption).foregroundStyle(Theme.textFaint)
            }
            if !d.labels.isEmpty {
                HStack(spacing: 6) {
                    ForEach(d.labels, id: \.name) { l in
                        PRPill(text: l.name, symbol: nil, tint: PRStyle.color(hex: l.colorHex), filled: false)
                    }
                }
            }
            PRReviewersRow(key: s.key, detail: d, model: model)
            checks(d)
            Picker("", selection: $tab) {
                Text("Conversation").tag(Tab.conversation)
                Text("Files \(model.files(key).isEmpty ? "\(s.changedFiles)" : "\(model.files(key).count)")  +\(s.additions) −\(s.deletions)").tag(Tab.files)
            }
            .pickerStyle(.segmented).labelsHidden().frame(maxWidth: 380)
        }
        .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, 10)
    }

    // MARK: CI

    @ViewBuilder
    private func checks(_ d: PRDetail) -> some View {
        if !d.checks.isEmpty {
            let open = checksOpen ?? (d.failing > 0 || d.pendingChecks > 0)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Button { withAnimation(Theme.snappy) { checksOpen = !open } } label: {
                        HStack(spacing: 5) {
                            Image(systemName: open ? "chevron.down" : "chevron.right").uiFont(size: 9, weight: .bold)
                            summary(d)
                        }
                    }
                    .buttonStyle(.plain)
                    Spacer()
                    Button { Task { await model.loadDetail(key, force: true) } } label: { Image(systemName: "arrow.clockwise") }
                        .buttonStyle(.borderless).help("Read the checks again")
                }
                if open {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 1) {
                            ForEach(sorted(d.checks)) { c in PRCheckRow(board: board, key: key, check: c, model: model) }
                        }
                    }
                    .frame(height: min(190, CGFloat(d.checks.count) * 23 + 4))
                }
            }
        }
    }

    private func summary(_ d: PRDetail) -> some View {
        HStack(spacing: 4) {
            if d.failing > 0 { Text("\(d.failing) failed").foregroundStyle(Theme.red) }
            if d.pendingChecks > 0 { Text("\(d.pendingChecks) pending").foregroundStyle(Theme.amber) }
            if d.passed > 0 { Text("\(d.passed) passed").foregroundStyle(Theme.green) }
            if d.skipped > 0 { Text("\(d.skipped) skipped").foregroundStyle(Theme.textDim) }
        }
        .uiFont(size: 12, weight: .medium)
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
            Image(systemName: PRStyle.outcomeSymbol(check.outcome)).foregroundStyle(PRStyle.outcomeColor(check.outcome)).frame(width: 16)
            Text(check.name).uiFont(size: 12.5).lineLimit(1)
            Text(check.source).uiFont(size: 11).foregroundStyle(Theme.textFaint).lineLimit(1)
            if check.required { PRPill(text: "required", symbol: nil, tint: Theme.textDim, filled: false) }
            Spacer()
            if hovering, check.outcome == .failed, check.url?.contains("/actions/runs/") == true {
                Button("Rerun failed") { Task { await model.rerun(key, check: check) } }
                    .buttonStyle(.borderless).uiFont(size: 11)
            }
            Text(PRStyle.duration(check.duration)).uiFont(size: 11).foregroundStyle(Theme.textFaint).monospacedDigit()
        }
        .padding(.vertical, 3).padding(.horizontal, 4)
        .background(RoundedRectangle(cornerRadius: 4).fill(hovering ? Theme.cardHover : .clear))
        .contentShape(Rectangle())
        .modifier(MateMentionHint(active: true, cornerRadius: 4))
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
            VStack(alignment: .leading, spacing: 14) {
                // The description.
                card(author: detail.summary.author, date: detail.summary.updatedAt, title: "opened this pull request") {
                    if detail.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Text("No description provided.").foregroundStyle(Theme.textFaint).uiFont(.callout)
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
                            .uiFont(size: 12.5, weight: .medium)
                    }
                    .buttonStyle(.bordered)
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
                PRAvatar(person: author, size: 24)
                Text(author?.login ?? "ghost").uiFont(size: 12.5, weight: .semibold)
                if let symbol { Image(systemName: symbol).foregroundStyle(accent ?? Theme.textDim) }
                Text(title).uiFont(size: 12.5).foregroundStyle(accent ?? Theme.textDim)
                Text(PRStyle.ago(date)).uiFont(.caption).foregroundStyle(Theme.textFaint)
                Spacer()
                if let url, let u = URL(string: url) {
                    Button { NSWorkspace.shared.open(u) } label: { Image(systemName: "arrow.up.forward") }
                        .buttonStyle(.borderless).help("Open on GitHub")
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .background(Theme.column)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            content().padding(12).frame(maxWidth: .infinity, alignment: .leading)
        }
        .background(Theme.card)
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Theme.cardBorder))
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Leave a comment").uiFont(size: 12.5, weight: .semibold)
            TextEditor(text: $draft)
                .font(.system(size: 13))
                .frame(minHeight: 70, maxHeight: 160)
                .scrollContentBackground(.hidden)
                .padding(6)
                .background(RoundedRectangle(cornerRadius: 6).fill(Theme.card))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairlineStrong))
            HStack {
                if let m = model.actionMessage[key.id] {
                    Text(m.text).uiFont(.caption).foregroundStyle(m.isError ? Theme.red : Theme.green).lineLimit(3)
                }
                Spacer()
                Button("Comment") {
                    let text = draft
                    Task { if await model.comment(key, body: text) { draft = "" } }
                }
                .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.isBusy(key))
                .keyboardShortcut(.return, modifiers: .command)
            }
        }
        .padding(.top, 6)
    }
}

// MARK: Review bar

/// The bar under the PR: custom buttons, the review you are building, and merge.
private struct PRReviewBar: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var key: PRKey
    var detail: PRDetail
    var model: PRReviewModel
    @AppStorage("review.mergeMethod") private var methodRaw = PRMergeMethod.squash.rawValue
    @State private var reviewOpen = false
    @State private var verdict: PRReviewVerdict = .comment
    @State private var reviewBody = ""
    @State private var armed = false
    @State private var runner = ReviewActionRunner.shared
    @AppStorage(ReviewAction.storageKey) private var actionsRaw = ""
    /// `actionsRaw` is read so the bar redraws when the shared list is saved.
    private var actions: [ReviewAction] {
        _ = actionsRaw
        return ReviewAction.effective(boardActions: board.review?.actions)
    }

    private var method: PRMergeMethod { PRMergeMethod(rawValue: methodRaw) ?? .squash }
    private var drafts: [PRDraftComment] { model.drafts[key.id] ?? [] }
    private var isMine: Bool { detail.summary.author?.login == detail.viewer }

    var body: some View {
        VStack(spacing: 0) {
            if let m = model.actionMessage[key.id], !reviewOpen {
                HStack {
                    Image(systemName: m.isError ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                    Text(m.text).lineLimit(3)
                    Spacer()
                    Button { model.actionMessage[key.id] = nil } label: { Image(systemName: "xmark") }.buttonStyle(.borderless)
                }
                .uiFont(.caption).foregroundStyle(m.isError ? Theme.red : Theme.green)
                .padding(.horizontal, 16).padding(.vertical, 6)
                .background((m.isError ? Theme.red : Theme.green).opacity(0.08))
            }
            ForEach(runner.outcomes(for: key.id), id: \.actionID) { o in
                HStack(alignment: .top) {
                    Image(systemName: o.succeeded ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    VStack(alignment: .leading, spacing: 2) {
                        Text(o.succeeded ? "\(o.label): done" : "\(o.label) \(o.failure ?? "failed")").uiFont(size: 12, weight: .semibold)
                        if !o.output.isEmpty { Text(o.output).font(.system(size: 11, design: .monospaced)).lineLimit(6).textSelection(.enabled) }
                    }
                    Spacer()
                    Button { runner.dismiss(key.id, o.actionID) } label: { Image(systemName: "xmark") }.buttonStyle(.borderless)
                }
                .uiFont(.caption).foregroundStyle(o.succeeded ? Theme.green : Theme.red)
                .padding(.horizontal, 16).padding(.vertical, 6)
                .background((o.succeeded ? Theme.green : Theme.red).opacity(0.08))
            }
            if reviewOpen { reviewForm }
            HStack(spacing: 8) {
                ForEach(actions) { a in
                    Button { run(a) } label: {
                        if runner.isRunning(key.id, a.id) { ProgressView().controlSize(.mini) }
                        else { Label(a.title, systemImage: ReviewAction.symbol(a.symbol)) }
                    }
                    .disabled(runner.isRunning(key.id, a.id))
                    .help(a.resolved(for: key, detail: detail))
                }
                Spacer()
                if !drafts.isEmpty {
                    Button { withAnimation(Theme.snappy) { reviewOpen = true } } label: {
                        Label("\(drafts.count) pending comment\(drafts.count == 1 ? "" : "s") — Submit review", systemImage: "text.bubble.fill")
                    }
                    .tint(Theme.accent)
                }
                if detail.isOpen {
                    Button { withAnimation(Theme.snappy) { reviewOpen.toggle() } } label: {
                        Label("Review", systemImage: "checkmark.bubble")
                            .padding(.horizontal, 12).frame(height: 30)
                            .background(RoundedRectangle(cornerRadius: 7).fill(Theme.card))
                            .contentShape(RoundedRectangle(cornerRadius: 7))
                    }
                    .buttonStyle(.plain)
                    mergeButton
                }
            }
            .padding(.horizontal, 16).padding(.vertical, 9)
        }
        .background(Theme.toolbar)
    }

    private var reviewForm: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("Finish your review").uiFont(size: 12.5, weight: .semibold)
                Spacer()
                Button { reviewOpen = false } label: { Image(systemName: "xmark") }.buttonStyle(.borderless)
            }
            TextEditor(text: $reviewBody)
                .font(.system(size: 13)).frame(height: 70).scrollContentBackground(.hidden)
                .padding(6).background(RoundedRectangle(cornerRadius: 6).fill(Theme.card))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairlineStrong))
            if !drafts.isEmpty {
                ForEach(drafts) { c in
                    HStack(spacing: 6) {
                        Image(systemName: "text.bubble").foregroundStyle(Theme.textFaint)
                        Text("\(c.path):\(c.line)").font(.system(size: 11.5, design: .monospaced))
                        Text(c.body).lineLimit(1).foregroundStyle(Theme.textDim)
                        Spacer()
                        Button { model.removeDraft(key, id: c.id) } label: { Image(systemName: "trash") }.buttonStyle(.borderless)
                    }
                    .uiFont(.caption)
                }
            }
            HStack {
                Picker("", selection: $verdict) {
                    Text("Comment").tag(PRReviewVerdict.comment)
                    if !isMine {
                        Text("Approve").tag(PRReviewVerdict.approve)
                        Text("Request changes").tag(PRReviewVerdict.requestChanges)
                    }
                }
                .pickerStyle(.segmented).labelsHidden().frame(width: isMine ? 120 : 300)
                Spacer()
                Button("Submit review") {
                    let body = reviewBody
                    Task { if await model.submitReview(key, verdict: verdict, body: body) { reviewBody = ""; reviewOpen = false } }
                }
                .buttonStyle(.borderedProminent)
                .disabled(model.isBusy(key) || (verdict == .comment && drafts.isEmpty
                                                && reviewBody.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                          || (verdict == .requestChanges && drafts.isEmpty
                              && reviewBody.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty))
            }
            if let m = model.actionMessage[key.id], m.isError {
                Text(m.text).uiFont(.caption).foregroundStyle(Theme.red).lineLimit(3)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(Theme.column)
    }

    /// The merge button: a click arms it, a second one merges; the arrow picks the method. Admin merges (when the rules
    /// block the merge but you may bypass them) are red.
    private var mergeButton: some View {
        let blocked = detail.mergeState == "BLOCKED" || detail.mergeState == "BEHIND" || detail.mergeState == "DIRTY"
            || detail.mergeable == "CONFLICTING"
        let admin = blocked && detail.canMergeAsAdmin
        let canMerge = !blocked || admin
        let tint = admin ? Theme.red : Theme.green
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
                Label(armed ? "Confirm: \(admin ? "admin " : "")\(method.title.lowercased())" : admin ? "Merge (admin)" : "Merge pull request",
                      systemImage: "arrow.triangle.merge")
                    .foregroundStyle(Theme.onColor(tint))
                    .padding(.horizontal, 12).frame(height: 30)
            }
            .buttonStyle(.plain)
            .disabled(!canMerge || model.isBusy(key))
            Rectangle().fill(Theme.onColor(tint).opacity(0.35)).frame(width: 1, height: 18)
            Menu {
                ForEach(PRMergeMethod.allCases) { m in
                    Button { methodRaw = m.rawValue } label: {
                        if m == method { Label(m.title, systemImage: "checkmark") } else { Text(m.title) }
                    }
                }
            } label: {
                Image(systemName: "chevron.down").foregroundStyle(Theme.onColor(tint)).padding(.horizontal, 8).frame(height: 30)
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
        }
        .background(RoundedRectangle(cornerRadius: 7).fill(canMerge ? tint : Theme.textFaint))
        .help(canMerge ? "Merge with the method chosen by the arrow" : "GitHub says this can't be merged yet (\(detail.mergeState.lowercased()))")
    }

    private func run(_ a: ReviewAction) {
        runner.run(a, key: key, detail: detail) { await model.loadDetail(key, force: true) }
    }
}
