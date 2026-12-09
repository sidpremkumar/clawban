import SwiftUI

struct ContentView: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.openWindow) private var openWindow
    @State private var showingNewBoard = false
    @State private var editingBoard: Board?
    @State private var showingAgentSearch = false
    /// The pasted link ⌘K opens with, if it was opened by a paste.
    @State private var searchSeed = ""
    /// Read once at launch: feeding the live width back as `ideal` would fight the user's drag.
    @State private var sidebarWidth = PanelWidth.sidebar.saved()
    @State private var sidebarSaver = SidebarWidthSaver()

    var body: some View {
        @Bindable var store = store
        NavigationSplitView {
            SidebarView(showingNewBoard: $showingNewBoard, editingBoard: $editingBoard)
                .navigationSplitViewColumnWidth(min: PanelWidth.sidebar.min, ideal: sidebarWidth, max: PanelWidth.sidebar.max)
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { sidebarSaver.resized($0) }
        } detail: {
            if let board = store.board(store.selectedBoardID) {
                // No `.id(board.id)`: BoardView keeps its toolbar across boards and keeps recent canvases alive.
                BoardView(board: board, editingBoard: $editingBoard)
            } else {
                ContentUnavailableView {
                    Label("No board", systemImage: "rectangle.3.group")
                } description: {
                    Text("Make a board for chores, or link one to a Linear project.")
                } actions: {
                    Button("New Board…") { showingNewBoard = true }
                }
            }
        }
        .containerBackground(Theme.canvas, for: .window)
        .toolbarBackground(Theme.canvas, for: .windowToolbar)
        // The card panel lives in BoardView, over the board's trailing edge.
        .background { CloseCardPanelShortcut() }
        .sheet(isPresented: $showingNewBoard) {
            BoardSettingsSheet(existing: nil)
        }
        .sheet(item: $editingBoard) { board in
            BoardSettingsSheet(existing: board)
        }
        .sheet(isPresented: $showingAgentSearch, onDismiss: { searchSeed = "" }) {
            AgentSearchSheet(initialQuery: searchSeed)
        }
        .background { PastedLinkRouter(store: store) { text in
            guard !showingNewBoard, editingBoard == nil, !showingAgentSearch else { return }
            searchSeed = text
            showingAgentSearch = true
        } }
        .onAppear {
            Navigator.openMainWindow = { [openWindow] in openWindow(id: "main") }
            Navigator.mainWindowAppeared()
            AgentSearchRequest.mainWindowShown = true
            if AgentSearchRequest.pending {
                AgentSearchRequest.pending = false
                showingAgentSearch = true
            }
        }
        .onDisappear { AgentSearchRequest.mainWindowShown = false }
        .onReceive(NotificationCenter.default.publisher(for: .findAgent)) { _ in
            // ⌘K toggles; it waits while another sheet is up.
            if showingAgentSearch { showingAgentSearch = false }
            else if !showingNewBoard && editingBoard == nil { showingAgentSearch = true }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            let boardID = store.selectedBoardID
            Task { await agents.refreshOnActivation(boardID: boardID) }
        }
        .onReceive(NotificationCenter.default.publisher(for: .newBoard)) { _ in showingNewBoard = true }
        .onReceive(NotificationCenter.default.publisher(for: .editBoard)) { _ in
            editingBoard = store.board(store.selectedBoardID)
        }
    }
}

/// Saves the sidebar's width once the user stops dragging it. The split view reports no drag end, so this
/// waits for the width to settle. A class, so resizes don't re-evaluate ContentView.
@MainActor
final class SidebarWidthSaver {
    private var task: Task<Void, Never>?

    func resized(_ width: CGFloat) {
        task?.cancel()
        // Collapsed or mid-collapse: keep the last real width.
        guard width >= PanelWidth.sidebar.min - 1 else { return }
        task = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            PanelWidth.sidebar.save(width)
        }
    }
}

/// ⌘K from the menu: shows the agent search in the main window, opening the window first if it's closed.
@MainActor
enum AgentSearchRequest {
    static var mainWindowShown = false
    static var pending = false

    static func show(openMainWindow: () -> Void) {
        if mainWindowShown {
            NotificationCenter.default.post(name: .findAgent, object: nil)
        } else {
            pending = true
            openMainWindow()
        }
    }
}

