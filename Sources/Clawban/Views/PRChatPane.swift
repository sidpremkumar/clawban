import SwiftUI

/// The chat about the open PR: one T3 thread per PR, started with the PR's description, files and open threads. ⌘-click
/// a file, a line, a comment or a check anywhere in the review view to put it in the composer.
struct PRChatPane: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    var key: PRKey
    var model: PRReviewModel
    var openBoardSettings: () -> Void
    @State private var starting = false
    @State private var startError: String?
    @State private var newBuddyOpen = false

    private var config: PRReviewConfig { board.review ?? PRReviewConfig() }
    private var buddy: PRReviewBuddy? { config.shownBuddy }
    private var thread: MateLink? { buddy?.thread ?? board.review?.thread(for: key) }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                if let buddy { Text(buddy.emoji) } else {
                    Image(systemName: "bubble.left.and.text.bubble.right").foregroundStyle(Theme.accent)
                }
                Text(buddy?.name ?? "Talk through this PR").uiFont(size: 13, weight: .semibold).lineLimit(1)
                Spacer()
                Menu {
                    Button { setBuddy(nil) } label: {
                        if buddy == nil { Label("This PR's own thread", systemImage: "checkmark") } else { Text("This PR's own thread") }
                    }
                    if !config.allBuddies.isEmpty { Divider() }
                    ForEach(config.allBuddies) { b in
                        Button { setBuddy(b.id) } label: {
                            let t = "\(b.emoji) \(b.name) (\(b.prs.count))"
                            if b.id == buddy?.id { Label(t, systemImage: "checkmark") } else { Text(t) }
                        }
                    }
                    Divider()
                    Button("New Review Buddy…") { newBuddyOpen = true }
                    if let buddy {
                        if buddy.prs.contains(key.id) { Button("Detach This PR from \(buddy.name)") { detach(buddy) } }
                    }
                    if let link = thread?.link, let url = URL(string: link) {
                        Button("Open in T3 Code") { AgentOpener.openT3Link(url.absoluteString) }
                    }
                    if buddy != nil {
                        Divider()
                        Button("Remove \(buddy?.name ?? "Buddy") From This Board", role: .destructive) { removeBuddy() }
                    } else if thread != nil {
                        Divider()
                        Button("Start a New Thread") { forget() }
                    }
                } label: { Image(systemName: "ellipsis") }
                    .menuStyle(.button).buttonStyle(.borderless).menuIndicator(.hidden)
                Button {
                    store.updateReview(board.id) { $0.chatHidden = true }
                } label: { Image(systemName: "xmark") }
                    .buttonStyle(.borderless).help("Hide the chat")
            }
            .padding(.horizontal, 12).padding(.vertical, 9)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if let buddy, !buddy.prs.contains(key.id) { attachBar(buddy) }
            if let thread {
                let chat = MateChat.forThread(thread.threadID)
                MateConversation(board: board, chat: chat, who: "agent")
                    .id(thread.threadID)
                    .modifier(MateThreadPolling(boardID: board.id, mateLink: thread, workspaceRoot: board.t3?.workspaceRoot,
                                                updateMateLink: false))
            } else {
                start
            }
        }
        .background(Theme.canvas)
        .sheet(isPresented: $newBuddyOpen) {
            PRNewBuddySheet(board: board, key: key, model: model)
        }
    }

    // MARK: Review buddies

    private func attachBar(_ b: PRReviewBuddy) -> some View {
        HStack(spacing: 8) {
            Text("\(b.name) hasn't seen this PR").uiFont(.caption).foregroundStyle(Theme.textDim)
            Spacer()
            if starting { ProgressView().controlSize(.mini) }
            Button("Attach \(key.name)#\(key.number)") { attach(b) }
                .controlSize(.small).disabled(starting || model.detail(key) == nil)
        }
        .padding(.horizontal, 12).padding(.vertical, 6)
        .background(Theme.toolbar)
    }

    private func setBuddy(_ id: UUID?) {
        store.updateReview(board.id) { $0.activeBuddy = id }
    }

    /// Tell the buddy's thread about this PR once; it keeps it after that, and the PR can sit on other buddies too.
    private func attach(_ b: PRReviewBuddy) {
        guard let detail = model.detail(key) else { return }
        starting = true
        startError = nil
        let message = PRReviewChat.attachMessage(detail: detail, files: model.files(key))
        let boardID = board.id, id = b.id, prID = key.id
        Task {
            do {
                try await T3Client.send(threadID: b.thread.threadID, message: message)
                store.updateReview(boardID) { r in
                    guard let i = r.buddies?.firstIndex(where: { $0.id == id }), r.buddies?[i].prs.contains(prID) == false else { return }
                    r.buddies?[i].prs.append(prID)
                }
            } catch { startError = error.localizedDescription }
            starting = false
        }
    }

    private func detach(_ b: PRReviewBuddy) {
        let id = b.id, prID = key.id
        store.updateReview(board.id) { r in
            guard let i = r.buddies?.firstIndex(where: { $0.id == id }) else { return }
            r.buddies?[i].prs.removeAll { $0 == prID }
        }
    }

    /// Forget the buddy here; its T3 thread is left alone (open it in T3 Code to archive it).
    private func removeBuddy() {
        guard let id = buddy?.id else { return }
        store.updateReview(board.id) { r in
            r.buddies?.removeAll { $0.id == id }
            if r.buddies?.isEmpty == true { r.buddies = nil }
            if r.activeBuddy == id { r.activeBuddy = nil }
        }
    }

    // MARK: Starting

    private var start: some View {
        VStack(alignment: .leading, spacing: 12) {
            Spacer()
            if board.t3 == nil {
                Text("Link a T3 Code project to chat").uiFont(size: 14, weight: .semibold)
                Text("The chat is a T3 Code thread. Pick the project (usually the repo this PR is in) in Board Settings.")
                    .uiFont(.callout).foregroundStyle(Theme.textDim)
                Button("Board Settings…", action: openBoardSettings)
            } else if !T3Client.isInstalled {
                Text("T3 Code isn't installed").uiFont(size: 14, weight: .semibold)
                Text("Install T3 Code to talk through pull requests with an agent.").uiFont(.callout).foregroundStyle(Theme.textDim)
            } else {
                Text("Ask about this PR").uiFont(size: 14, weight: .semibold)
                Text("A T3 thread starts with the title, description, changed files and open review threads. "
                     + "⌘-click a file, a diff line, a comment or a failing check to bring it into the message.")
                    .uiFont(.callout).foregroundStyle(Theme.textDim)
                ForEach(prompts, id: \.self) { q in
                    Button { begin(question: q) } label: {
                        Text(q).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .buttonStyle(.bordered).controlSize(.large)
                    .disabled(starting || model.detail(key) == nil)
                }
                if starting { HStack { ProgressView().controlSize(.small); Text("Starting the thread…").uiFont(.caption) } }
            }
            if let e = startError {
                Label(e, systemImage: "exclamationmark.triangle.fill").uiFont(.caption).foregroundStyle(Theme.amber)
            }
            Spacer()
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }

    private var prompts: [String] {
        var list = ["Walk me through what this PR does", "What are the risks? Look for bugs", "What should I look at first?"]
        if (model.detail(key)?.failing ?? 0) > 0 { list.append("Why is CI failing?") }
        return list
    }

    private func begin(question: String) {
        guard let detail = model.detail(key), let t3 = board.t3 else { return }
        starting = true
        startError = nil
        let prompt = PRReviewChat.opening(detail: detail, files: model.files(key), question: question)
        let title = "[🔍 review] \(MateNotifications.oneLine(detail.summary.title, limit: 60)) (\(key.name)#\(key.number))"
        let model = T3Client.configuredModel(for: .agent, board: board)
        let boardID = board.id, key = key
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
        let key = key
        store.updateReview(board.id) {
            $0.threads?[key.id] = nil
            if $0.threads?.isEmpty == true { $0.threads = nil }
        }
    }
}

/// Name a review buddy, pick its emoji, and start its thread (optionally already told about the open PR).
private struct PRNewBuddySheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var board: Board
    var key: PRKey
    var model: PRReviewModel
    @State private var name = ""
    @State private var emoji = "🧐"
    @State private var attachThis = true
    @State private var starting = false
    @State private var error: String?

    private static let choices = ["🧐", "🔍", "🦉", "🛡️", "🧪", "🐛", "🤖", "🦊", "🐙", "⚡️"]

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("New review buddy").uiFont(size: 15, weight: .semibold)
            Text("One T3 thread you keep around for a whole project's reviews. Attach it to as many PRs as you like.")
                .uiFont(.callout).foregroundStyle(Theme.textDim)
            HStack {
                TextField("🧐", text: $emoji).frame(width: 44).multilineTextAlignment(.center)
                TextField("Name, e.g. \(key.name) reviewer", text: $name)
            }
            .textFieldStyle(.roundedBorder)
            HStack(spacing: 4) {
                ForEach(Self.choices, id: \.self) { e in
                    Button(e) { emoji = e }.buttonStyle(.plain).padding(3)
                        .background(RoundedRectangle(cornerRadius: 5).fill(emoji == e ? Theme.card : .clear))
                }
            }
            Toggle("Attach \(key.name)#\(key.number) now", isOn: $attachThis)
            if let error { Label(error, systemImage: "exclamationmark.triangle.fill").uiFont(.caption).foregroundStyle(Theme.amber) }
            HStack {
                if board.t3 == nil { Text("Link a T3 Code project in Board Settings first.").uiFont(.caption).foregroundStyle(Theme.amber) }
                Spacer()
                if starting { ProgressView().controlSize(.small) }
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Start") { start() }.keyboardShortcut(.defaultAction)
                    .disabled(starting || board.t3 == nil || name.trimmingCharacters(in: .whitespaces).isEmpty
                              || emoji.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(18).frame(width: 440)
    }

    private func start() {
        guard let t3 = board.t3 else { return }
        starting = true
        error = nil
        let n = name.trimmingCharacters(in: .whitespaces)
        let e = String(emoji.trimmingCharacters(in: .whitespaces).prefix(2))
        let detail = attachThis ? model.detail(key) : nil
        let files = model.files(key)
        let agentModel = T3Client.configuredModel(for: .agent, board: board)
        let boardID = board.id, key = key
        Task {
            do {
                let result = try await T3Client.startThread(
                    projectID: t3.projectID, title: "[\(e) \(n)] review buddy",
                    prompt: PRReviewChat.buddyOpening(name: n, repo: key.repo),
                    baseBranch: nil, branch: nil, model: agentModel)
                var buddy = PRReviewBuddy(name: n, emoji: e, thread: MateLink(threadID: result.id, link: result.link, startedAt: .now))
                if let detail {
                    try? await T3Client.send(threadID: result.id, message: PRReviewChat.attachMessage(detail: detail, files: files))
                    buddy.prs = [key.id]
                }
                let made = buddy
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
