import SwiftUI

/// Live state of one master thread, shared by the chat panel and the status chip.
@MainActor
@Observable
final class MasterChat {
    private static var cache: [String: MasterChat] = [:]

    static func forThread(_ id: String) -> MasterChat {
        if let c = cache[id] { return c }
        let c = MasterChat(threadID: id)
        cache[id] = c
        return c
    }

    let threadID: String
    private(set) var snapshot: T3ThreadSnapshot?
    private(set) var messages: [T3Message] = []
    private(set) var error: String?
    private(set) var loaded = false
    /// Message being sent, shown as an optimistic bubble.
    private(set) var pending: String?
    @ObservationIgnored private var refreshing = false

    init(threadID: String) { self.threadID = threadID }

    var status: AgentStatus? { snapshot?.status }
    var isActive: Bool { snapshot?.status.isActive == true || pending != nil }
    var needsInput: Bool { snapshot.map { $0.status == .waiting || $0.pendingRequestCount > 0 } ?? false }

    func refresh(messages count: Int = 30) async {
        guard !refreshing else { return }
        refreshing = true
        defer { refreshing = false }
        do {
            let r = try await T3Client.conversation(threadID: threadID, messages: count)
            snapshot = r.snapshot
            if count > 0 { messages = r.messages }
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
        loaded = true
    }

    func send(_ text: String) async {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, pending == nil else { return }
        pending = trimmed
        do {
            try await T3Client.send(threadID: threadID, message: trimmed)
            error = nil
            // Give T3 a moment to record the message so the optimistic bubble hands over cleanly.
            for _ in 0..<5 {
                await refresh()
                if messages.contains(where: { $0.isUser && $0.text.trimmingCharacters(in: .whitespacesAndNewlines) == trimmed }) { break }
                try? await Task.sleep(for: .milliseconds(600))
            }
        } catch {
            self.error = error.localizedDescription
        }
        pending = nil
    }
}

/// Small status shown in the board's stats bar.
struct MasterStatusLabel: View {
    var board: Board

    var body: some View {
        if let m = board.master {
            let chat = MasterChat.forThread(m.threadID)
            HStack(spacing: 5) {
                Image(systemName: "crown.fill").foregroundStyle(Theme.amber)
                if chat.needsInput {
                    Text("Master needs you").fontWeight(.semibold).foregroundStyle(Theme.amber)
                } else if chat.isActive {
                    Spinner(color: Theme.amber, size: 9)
                    Text("Master working").foregroundStyle(Theme.text)
                } else {
                    Text("Master").foregroundStyle(Theme.textDim)
                    if let s = chat.status, s != .unknown, s != .idle, s != .completed {
                        Text(s.rawValue).foregroundStyle(s.isFinishedBadly ? Theme.red : Theme.textFaint)
                    }
                }
            }
            .task(id: m.threadID) {
                // Slow background check; the open panel polls faster.
                while !Task.isCancelled {
                    await chat.refresh(messages: chat.loaded ? 0 : 30)
                    try? await Task.sleep(for: .seconds(15))
                }
            }
        }
    }
}

struct MasterPanel: View {
    @Environment(AppStore.self) private var store
    var board: Board
    @Binding var editingBoard: Board?
    @State private var starting = false
    @State private var startError: String?
    @State private var pickingThread = false

    var body: some View {
        VStack(spacing: 0) {
            header
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if let m = board.master {
                MasterConversation(board: board, chat: MasterChat.forThread(m.threadID))
                    .id(m.threadID)
            } else {
                emptyState
            }
        }
        .background(Theme.column)
        .sheet(isPresented: $pickingThread) {
            ThreadPicker(board: board) { t in
                store.setMaster(MasterLink(threadID: t.id, link: t.link, startedAt: .now), for: board.id)
            }
        }
    }

    // MARK: Header

    private var header: some View {
        HStack(spacing: 8) {
            Image(systemName: "crown.fill").foregroundStyle(Theme.amber)
            Text("Master").font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.text)
            if let m = board.master {
                MasterStatusChip(chat: MasterChat.forThread(m.threadID))
            }
            Spacer()
            if let m = board.master {
                let chat = MasterChat.forThread(m.threadID)
                Button("Open in T3") { T3Client.open(link: chat.snapshot?.link ?? m.link) }
                    .buttonStyle(CardButtonStyle())
                    .disabled((chat.snapshot?.link ?? m.link) == nil)
                Menu {
                    Button("Use Another Thread…") { pickingThread = true }
                    Button("Start New Master Session") { Task { await startMaster() } }
                        .disabled(board.t3 == nil)
                    Button("Copy Board Link") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(DeepLink.board(board.id).string, forType: .string)
                    }
                    Divider()
                    Button("Remove Master", role: .destructive) { store.setMaster(nil, for: board.id) }
                } label: {
                    Image(systemName: "ellipsis.circle").foregroundStyle(Theme.textDim)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
            }
            Button { store.masterPanelOpen = false } label: {
                Image(systemName: "xmark").font(.system(size: 10, weight: .bold)).foregroundStyle(Theme.textDim)
            }
            .buttonStyle(.plain)
            .help("Close")
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
    }