struct SidebarView: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Binding var showingNewBoard: Bool
    @Binding var editingBoard: Board?
    @State private var confirmDelete: Board?

    var body: some View {
        @Bindable var store = store
        List(selection: $store.selectedBoardID) {
            let personal = store.boards.filter { !$0.isLinear }
            let linked = store.boards.filter(\.isLinear)
            Section("Boards") {
                ForEach(personal) { row($0) }
                    .onMove { from, to in move(personal, from, to) }
            }
            if !linked.isEmpty {
                Section("Linear") {
                    ForEach(linked) { row($0) }
                        .onMove { from, to in move(linked, from, to) }
                }
            }
            ForEach(store.agentCardsByGroup, id: \.group) { entry in
                Section {
                    ForEach(entry.cards) { agentRow($0) }
                } header: {
                    Text("\(entry.group.title) · \(entry.cards.count)")
                }
            }
        }
        .listStyle(.sidebar)
        // Backstop: if a click still selects an agent row (its id isn't a board), undo that and treat it as the click.
        .onChange(of: store.selectedBoardID) { old, new in
            guard let new, store.board(new) == nil, let card = store.card(new) else { return }
            store.selectedBoardID = old
            openAgent(card)
        }
        .scrollContentBackground(.hidden)
        .background(Theme.sidebar)
        .safeAreaInset(edge: .bottom) { statusFooter }
        .toolbar {
            ToolbarItem {
                Button { showingNewBoard = true } label: { Label("New Board", systemImage: "plus") }
                    .help("New board (⇧⌘N)")
            }
        }
        .confirmationDialog("Delete “\(confirmDelete?.name ?? "")”?", isPresented: Binding(
            get: { confirmDelete != nil }, set: { if !$0 { confirmDelete = nil } }), presenting: confirmDelete) { b in
            Button("Delete Board", role: .destructive) { store.deleteBoard(b.id) }
        } message: { b in
            Text(b.isLinear
                 ? "Removes the board from Clawban. Issues in Linear are not touched."
                 : "Deletes the board and its cards. This can't be undone.")
        }
    }

    /// Click opens the thread in T3 Code; the board view is one right-click away. To Review rows also get a
    /// trailing Review button, a sibling of the row's button so its click doesn't open T3.
    private func agentRow(_ card: Card) -> some View {
        HStack(spacing: 4) {
            Button { openAgent(card) } label: {
                let yourTurn = store.awaitsUser(card)
                HStack(spacing: 6) {
                    if card.agent?.isWorking == true {
                        Spinner(color: card.agent?.tint(awaitingUser: yourTurn) ?? .secondary, size: 10, lineWidth: 1.5)
                            .frame(width: 14)
                    } else {
                        Image(systemName: card.agent?.symbol(awaitingUser: yourTurn) ?? "gearshape")
                            .foregroundStyle(card.agent?.tint(awaitingUser: yourTurn) ?? .secondary)
                    }
                    Text(card.title).lineLimit(1)
                    if store.agentGroup(card) == .recentlyFinished {
                        Spacer(minLength: 2)
                        Circle().fill(Color.accentColor).frame(width: 6, height: 6)
                            .help("Finished since you last opened it in T3")
                    }
                    if let status = reviewStatus(card) {
                        Spacer(minLength: 2)
                        ReviewStatusIndicators(status: status)
                    }
                }
                // The whole row is the button, not just the icon and text.
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(agentHelp(card))
            if store.isToReview(card), let prs = card.agent?.pullRequests {
                PRReviewButton(pullRequests: prs, style: .compact)
            }
        }
        // Agent rows aren't list selections: the list's selection is the board, and a card's id there means "No board".
        .selectionDisabled()
        .contextMenu {
            if let link = card.agent?.link {
                Button("Open in T3 Code") { T3Client.open(link: link) }
            }
            Button("Show on Board in Clawban") {
                store.selectedBoardID = card.boardID
                store.selectedCardID = card.id
            }
            if card.agent?.hasUnreadFinish() == true {
                Divider()
                Button("Mark as Read") { store.markFinishRead(cardID: card.id) }
            }
        }
    }

    /// Open the agent's thread in T3 Code, or show its card when it has no thread link.
    private func openAgent(_ card: Card) {
        if card.agent?.hasUnreadFinish() == true { store.markFinishRead(cardID: card.id) }
        if let link = card.agent?.link {
            T3Client.open(link: link)
        } else {
            store.selectedBoardID = card.boardID
            store.selectedCardID = card.id
        }
    }

    /// PR status for a To Review row, from the details the PR cache already fetched (no extra gh calls).
    private func reviewStatus(_ card: Card) -> PRLogic.ReviewStatus? {
        guard store.isToReview(card), let prs = card.agent?.pullRequests else { return nil }
        return PRLogic.reviewStatus(prs.map { ($0, agents.prs.box($0.url).details) })
    }

    private func agentHelp(_ card: Card) -> String {
        let action = card.agent?.link == nil ? "Show on the board"
            : "Open in T3 Code (right-click to show it on the board)"
        if let status = reviewStatus(card) { return "\(status.text)\n\(action)" }
        if store.hasFailedAgent(card) {
            return "\(card.agent?.failure ?? T3Failures.genericMessage)\n\(action) to Retry there"
        }
        guard let bg = card.agent?.backgroundWork, card.agent?.isBackgroundWorking == true else { return action }
        return "T3: Waiting · \(AgentHold.t3Wording(bg))\n\(action)"
    }

    private func move(_ subset: [Board], _ from: IndexSet, _ to: Int) {
        var ordered = subset
        ordered.move(fromOffsets: from, toOffset: to)
        // Sections are filtered separately, so order only has to hold within one.
        for (i, b) in ordered.enumerated() {
            var nb = b
            nb.sortOrder = Double(i)
            store.updateBoard(nb)
        }
    }

    @ViewBuilder
    private func row(_ board: Board) -> some View {
        let count = store.cards(in: board.id).filter { c in
            let role = board.columns.first { $0.id == c.columnID }?.role
            return role != .done && role != .canceled
        }.count
        let waiting = board.cardsNeedingUser(store.cards(in: board.id)).count
        Label {
            HStack {
                Text(board.name).lineLimit(1)
                Spacer()
                if board.master != nil {
                    Image(systemName: "crown.fill").font(.caption2).foregroundStyle(Theme.amber.opacity(0.85))
                        .help("This board has a master T3 thread")
                }
                if board.linear?.lastSyncError != nil {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.yellow)
                        .help(board.linear?.lastSyncError ?? "")
                }
                if waiting > 0 {
                    Image(systemName: "questionmark.bubble.fill").foregroundStyle(.orange)
                        .help("\(waiting) card(s) need you: an agent needs input or finished without a PR")
                }
            }
        } icon: {
            BoardIconView(board: board, size: 16)
        }
        .badge(count)
        .tag(board.id)
        .contextMenu {
            Button("Board Settings…") { editingBoard = board }
            if board.isLinear {
                Button("Sync Now") { Task { await linear.sync(boardID: board.id) } }
            }
            Divider()
            Button("Delete Board…", role: .destructive) { confirmDelete = board }
        }
    }

    private var statusFooter: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Circle().fill(t3Color).frame(width: 7, height: 7)
                Text(t3Text).font(.caption).foregroundStyle(.secondary)
            }
            HStack(spacing: 6) {
                if linear.isSyncing {
                    ProgressView().controlSize(.mini)
                } else {
                    Circle().fill(linear.lastError == nil ? (linear.isConfigured ? .green : .gray) : .yellow)
                        .frame(width: 7, height: 7)
                }
                Text(linearText).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    .help(linear.lastError ?? "")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
    }

    private var t3Color: Color {
        switch agents.t3Reachable {
        case true?: .green
        case false?: .red
        case nil: T3Client.isInstalled ? .gray : .red
        }
    }

    private var t3Text: String {
        if !T3Client.isInstalled { return "T3 Code CLI not found" }
        switch agents.t3Reachable {
        case true?: return "T3 Code connected"
        case false?: return "T3 Code not reachable"
        case nil: return "T3 Code idle"
        }
    }

    private var linearText: String {
        if !linear.isConfigured { return "Linear: add API key in Settings" }
        if linear.isSyncing { return "Syncing with Linear…" }
        if linear.lastError != nil { return "Linear sync error" }
        if let t = linear.lastSyncedAt { return "Linear synced \(t.formatted(.relative(presentation: .named)))" }
        return "Linear ready"
    }
}
