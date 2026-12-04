import SwiftUI

struct ContentView: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.openWindow) private var openWindow
    @State private var showingNewBoard = false
    @State private var editingBoard: Board?

    var body: some View {
        @Bindable var store = store
        NavigationSplitView {
            SidebarView(showingNewBoard: $showingNewBoard, editingBoard: $editingBoard)
                .navigationSplitViewColumnWidth(min: 200, ideal: 230, max: 320)
        } detail: {
            if let board = store.board(store.selectedBoardID) {
                BoardView(board: board, editingBoard: $editingBoard)
                    .id(board.id)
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
        .inspector(isPresented: Binding(
            get: { store.selectedCardID != nil && store.card(store.selectedCardID) != nil },
            set: { if !$0 { store.selectedCardID = nil } })) {
            if let id = store.selectedCardID {
                CardDetailView(cardID: id)
                    .inspectorColumnWidth(min: 320, ideal: 380, max: 520)
            }
        }
        .background {
            // Escape closes the card inspector. The button only exists while it is open, so Escape
            // keeps its usual meaning everywhere else (cancelling a quick-add, closing sheets).
            if store.selectedCardID != nil {
                Button("Close Inspector") { withAnimation(Theme.snappy) { store.selectedCardID = nil } }
                    .keyboardShortcut(.cancelAction)
                    .opacity(0)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
        .sheet(isPresented: $showingNewBoard) {
            BoardSettingsSheet(existing: nil)
        }
        .sheet(item: $editingBoard) { board in
            BoardSettingsSheet(existing: board)
        }
        .onAppear {
            Navigator.openMainWindow = { [openWindow] in openWindow(id: "main") }
            Navigator.mainWindowAppeared()
        }
        .onReceive(NotificationCenter.default.publisher(for: .newBoard)) { _ in showingNewBoard = true }
        .onReceive(NotificationCenter.default.publisher(for: .editBoard)) { _ in
            editingBoard = store.board(store.selectedBoardID)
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
            let working = store.cardsWithAgents.filter { $0.agent?.status.isActive == true || $0.agent?.needsInput == true }
            if !working.isEmpty {
                Section("Agents") {
                    ForEach(working) { card in
                        Button {
                            store.selectedBoardID = card.boardID
                            store.selectedCardID = card.id
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: card.agent?.symbol ?? "gearshape")
                                    .foregroundStyle(card.agent?.tint ?? .secondary)
                                    .symbolEffect(.pulse, isActive: card.agent?.status.isActive == true)
                                Text(card.title).lineLimit(1)
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
        .listStyle(.sidebar)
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
        let waiting = store.cards(in: board.id).filter { $0.agent?.needsInput == true }.count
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
                        .help("\(waiting) agent(s) need your input")
                }
            }
        } icon: {
            Image(systemName: board.symbol)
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