    // MARK: No master yet

    @ViewBuilder
    private var emptyState: some View {
        VStack(spacing: 14) {
            Spacer()
            Image(systemName: "crown").font(.system(size: 30)).foregroundStyle(Theme.amber.opacity(0.8))
            Text("No master for this board").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
            if board.t3 == nil {
                Text("A master is a T3 Code thread that plans and coordinates this board through Clawban's MCP tools. "
                     + "Link the board to a T3 Code project first.")
                    .multilineTextAlignment(.center).font(.callout).foregroundStyle(Theme.textDim)
                Button("Board Settings…") { editingBoard = board }
                    .buttonStyle(CardButtonStyle(prominent: true))
            } else {
                Text("Start a T3 Code thread in \(board.t3!.projectTitle) that keeps this board current: plans work into "
                     + "cards, keeps Linear in sync, starts agents when you ask and reports progress.")
                    .multilineTextAlignment(.center).font(.callout).foregroundStyle(Theme.textDim)
                Button {
                    Task { await startMaster() }
                } label: {
                    HStack(spacing: 6) {
                        if starting { Spinner(color: .white, size: 10) } else { Image(systemName: "sparkles") }
                        Text(starting ? "Starting…" : "Start master session")
                    }
                }
                .buttonStyle(CardButtonStyle(tint: Theme.amber, prominent: true))
                .disabled(starting)
                .shimmer(starting)
                Button("Use existing thread…") { pickingThread = true }
                    .buttonStyle(CardButtonStyle())
            }
            if let startError {
                Label(startError, systemImage: "exclamationmark.octagon.fill")
                    .font(.caption).foregroundStyle(Theme.red).multilineTextAlignment(.center)
            }
            Spacer()
        }
        .padding(24)
        .frame(maxWidth: .infinity)
    }

    private func startMaster() async {
        starting = true
        startError = nil
        defer { starting = false }
        do {
            _ = try await MasterSession.start(boardID: board.id, store: store)
        } catch {
            startError = error.localizedDescription
        }
    }
}

struct MasterStatusChip: View {
    var chat: MasterChat

