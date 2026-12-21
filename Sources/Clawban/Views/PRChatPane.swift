import SwiftUI

/// The chat column. It shows one T3 thread, and nothing is sent to an agent until you pick or write something:
/// - **This PR's chat**: a thread just for the open PR, started from one of the prompt buttons.
/// - **A review buddy**: a thread you keep and name; it follows you from PR to PR, and works with no PR open at all.
/// With neither chosen it asks which. ⌘-click a file, a line, a comment or a check anywhere to put it in the composer.
struct PRChatPane: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    var key: PRKey?
    var model: PRReviewModel
    var openBoardSettings: () -> Void
    @State private var starting = false
    @State private var startError: String?
    @State private var newBuddyOpen = false
    @State private var ownQuestion = ""

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }
    private var buddy: PRReviewBuddy? { config.shownBuddy }
    private var prThread: MateLink? { key.flatMap { config.thread(for: $0) } }
    private var thread: MateLink? { buddy?.thread ?? prThread }

    var body: some View {
        VStack(spacing: 0) {
            header
            if let buddy, let key, let detail = model.detail(key) { bringIn(buddy, key: key, summary: detail.summary) }
            if let thread {
                let chat = MateChat.forThread(thread.threadID)
                MateConversation(board: board, chat: chat, who: "agent", customRecovery: prChatRecovery)
                    .id(thread.threadID)
                    .modifier(MateThreadPolling(boardID: board.id, mateLink: thread, workspaceRoot: board.t3?.workspaceRoot,
                                                updateMateLink: false))
            } else {
                choose
            }
        }
        .background(Theme.canvas)
        .sheet(isPresented: $newBuddyOpen) { PRNewBuddySheet(board: board, key: key, model: model) }
    }

    // MARK: Header (36pt WorkspaceHeader)

    private var header: some View {
        WorkspaceHeader {
            HStack(spacing: 7) {
                if let buddy {
                    Text(buddy.emoji)
                } else {
                    Image(systemName: "bubble.left.and.text.bubble.right")
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(Theme.accent)
                }
                Text(buddy?.name ?? (prThread != nil ? "Chat about this PR" : "Chat"))
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                if buddy != nil {
                    Text("· buddy")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                        .lineLimit(1)
                } else if prThread != nil {
                    Text("· this PR")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                        .lineLimit(1)
                }
            }
        } trailing: {
            HStack(spacing: 4) {
                Menu {
                    Section("Chat with") {
                        if key != nil {
                            Button { setBuddy(nil) } label: {
                                if buddy == nil { Label("A chat just for this PR", systemImage: "checkmark") } else { Text("A chat just for this PR") }
                            }
                        }
                        ForEach(config.liveBuddies) { b in
                            Button { setBuddy(b.id) } label: {
                                if b.id == buddy?.id { Label("\(b.emoji) \(b.name)", systemImage: "checkmark") } else { Text("\(b.emoji) \(b.name)") }
                            }
                        }
                        Button("New Review Buddy…") { newBuddyOpen = true }
                    }
                    if let link = thread?.link, let url = URL(string: link) {
                        Button("Open in T3 Code") { AgentOpener.openT3Link(url.absoluteString) }
                    }
                    if buddy != nil {
                        Button("Retire This Buddy") { retireBuddy() }
                        Button("Remove This Buddy From the Board", role: .destructive) { removeBuddy() }
                    } else if prThread != nil {
                        Button("Start a Different Chat for This PR") { forget() }
                    }
                } label: {
                    Image(systemName: "ellipsis")
                }
                .menuStyle(.button)
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .menuIndicator(.hidden)
                .help("Chat options")

                Button {
                    store.updateReview(board.id) { $0.chatHidden = true }
                } label: {
                    Image(systemName: "xmark")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Hide the chat")
            }
        }
    }

    /// With a buddy open, the PR on show can be dropped into the composer. It only fills the box; you send it.
    private func bringIn(_ b: PRReviewBuddy, key: PRKey, summary: PRSummary) -> some View {
        let done = b.prs.contains(key.id)
        return VStack(spacing: 0) {
            HStack(spacing: 8) {
                Text(verbatim: "Open: \(key.name)#\(key.number)")
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
                Spacer()
                Button(done ? "Mention it again" : "Bring it into this chat") {
                    PRMention.send(PRReviewChat.pullReference(summary), board: board, store: store)
                    let id = b.id, prID = key.id
                    store.updateReview(board.id) { r in
                        guard let i = r.buddies?.firstIndex(where: { $0.id == id }), r.buddies?[i].prs.contains(prID) == false else { return }
                        r.buddies?[i].prs.append(prID)
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .help("Puts a link to this PR in the message box. Nothing is sent until you press send.")
            }
            .padding(.horizontal, 12).padding(.vertical, 6)
            .background(Theme.column.opacity(0.5))
            Rectangle().fill(Theme.hairline).frame(height: 1)
        }
    }

    private func setBuddy(_ id: UUID?) { store.updateReview(board.id) { $0.activeBuddy = id } }

    /// Forget the buddy here; its T3 thread is left alone (open it in T3 Code to archive it).
    /// Retiring keeps the buddy and its thread but takes it out of the lists; the sidebar can bring it back.
    private func retireBuddy() {
        guard let id = buddy?.id else { return }
        store.updateReview(board.id) { r in
            guard let i = r.buddies?.firstIndex(where: { $0.id == id }) else { return }
            r.buddies?[i].retiredAt = .now
            if r.activeBuddy == id { r.activeBuddy = nil }
        }
    }

    private func removeBuddy() {
        guard let id = buddy?.id else { return }
        store.updateReview(board.id) { r in
            r.buddies?.removeAll { $0.id == id }
            if r.buddies?.isEmpty == true { r.buddies = nil }
            if r.activeBuddy == id { r.activeBuddy = nil }
        }
    }

    // MARK: Choosing

    /// Nothing is running yet: ask which chat, and start none until a choice is made.
    private var choose: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if board.t3 == nil {
                    Text("Link a T3 Code project to chat")
                        .dsFont(.title)
                        .foregroundStyle(Theme.text)
                    Text("Chats are T3 Code threads. Pick the project (usually the repo you review) in Board Settings.")
                        .dsFont(.body)
                        .foregroundStyle(Theme.textDim)
                    Button("Board Settings…", action: openBoardSettings)
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                } else if !T3Client.isInstalled {
                    Text("T3 Code isn't installed")
                        .dsFont(.title)
                        .foregroundStyle(Theme.text)
                    Text("Install T3 Code to talk through pull requests with an agent.")
                        .dsFont(.body)
                        .foregroundStyle(Theme.textDim)
                } else {
                    Text("Who do you want to talk to?")
                        .dsFont(.title)
                        .foregroundStyle(Theme.text)
                    if !config.liveBuddies.isEmpty {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("KEEP GOING WITH A REVIEW BUDDY")
                                .dsFont(.micro).tracking(0.5)
                                .foregroundStyle(Theme.textFaint)
                            ForEach(config.liveBuddies) { b in
                                Button { setBuddy(b.id) } label: {
                                    HStack {
                                        Text("\(b.emoji) \(b.name)")
                                        Spacer()
                                        Text("resume").dsFont(.meta).foregroundStyle(Theme.textFaint)
                                    }
                                    .frame(maxWidth: .infinity)
                                }
                                .buttonStyle(ActionButtonStyle(tier: .secondary))
                            }
                        }
                    }
                    VStack(alignment: .leading, spacing: 6) {
                        Text("OR START SOMETHING NEW")
                            .dsFont(.micro).tracking(0.5)
                            .foregroundStyle(Theme.textFaint)
                        Button { newBuddyOpen = true } label: {
                            Label("New review buddy: kept across PRs", systemImage: "person.crop.circle.badge.plus")
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                    }
                    if let key {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("A chat just for \(key.name)#\(key.number). Starting one sends the PR to T3 with your question.")
                                .dsFont(.meta)
                                .foregroundStyle(Theme.textFaint)
                            ForEach(prompts, id: \.self) { q in
                                Button { begin(question: q) } label: {
                                    Text(q).frame(maxWidth: .infinity, alignment: .leading)
                                }
                                .buttonStyle(ActionButtonStyle(tier: .secondary))
                                .disabled(starting || model.detail(key) == nil)
                            }
                            HStack(spacing: 6) {
                                TextField("Or ask your own question…", text: $ownQuestion, axis: .vertical)
                                    .dsFont(.body)
                                    .panelField()
                                    .lineLimit(1...5)
                                    .onSubmit(startOwn)
                                Button("Start", action: startOwn)
                                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                                    .disabled(starting || model.detail(key) == nil
                                              || ownQuestion.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                            }
                            if starting {
                                HStack(spacing: 6) {
                                    Spinner(color: Theme.textDim, size: 10)
                                    Text("Starting the thread…").dsFont(.meta).foregroundStyle(Theme.textDim)
                                }
                            }
                        }
                    }
                }
                if let e = startError {
                    Label(e, systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.amberText)
                }
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var prompts: [String] {
        var list = ["Walk me through what this PR does", "What are the risks? Look for bugs", "What should I look at first?"]
        if let key, (model.detail(key)?.failing ?? 0) > 0 { list.append("Why is CI failing?") }
        return list
    }

    private func startOwn() {
        let q = ownQuestion.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty, !starting else { return }
        ownQuestion = ""
        begin(question: q)
    }

    private func begin(question: String) {
        guard let key, let detail = model.detail(key), let t3 = board.t3 else { return }
        starting = true
        startError = nil
        let prompt = PRReviewChat.opening(detail: detail, files: model.files(key), question: question)
        let title = "[🔍 review] \(MateNotifications.oneLine(detail.summary.title, limit: 60)) (\(key.name)#\(key.number))"
        let model = T3Client.configuredModel(for: .agent, board: board)
        let boardID = board.id
        Task {
            do {
                let result = try await T3Client.startThread(projectID: t3.projectID, title: title, prompt: prompt,
                                                            baseBranch: nil, branch: nil, model: model)
                let link = MateLink(threadID: result.id, link: result.link, startedAt: .now)
                store.updateReview(boardID) {
                    var all = $0.threads ?? [:]
                    all[key.id] = link
                    $0.threads = all
                }
            } catch {
                startError = error.localizedDescription
            }
            starting = false
        }
    }

    private func forget() {
        guard let key else { return }
        store.updateReview(board.id) {
            $0.threads?[key.id] = nil
            if $0.threads?.isEmpty == true { $0.threads = nil }
        }
    }

    private var prChatRecovery: ChatCustomRecovery? {
        guard let t3 = board.t3 else { return nil }
        let boardID = board.id
        let agentModel = T3Client.configuredModel(for: .agent, board: board)
        if let buddy {
            let buddyID = buddy.id
            let buddyName = buddy.name
            let buddyEmoji = buddy.emoji
            let repo = key?.repo
            return ChatCustomRecovery(role: .reviewBuddy) { draft, images in
                let result = try await T3Client.startThread(
                    projectID: t3.projectID,
                    title: "[\(buddyEmoji) \(buddyName)] review buddy",
                    prompt: PRReviewChat.buddyOpening(name: buddyName, repo: repo),
                    baseBranch: nil,
                    branch: nil,
                    model: agentModel
                )
                let newLink = MateLink(threadID: result.id, link: result.link, startedAt: .now)
                store.updateReview(boardID) { r in
                    if let idx = r.buddies?.firstIndex(where: { $0.id == buddyID }) {
                        r.buddies?[idx].thread = newLink
                    }
                }
                let hasPending = !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !images.isEmpty
                guard hasPending else { return false }
                let newChat = MateChat.forThread(result.id)
                let sent = await newChat.send(draft, images: images)
                if !sent, newChat.draft.isEmpty, newChat.draftImages.isEmpty {
                    newChat.draft = draft
                    newChat.draftImages = images
                }
                return sent
            }
        }
        if let key, let detail = model.detail(key) {
            let files = model.files(key)
            let title = "[🔍 review] \(MateNotifications.oneLine(detail.summary.title, limit: 60)) (\(key.name)#\(key.number))"
            return ChatCustomRecovery(role: .prChat) { draft, images in
                let message = MateAttachments.messageText(draft, images: images)
                let question = message.isEmpty ? "Let's continue reviewing this PR." : message
                let prompt = PRReviewChat.opening(detail: detail, files: files, question: question)
                let result = try await T3Client.startThread(
                    projectID: t3.projectID,
                    title: title,
                    prompt: prompt,
                    baseBranch: nil,
                    branch: nil,
                    model: agentModel
                )
                let link = MateLink(threadID: result.id, link: result.link, startedAt: .now)
                store.updateReview(boardID) {
                    var all = $0.threads ?? [:]
                    all[key.id] = link
                    $0.threads = all
                }
                return !message.isEmpty
            }
        }
        return nil
    }
}

/// Name a review buddy, pick its emoji, and start its thread (optionally already told about the open PR).
private struct PRNewBuddySheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var board: Board
    var key: PRKey?
    var model: PRReviewModel
    @State private var name = ""
    @State private var emoji = "🧐"
    @State private var starting = false
    @State private var error: String?

    private static let choices = ["🧐", "🔍", "🦉", "🛡️", "🧪", "🐛", "🤖", "🦊", "🐙", "⚡️"]

    var body: some View {
        SheetChrome(
            title: "New Review Buddy",
            systemImage: "person.crop.circle.badge.plus",
            subtitle: "A T3 thread you keep and name. It follows you from PR to PR. Creating it reviews nothing.",
            onCancel: { dismiss() },
            primaryTitle: "Start",
            primaryDisabled: starting || board.t3 == nil || name.trimmingCharacters(in: .whitespaces).isEmpty
                || emoji.trimmingCharacters(in: .whitespaces).isEmpty,
            onPrimary: start
        ) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 8) {
                    TextField("🧐", text: $emoji)
                        .dsFont(.body)
                        .multilineTextAlignment(.center)
                        .panelField()
                        .frame(width: 48)
                    TextField("Name, e.g. \(key?.name ?? "project") reviewer", text: $name)
                        .dsFont(.body)
                        .panelField()
                }
                HStack(spacing: 4) {
                    ForEach(Self.choices, id: \.self) { e in
                        let selected = emoji == e
                        Button(e) { emoji = e }
                            .buttonStyle(.plain)
                            .padding(4)
                            .background(selected ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                            .overlay(
                                RoundedRectangle(cornerRadius: DS.Radius.sm)
                                    .strokeBorder(selected ? Theme.selectionBorder : .clear, lineWidth: 1)
                            )
                    }
                }
                if let error {
                    Label(error, systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.amberText)
                }
            }
            .padding(16)
        } footerLeading: {
            if starting {
                ProgressView().controlSize(.small)
            } else if board.t3 == nil {
                Text("Link a T3 Code project in Board Settings first.")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.amberText)
            }
        }
        .frame(minWidth: 440, idealWidth: 440, minHeight: 240)
    }

    private func start() {
        guard let t3 = board.t3 else { return }
        starting = true
        error = nil
        let n = name.trimmingCharacters(in: .whitespaces)
        let e = String(emoji.trimmingCharacters(in: .whitespaces).prefix(2))
        let agentModel = T3Client.configuredModel(for: .agent, board: board)
        let boardID = board.id, repo = key?.repo
        Task {
            do {
                let result = try await T3Client.startThread(
                    projectID: t3.projectID, title: "[\(e) \(n)] review buddy",
                    prompt: PRReviewChat.buddyOpening(name: n, repo: repo),
                    baseBranch: nil, branch: nil, model: agentModel)
                let made = PRReviewBuddy(name: n, emoji: e, thread: MateLink(threadID: result.id, link: result.link, startedAt: .now))
                store.updateReview(boardID) {
                    $0.buddies = ($0.buddies ?? []) + [made]
                    $0.activeBuddy = made.id
                    $0.chatHidden = nil
                }
                dismiss()
            } catch { self.error = error.localizedDescription }
            starting = false
        }
    }
}