    var body: some View {
        HStack(spacing: 4) {
            if chat.needsInput {
                PulseDot(color: Theme.amber, size: 6)
                Text("needs you").foregroundStyle(Theme.amber)
            } else if chat.isActive {
                Spinner(color: Theme.blue, size: 9)
                Text(chat.pending != nil ? "sending" : "working").foregroundStyle(Theme.blue)
            } else if let s = chat.status {
                Circle().fill(s.isFinishedBadly ? Theme.red : Theme.green.opacity(0.8)).frame(width: 6, height: 6)
                Text(s == .unknown ? "…" : s.rawValue.replacingOccurrences(of: "_", with: " ")).foregroundStyle(Theme.textDim)
            }
        }
        .font(.system(size: 11, weight: .medium))
    }
}

// MARK: Conversation

struct MasterConversation: View {
    var board: Board
    var chat: MasterChat
    @Environment(AppStore.self) private var store
    @State private var draft = ""
    @FocusState private var composerFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        if !chat.loaded {
                            ForEach(0..<3, id: \.self) { i in
                                RoundedRectangle(cornerRadius: 10).fill(Theme.card)
                                    .frame(width: [220, 280, 160][i], height: 44)
                                    .frame(maxWidth: .infinity, alignment: i == 1 ? .trailing : .leading)
                                    .shimmer()
                            }
                        } else if chat.messages.isEmpty && chat.pending == nil {
                            Text(chat.snapshot?.status == .missing ? "T3 can't find this thread any more."
                                 : "No messages yet.")
                                .font(.callout).foregroundStyle(Theme.textDim)
                                .frame(maxWidth: .infinity).padding(.top, 30)
                        }
                        ForEach(Array(chat.messages.enumerated()), id: \.offset) { _, m in
                            MessageBubble(text: m.text, isUser: m.isUser)
                        }
                        if let p = chat.pending {
                            MessageBubble(text: p, isUser: true).shimmer().opacity(0.8)
                        }
                        if chat.snapshot?.status.isActive == true && chat.pending == nil {
                            HStack(spacing: 6) {
                                Spinner(color: Theme.blue, size: 10)
                                Text("Working…").font(.caption).foregroundStyle(Theme.textDim)
                            }
                            .padding(.leading, 4)
                        }
                        Color.clear.frame(height: 1).id("bottom")
                    }
                    .padding(12)
                }
                .onChange(of: chat.messages.count) { _, _ in withAnimation { proxy.scrollTo("bottom", anchor: .bottom) } }
                .onChange(of: chat.pending) { _, _ in withAnimation { proxy.scrollTo("bottom", anchor: .bottom) } }
                .onAppear { proxy.scrollTo("bottom", anchor: .bottom) }
            }
            if let e = chat.error {
                Label(e, systemImage: "exclamationmark.triangle.fill")
                    .font(.caption).foregroundStyle(Theme.amber).lineLimit(3)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 12).padding(.vertical, 6)
                    .background(Theme.amber.opacity(0.08))
            }
            Rectangle().fill(Theme.hairline).frame(height: 1)
            composer
        }
        .task(id: chat.threadID) {
            while !Task.isCancelled {
                await chat.refresh()
                if let link = chat.snapshot?.link, let m = store.board(board.id)?.master,
                   m.threadID == chat.threadID, m.link != link {
                    store.setMaster(MasterLink(threadID: m.threadID, link: link, startedAt: m.startedAt), for: board.id)
                }
                let fast = chat.isActive || chat.needsInput
                try? await Task.sleep(for: .seconds(fast ? 3 : 15))
            }
        }
    }

    private var composer: some View {
        VStack(alignment: .trailing, spacing: 6) {
            ZStack(alignment: .topLeading) {
                if draft.isEmpty {
                    Text("Message the master…").foregroundStyle(Theme.textFaint)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .allowsHitTesting(false)
                }
                TextEditor(text: $draft)
                    .scrollContentBackground(.hidden)
                    .focused($composerFocused)
                    .frame(minHeight: 38, maxHeight: 120)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .font(.system(size: 12.5))
            .foregroundStyle(Theme.text)
            .padding(8)
            .background(Theme.card, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8)
                .strokeBorder(composerFocused ? Theme.blue.opacity(0.5) : Theme.hairlineStrong, lineWidth: 0.75))
            HStack {
                Text("⌘↩ to send").font(.caption2).foregroundStyle(Theme.textFaint)
                Spacer()
                Button {
                    send()
                } label: {
                    Label("Send", systemImage: "paperplane.fill")
                }
                .buttonStyle(CardButtonStyle(tint: Theme.blue, prominent: true))
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || chat.pending != nil)
            }
        }
        .padding(10)
    }

    private func send() {
        let text = draft
        draft = ""
        Task { await chat.send(text) }
    }
}

struct MessageBubble: View {
    var text: String
    var isUser: Bool

    private var rendered: AttributedString {
        (try? AttributedString(markdown: text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)))
            ?? AttributedString(text)
    }

    var body: some View {
        HStack {
            if isUser { Spacer(minLength: 40) }
            Text(rendered)
                .font(.system(size: 12.5))
                .foregroundStyle(Theme.text)
                .textSelection(.enabled)
                .tint(Theme.cyan)
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(isUser ? Theme.blue.opacity(0.22) : Theme.card, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10)
                    .strokeBorder(isUser ? Theme.blue.opacity(0.35) : Theme.hairline, lineWidth: 0.75))
            if !isUser { Spacer(minLength: 40) }
        }
        .frame(maxWidth: .infinity, alignment: isUser ? .trailing : .leading)
    }
}

// MARK: Thread picker

struct ThreadPicker: View {
    var board: Board
    var onPick: (T3ThreadSummary) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var threads: [T3ThreadSummary] = []
    @State private var loading = true
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Use an existing T3 thread as master").font(.headline)
            if let t3 = board.t3 {
                Text("Threads in \(t3.projectTitle), newest first.").font(.caption).foregroundStyle(.secondary)
            }
            Group {
                if loading {
                    HStack { Spinner(); Text("Loading threads…").foregroundStyle(.secondary) }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let error {
                    Text(error).foregroundStyle(.red).frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if threads.isEmpty {
                    Text("No threads in this project yet.").foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    List(threads) { t in
                        Button {
                            onPick(t)
                            dismiss()
                        } label: {
                            HStack {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(t.title).lineLimit(1)
                                    Text(t.updatedAt.map { $0.formatted(.relative(presentation: .named)) } ?? "")
                                        .font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Text(t.status.rawValue).font(.caption).foregroundStyle(t.status.isActive ? .blue : .secondary)
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .frame(height: 320)
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(16)
        .frame(width: 460)
        .task {
            guard let t3 = board.t3 else {
                error = "Link the board to a T3 Code project first."
                loading = false
                return
            }
            do { threads = try await T3Client.threads(projectID: t3.projectID) } catch { self.error = error.localizedDescription }
            loading = false
        }
    }
}
