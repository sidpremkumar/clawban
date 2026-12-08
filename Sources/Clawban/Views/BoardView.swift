import SwiftUI

struct BoardView: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    @Binding var editingBoard: Board?
    @State private var search = ""
    @State private var showDone = true
    @State private var drag = BoardDragController()
    @State private var addRequest: UUID?
    @State private var prPanelOpen = false
    @State private var panelLayout = CardPanelLayout()
    @State private var quickTaskOpen = false
    @State private var importTarget: ColumnTarget?
    /// A column's "New T3 Session…": the quick task sheet, placing the card in that column.
    @State private var sessionTarget: ColumnTarget?
    /// "Import T3 Session…": a thread the user started in T3 Code, as a card (in that column, or by its state).
    @State private var t3ImportTarget: ColumnTarget?
    @State private var linkTarget: LinkTarget?

    private var visibleColumns: [BoardColumn] {
        board.columns.filter { !$0.hidden && (showDone || ($0.role != .done && $0.role != .canceled)) }
    }

    private func matches(_ card: Card) -> Bool {
        let q = search.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return true }
        return card.title.localizedCaseInsensitiveContains(q) || card.notes.localizedCaseInsensitiveContains(q)
            || (card.linearIssue?.identifier.localizedCaseInsensitiveContains(q) ?? false)
            || card.labels.contains { $0.localizedCaseInsensitiveContains(q) }
    }

    /// Shown columns, with a dragged column moved to where it would land.
    private var displayedColumns: [BoardColumn] {
        guard let id = drag.columnID, let moving = visibleColumns.first(where: { $0.id == id }) else { return visibleColumns }
        var list = visibleColumns.filter { $0.id != id }
        list.insert(moving, at: min(max(drag.columnTarget, 0), list.count))
        return list
    }

    private func visibleCards(_ columnID: UUID) -> [Card] {
        store.cards(in: board.id, column: columnID).filter(matches)
    }

    var body: some View {
        @Bindable var store = store
        HStack(spacing: 0) {
            // Only the canvas (and the master panel) start fresh per board: the toolbar, search field and sheets
            // stay put, so switching boards doesn't tear down and re-lay out the window's toolbar.
            boardCanvas
                .id(board.id)
                // The canvas's ScrollView stretches under the stats bar (safe-area expansion), so its
                // own frame is too big; the panel uses it clipped to the HStack's safe frame below.
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { panelLayout.canvas = $0 }
                .transaction(value: store.masterPanelOpen) { $0.animation = nil }
            if store.masterPanelOpen {
                Rectangle().fill(Theme.hairlineStrong).frame(width: 1)
                MasterPanel(board: board, editingBoard: $editingBoard)
                    .id(board.id)
                    .frame(width: 380)
                    .transition(.move(edge: .trailing).combined(with: .opacity))
            }
        }
        .background(Theme.canvas)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { panelLayout.safe = $0 }
        .overlay {
            CardPanelHost(layout: panelLayout) { [drag, panelLayout] in
                guard let sv = drag.scrollView, let doc = sv.documentView else { return true }
                return sv.contentView.bounds.maxX <= doc.frame.width - panelLayout.inset + 1
            }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            VStack(spacing: 0) {
                BoardStatsBar(board: board, openPRs: { prPanelOpen = true })
                banners
            }
        }
        .navigationTitle(board.name)
        .onChange(of: board.id) {
            // What used to reset when the whole board view was rebuilt per board.
            if !search.isEmpty { search = "" }
            if !showDone { showDone = true }
            if prPanelOpen { prPanelOpen = false }
            addRequest = nil
        }
        .searchable(text: $search, placement: .toolbar, prompt: "Filter")
        .toolbar {
            ToolbarItemGroup {
                Toggle(isOn: $showDone.animation(Theme.springy)) { Label("Show Done", systemImage: "checkmark.circle") }
                    .help("Show Done columns")
                if let url = linearURL {
                    Link(destination: url) { Label("Open in Linear", systemImage: "arrow.up.right.square") }
                        .help("Open in Linear")
                }
                if board.isLinear {
                    Button { Task { await linear.sync(boardID: board.id) } } label: {
                        Label {
                            Text("Sync")
                        } icon: {
                            if linear.isSyncing {
                                Spinner(color: Theme.textDim, size: 12)
                            } else {
                                Image(systemName: "arrow.triangle.2.circlepath")
                            }
                        }
                    }
                    .disabled(!linear.isConfigured || linear.isSyncing)
                    .help("Sync with Linear (⌘R)")
                }
                if board.t3 != nil || store.cards(in: board.id).contains(where: { $0.agent != nil || $0.t3 != nil }) {
                    BoardPRButton(board: board, isPresented: $prPanelOpen)
                }
                Button { quickTaskOpen = true } label: { Label("New T3 Session", systemImage: "bolt.fill") }
                    .help("New T3 Session on this board: pick a project, use skills with / (⌘N)")
                Toggle(isOn: Binding(get: { store.masterPanelOpen }, set: { v in withAnimation(Theme.springy) { store.masterPanelOpen = v } })) {
                    Label("Master", systemImage: board.master == nil ? "crown" : "crown.fill")
                }
                .help("Talk to this board's master T3 thread (⌥⌘M)")
                .keyboardShortcut("m", modifiers: [.command, .option])
                Button { editingBoard = board } label: { Label("Board Settings", systemImage: "slider.horizontal.3") }
                    .help("Board settings (⇧⌘,)")
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .newCard)) { _ in
            addRequest = visibleColumns.first(where: { $0.role == .todo })?.id ?? visibleColumns.first?.id
        }
        .onReceive(NotificationCenter.default.publisher(for: .newTask)) { _ in quickTaskOpen = true }
        .sheet(isPresented: $quickTaskOpen) { QuickTaskSheet(boardID: board.id) }
        .sheet(item: $sessionTarget) { target in QuickTaskSheet(boardID: board.id, columnID: target.columnID) }
        // No column: the card goes to To Do (or, on a Linear board, the issue's status column).
        .onReceive(NotificationCenter.default.publisher(for: .importLinearIssue)) { _ in
            importTarget = ColumnTarget(columnID: nil)
        }
        .sheet(item: $importTarget) { target in LinearImportSheet(boardID: board.id, columnID: target.columnID) }
        .onReceive(NotificationCenter.default.publisher(for: .importT3Session)) { _ in
            t3ImportTarget = ColumnTarget(columnID: nil)
        }
        .sheet(item: $t3ImportTarget) { target in T3ImportSheet(boardID: board.id, columnID: target.columnID) }
        // A card's "Link Linear Ticket…" (context menu): only this board's cards.
        .onReceive(NotificationCenter.default.publisher(for: .linkLinearIssue)) { note in
            guard let id = note.object as? UUID, store.card(id)?.boardID == board.id else { return }
            linkTarget = LinkTarget(cardID: id)
        }
        .sheet(item: $linkTarget) { target in LinkLinearIssueSheet(cardID: target.cardID) }
    }

    private var boardCanvas: some View {
        ZStack(alignment: .topLeading) {
            ScrollView(.horizontal) {
                HStack(spacing: 0) {
                    HStack(alignment: .top, spacing: 10) {
                        if board.columns.isEmpty {
                            SkeletonColumns()
                        } else {
                            let shown = visibleColumns.map(\.id)
                            ForEach(displayedColumns) { column in
                                let isDragged = drag.columnID == column.id
                                ColumnView(board: board, column: column, cards: visibleCards(column.id), drag: drag,
                                           visibleCards: visibleCards, shownColumnIDs: shown, addRequest: $addRequest,
                                           onImport: { importTarget = ColumnTarget(columnID: $0) },
                                           onNewSession: { sessionTarget = ColumnTarget(columnID: $0) },
                                           onImportSession: { t3ImportTarget = ColumnTarget(columnID: $0) })
                                    .opacity(isDragged ? 0 : 1)
                                    .overlay { if isDragged { ColumnDropGap(color: Theme.accent(for: column)) } }
                            }
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 12)
                    .frame(maxHeight: .infinity, alignment: .top)
                    .background(EnclosingScrollViewReader { drag.scrollView = $0 })
                    .background(BoardScrollMemoryReader(boardID: board.id))
                    .background { closeCardTarget }
                    CardPanelInsetSpacer(layout: panelLayout)
                }
            }
            .scrollIndicators(.automatic)
            .background { closeCardTarget }

            if let id = drag.cardID, let card = store.card(id) {
                CardView(card: card, board: board, floating: true)
                    .frame(width: drag.cardSize.width)
                    .scaleEffect(drag.settling ? 1 : 1.045)
                    .rotationEffect(.degrees(drag.settling ? 0 : 2.4))
                    .shadow(color: .black.opacity(drag.settling ? 0.25 : 0.6),
                            radius: drag.settling ? 3 : 24, y: drag.settling ? 1 : 16)
                    .offset(x: drag.origin.x, y: drag.origin.y)
                    .allowsHitTesting(false)
                    .zIndex(10)
            }

            if let id = drag.columnID, let column = board.columns.first(where: { $0.id == id }) {
                FloatingColumn(board: board, column: column, cards: visibleCards(id), drag: drag, visibleCards: visibleCards)
                    .zIndex(10)
            }
        }
        .coordinateSpace(name: BoardDragController.space)
        .onPreferenceChange(CardFramesKey.self) { drag.cardFrames = $0 }
        .onPreferenceChange(ColumnFramesKey.self) { drag.columnFrames = $0 }
        .onPreferenceChange(PlaceholderFrameKey.self) { drag.placeholderFrame = $0 }
    }

    /// Clicking empty board space (behind the columns) closes the card panel.
    private var closeCardTarget: some View {
        Color.clear
            .contentShape(Rectangle())
            .onTapGesture { if store.selectedCardID != nil { store.selectedCardID = nil } }
    }

    private var linearURL: URL? {
        // Issue URLs look like https://linear.app/<workspace>/issue/KEY-1/…; reuse the workspace.
        guard let l = board.linear,
              let issueURL = store.cards(in: board.id).compactMap(\.linear).first.flatMap({ URL(string: $0.url) }),
              let ws = issueURL.pathComponents.dropFirst().first else { return nil }
        return URL(string: "https://linear.app/\(ws)/team/\(l.teamKey)/all")
    }

    @ViewBuilder
    private var banners: some View {
        if board.isLinear && !linear.isConfigured {
            Banner(text: "Add your Linear API key in Settings (⌘,) to sync this board.", symbol: "key.fill", tint: Theme.amber)
        } else if let err = board.linear?.lastSyncError {
            Banner(text: err.contains("Linear refused") ? err : "Linear sync failed: \(err)", symbol: "exclamationmark.triangle.fill", tint: Theme.amber)
        }
        if let err = agents.lastError {
            Banner(text: "T3 Code: \(err)", symbol: "exclamationmark.octagon.fill", tint: Theme.red)
        }
        if let notice = store.notice {
            Banner(text: notice, symbol: "link.badge.plus", tint: Theme.amber, onDismiss: { store.notice = nil })
        }
    }
}

struct Banner: View {
    var text: String
    var symbol: String
    var tint: Color
    /// When set, the banner shows a close button.
    var onDismiss: (() -> Void)? = nil
    var body: some View {
        HStack(spacing: 8) {
            Label(text, systemImage: symbol)
                .font(.callout)
                .foregroundStyle(tint)
                .lineLimit(2)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let onDismiss {
                Button(action: onDismiss) {
                    Image(systemName: "xmark").font(.system(size: 10, weight: .semibold)).foregroundStyle(tint)
                }
                .buttonStyle(.plain)
                .help("Dismiss")
            }
        }
            .padding(.horizontal, 16)
            .padding(.vertical, 7)
            .background(tint.opacity(0.1))
            .transition(.move(edge: .top).combined(with: .opacity))
    }
}

// MARK: Stats bar

struct BoardStatsBar: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    /// Opens the board's PR panel.
    var openPRs: () -> Void = {}

    var body: some View {
        let cards = store.cards(in: board.id)
        let running = cards.filter { $0.agent?.status.isActive == true || agents.startingCardIDs.contains($0.id) }.count
        let waiting = board.cardsNeedingUser(cards)
        let doneIDs = Set(board.columns.filter { $0.role == .done || $0.role == .canceled }.map(\.id))
        let open = cards.filter { !doneIDs.contains($0.columnID) }.count

        ScrollView(.horizontal) {
        HStack(spacing: 16) {
            HStack(spacing: 6) {
                if running > 0 { PulseDot(color: Theme.blue, size: 6) } else { Circle().fill(Theme.textFaint).frame(width: 6, height: 6) }
                Text("Running").foregroundStyle(Theme.textDim)
                Text("\(running)").fontWeight(.semibold).foregroundStyle(running > 0 ? Theme.blue : Theme.textDim)
                    .contentTransition(.numericText())
            }
            if !waiting.isEmpty {
                Button {
                    store.selectedCardID = waiting.first?.id
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "questionmark.bubble.fill")
                        Text("Needs you: \(waiting.count)").fontWeight(.semibold)
                    }
                    .foregroundStyle(Theme.amber)
                }
                .buttonStyle(.plain)
                .help("Cards whose agent needs input or finished without a PR (your turn). Click to open the first.")
                .transition(.scale.combined(with: .opacity))
            }
            Text("\(open) open").foregroundStyle(Theme.textDim)
                .contentTransition(.numericText())
            PRStatsItem(board: board, onOpen: openPRs)

            if let l = board.linear {
                Divider().frame(height: 14)
                HStack(spacing: 6) {
                    if linear.isSyncing {
                        Spinner(color: Theme.indigo, size: 10)
                        Text("Syncing…").foregroundStyle(Theme.textDim)
                    } else if l.lastSyncError != nil {
                        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Theme.amber)
                        Text("Sync failed").foregroundStyle(Theme.amber)
                            .help(l.lastSyncError ?? "")
                    } else {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(Theme.green.opacity(0.8))
                        if let at = l.lastSyncedAt {
                            TimelineView(.periodic(from: .now, by: 15)) { _ in
                                Text("Linear synced \(at.formatted(.relative(presentation: .named)))")
                            }
                            .foregroundStyle(Theme.textDim)
                        } else {
                            Text("Linear").foregroundStyle(Theme.textDim)
                        }
                    }
                    Chip(text: l.projectName ?? l.teamName)
                }
            }
            if let t = board.t3 {
                Divider().frame(height: 14)
                HStack(spacing: 6) {
                    Image(systemName: "chevron.left.forwardslash.chevron.right").foregroundStyle(Theme.textDim)
                    Text(t.projectTitle).foregroundStyle(Theme.text)
                    Chip(text: t.baseBranch, mono: true, symbol: "arrow.triangle.branch")
                    if t.autoMoveCards { Chip(text: "auto-move", tint: Theme.green) }
                }
            }
            if board.master != nil {
                Divider().frame(height: 14)
                Button { withAnimation(Theme.springy) { store.masterPanelOpen.toggle() } } label: {
                    MasterStatusLabel(board: board)
                }
                .buttonStyle(.plain)
                .help("Open the master chat")
            }
        }
        // Every item keeps its natural width on one line; when the window is too narrow the
        // bar scrolls sideways instead of wrapping or truncating.
        .lineLimit(1)
        .fixedSize()
        .font(.system(size: 12))
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        }
        .scrollIndicators(.never)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .background(Theme.canvas)
        // The bar sits right under the toolbar, so treat it as title bar: dragging anywhere but a
        // button moves the window (buttons and chips keep their own clicks).
        .contentShape(Rectangle())
        .gesture(WindowDragGesture())
        .allowsWindowActivationEvents(true)
        .overlay(alignment: .bottom) {
            ZStack {
                Rectangle().fill(Theme.hairline).frame(height: 1)
                if linear.isSyncing && board.isLinear { LoadingBar(color: Theme.indigo) }
            }
        }
        .animation(Theme.springy, value: running)
        .animation(Theme.springy, value: waiting.count)
    }
}

// MARK: Column

struct ColumnView: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var column: BoardColumn
    var cards: [Card]
    var drag: BoardDragController
    var visibleCards: (UUID) -> [Card]
    /// The columns on screen in order, so moves step past exactly one visible neighbour.
    var shownColumnIDs: [UUID]
    @Binding var addRequest: UUID?
    /// The lifted copy shown while this column is dragged: reports no frames.
    var floating = false
    /// Opens the Linear import sheet for this column.
    var onImport: (UUID) -> Void = { _ in }
    var onNewSession: (UUID) -> Void = { _ in }
    var onImportSession: (UUID) -> Void = { _ in }

    @State private var adding = false
    @State private var newTitle = ""
    @FocusState private var fieldFocused: Bool

    private var accent: Color { Theme.accent(for: column) }
    private var isTarget: Bool { drag.isDragging && drag.targetColumn == column.id }
    private var others: [Card] { cards.filter { $0.id != drag.cardID } }

    var body: some View {
        Group {
            if column.collapsed == true { collapsed } else { expanded }
        }
        .reportFrame(ColumnFramesKey.self) { floating ? [:] : [column.id: $0] }
        .onChange(of: addRequest) { _, req in
            if req == column.id { adding = true; addRequest = nil }
        }
    }

    private var expanded: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            ScrollView(.vertical) {
                // Lazy: a long column only lays out the cards on screen (switching to a 70-card board was
                // sizing every card). Drag hit-testing copes with cards that have no frame yet.
                LazyVStack(spacing: 0) {
                    let gapIndex = isTarget ? drag.targetIndex : -1
                    let dragID = drag.cardID
                    let dragPosition = dragID.flatMap { id in cards.firstIndex { $0.id == id } }
                    ForEach(Array(cards.enumerated()), id: \.element.id) { position, card in
                        // Index among the cards without the dragged one: what the drop gap is measured in.
                        let sourceIndex = position - ((dragPosition ?? Int.max) < position ? 1 : 0)
                        if gapIndex >= 0, card.id != dragID, sourceIndex == gapIndex {
                            DropGap(height: drag.cardSize.height, color: accent).padding(.bottom, BoardDragController.spacing)
                        }
                        cardRow(card, sourceIndex: sourceIndex)
                    }
                    if isTarget && gapIndex >= others.count {
                        DropGap(height: drag.cardSize.height, color: accent).padding(.bottom, BoardDragController.spacing)
                    }
                    if cards.isEmpty && !isTarget {
                        emptyHint
                    }
                    addCard
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 10)
                .animation(Theme.springy, value: cards.map(\.id))
            }
            .scrollIndicators(.never)
        }
        .frame(width: 292)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Theme.column)
        .overlay(alignment: .top) { accent.frame(height: 2) }
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10)
            .strokeBorder(isTarget ? accent.opacity(0.55) : Theme.hairline, lineWidth: isTarget ? 1.2 : 1))
        .animation(Theme.snappy, value: isTarget)
    }

    private var header: some View {
        HStack(spacing: 7) {
            Circle().fill(accent).frame(width: 7, height: 7)
            Text(column.name).font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.text)
            Text("\(cards.count)").font(.system(size: 12, weight: .medium)).foregroundStyle(Theme.textFaint)
                .contentTransition(.numericText())
                .animation(Theme.snappy, value: cards.count)
            Spacer()
            HeaderIconButton(symbol: "plus", help: "New or imported T3 session, card, or Linear import") {
                MenuChoice.popUp([
                    MenuChoice(title: "New T3 Session…") { onNewSession(column.id) },
                    MenuChoice(title: "Import T3 Session…") { onImportSession(column.id) },
                    MenuChoice(title: "New Card") { adding = true },
                    MenuChoice(title: "Import from Linear…") { onImport(column.id) },
                ])
            }
            HeaderIconButton(symbol: "arrow.right.and.line.vertical.and.arrow.left", help: "Collapse column") { setCollapsed(true) }
        }
        .padding(.horizontal, 12)
        .padding(.top, 13)
        .padding(.bottom, 10)
        .contentShape(Rectangle())
        .pointerStyle(drag.isDraggingColumn ? .grabActive : .grabIdle)
        .gesture(columnDrag)
        .contextMenu { columnMenu }
    }

    /// Dragging the header (or the collapsed strip) reorders columns.
    private var columnDrag: some Gesture {
        DragGesture(minimumDistance: 4, coordinateSpace: .named(BoardDragController.space))
            .onChanged { value in
                drag.columnDragChanged(column.id, shown: shownColumnIDs, start: value.startLocation, location: value.location)
            }
            .onEnded { _ in
                let shown = Set(shownColumnIDs)
                drag.columnDragEnded { id, index in
                    store.moveColumn(boardID: board.id, columnID: id, toShownIndex: index, among: shown)
                }
            }
    }

    @ViewBuilder
    private var columnMenu: some View {
        Button("Move Left", systemImage: "arrow.left") { move(by: -1) }
            .disabled(!store.canMoveColumn(boardID: board.id, columnID: column.id, by: -1, among: Set(shownColumnIDs)))
        Button("Move Right", systemImage: "arrow.right") { move(by: 1) }
            .disabled(!store.canMoveColumn(boardID: board.id, columnID: column.id, by: 1, among: Set(shownColumnIDs)))
        Divider()
        if column.collapsed == true {
            Button("Expand Column", systemImage: "arrow.left.and.line.vertical.and.arrow.right") { setCollapsed(false) }
        } else {
            Button("Collapse Column", systemImage: "arrow.right.and.line.vertical.and.arrow.left") { setCollapsed(true) }
        }
    }

    private func move(by offset: Int) {
        withAnimation(Theme.springy) {
            _ = store.moveColumn(boardID: board.id, columnID: column.id, by: offset, among: Set(shownColumnIDs))
        }
    }

    private var collapsed: some View {
        VStack(spacing: 10) {
            HeaderIconButton(symbol: "arrow.left.and.line.vertical.and.arrow.right", help: "Expand column") { setCollapsed(false) }
            Circle().fill(accent).frame(width: 7, height: 7)
            Text("\(cards.count)").font(.system(size: 12, weight: .semibold)).foregroundStyle(Theme.textDim)
            Text(column.name)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(Theme.text)
                .fixedSize()
                .frame(width: 18, height: 140, alignment: .center)
                .rotationEffect(.degrees(90))
            Spacer()
        }
        .padding(.top, 12)
        .frame(width: 42)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Theme.column)
        .overlay(alignment: .top) { accent.frame(height: 2) }
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10)
            .strokeBorder(isTarget ? accent.opacity(0.7) : Theme.hairline, lineWidth: isTarget ? 1.4 : 1))
        .contentShape(Rectangle())
        .pointerStyle(drag.isDraggingColumn ? .grabActive : .grabIdle)
        .onTapGesture { if !drag.isDraggingColumn { setCollapsed(false) } }
        .gesture(columnDrag)
        .contextMenu { columnMenu }
    }

    private func setCollapsed(_ value: Bool) {
        guard var b = store.board(board.id), let i = b.columns.firstIndex(where: { $0.id == column.id }) else { return }
        b.columns[i].collapsed = value ? true : nil
        withAnimation(Theme.springy) { store.updateBoard(b) }
    }

    @ViewBuilder
    private func cardRow(_ card: Card, sourceIndex: Int) -> some View {
        let isDragged = drag.cardID == card.id
        CardView(card: card, board: board, isSelected: store.selectedCardID == card.id)
            .reportFrame(CardFramesKey.self) { floating ? [:] : [card.id: $0] }
            .opacity(isDragged ? 0 : 1)
            .frame(height: isDragged ? 0 : nil, alignment: .top)
            .padding(.bottom, isDragged ? 0 : BoardDragController.spacing)
            .transition(.asymmetric(insertion: .scale(scale: 0.94).combined(with: .opacity),
                                    removal: .scale(scale: 0.94).combined(with: .opacity)))
            .onTapGesture { store.selectedCardID = card.id }
            .gesture(
                DragGesture(minimumDistance: 4, coordinateSpace: .named(BoardDragController.space))
                    .onChanged { value in
                        if !drag.isDragging {
                            drag.begin(card: card, sourceIndex: sourceIndex, location: value.startLocation)
                        }
                        drag.move(to: value.location, visibleCards: visibleCards)
                    }
                    .onEnded { _ in
                        drag.end { id, columnID, index in
                            let list = visibleCards(columnID).filter { $0.id != id }
                            store.moveCard(id, toColumn: columnID, before: index < list.count ? list[index].id : nil,
                                          byUser: true, dropped: true)
                        }
                    })
    }

    private var emptyHint: some View {
        Text("No cards")
            .font(.system(size: 12))
            .foregroundStyle(Theme.textFaint)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 18)
            .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(Theme.hairline, style: StrokeStyle(lineWidth: 1, dash: [4, 4])))
            .padding(.bottom, BoardDragController.spacing)
    }

    @ViewBuilder
    private var addCard: some View {
        if adding {
            TextField("Card title", text: $newTitle, axis: .vertical)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
                .lineLimit(1...4)
                .padding(10)
                .background(Theme.card, in: RoundedRectangle(cornerRadius: 9))
                .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(accent.opacity(0.6), lineWidth: 1))
                .focused($fieldFocused)
                .onAppear { fieldFocused = true }
                .onSubmit {
                    withAnimation(Theme.springy) {
                        if store.addCard(title: newTitle, boardID: board.id, columnID: column.id) != nil { newTitle = "" }
                    }
                    fieldFocused = true
                }
                .onExitCommand { newTitle = ""; adding = false }
                .onChange(of: fieldFocused) { _, focused in
                    if !focused && newTitle.trimmingCharacters(in: .whitespaces).isEmpty { adding = false }
                }
                .transition(.opacity.combined(with: .move(edge: .top)))
        } else {
            AddCardButton(onImport: { onImport(column.id) }) { adding = true }
        }
    }
}

/// The lifted column that follows the pointer during a column drag. Its own view, so pointer moves
/// re-render only this and not the board.
struct FloatingColumn: View {
    var board: Board
    var column: BoardColumn
    var cards: [Card]
    var drag: BoardDragController
    var visibleCards: (UUID) -> [Card]

    var body: some View {
        ColumnView(board: board, column: column, cards: cards, drag: drag, visibleCards: visibleCards,
                   shownColumnIDs: [], addRequest: .constant(nil), floating: true)
            .frame(width: drag.columnStart.width, height: drag.columnStart.height)
            .scaleEffect(drag.columnSettling ? 1 : 1.025)
            .shadow(color: .black.opacity(drag.columnSettling ? 0.25 : 0.55),
                    radius: drag.columnSettling ? 3 : 22, y: drag.columnSettling ? 1 : 14)
            .offset(x: drag.columnX, y: drag.columnStart.minY)
            .allowsHitTesting(false)
    }
}

struct HeaderIconButton: View {
    var symbol: String
    var help: String
    var action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(hovering ? Theme.text : Theme.textFaint)
                .frame(width: 22, height: 22)
                .background(Color.white.opacity(hovering ? 0.08 : 0), in: RoundedRectangle(cornerRadius: 5))
        }
        .buttonStyle(.plain)
        .pointerStyle(.default)  // Over a draggable header, buttons keep the arrow.
        .onHover { hovering = $0 }
        .animation(Theme.snappy, value: hovering)
        .help(help)
    }
}

struct AddCardButton: View {
    /// Shows a small import icon at the trailing edge when set.
    var onImport: (() -> Void)? = nil
    var action: () -> Void
    @State private var hovering = false
    @State private var hoveringImport = false
    var body: some View {
        HStack(spacing: 0) {
            Button(action: action) {
                HStack(spacing: 6) {
                    Image(systemName: "plus").font(.system(size: 11, weight: .semibold))
                    Text("Add card").font(.system(size: 12.5))
                    Spacer()
                }
                .padding(.leading, 10)
                .padding(.vertical, 8)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(hovering && !hoveringImport ? Theme.text : Theme.textFaint)
            if let onImport {
                Button(action: onImport) {
                    Image(systemName: "square.and.arrow.down")
                        .font(.system(size: 11, weight: .semibold))
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(hoveringImport ? Theme.text : Theme.textFaint)
                .opacity(hovering ? 1 : 0.6)
                .onHover { hoveringImport = $0 }
                .help("Import from Linear…")
                .padding(.trailing, 4)
            }
        }
        .background(Color.white.opacity(hovering ? 0.05 : 0), in: RoundedRectangle(cornerRadius: 8))
        .onHover { hovering = $0 }
        .animation(Theme.snappy, value: hovering)
        .animation(Theme.snappy, value: hoveringImport)
    }
}

// MARK: Card

struct CardView: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var card: Card
    var board: Board
    var floating = false
    var isSelected = false
    @State private var hovering = false

    private var starting: Bool { agents.startingCardIDs.contains(card.id) }
    private var role: ColumnRole? { board.columns.first { $0.id == card.columnID }?.role }
    private var isDone: Bool { role == .done || role == .canceled }
    /// The agent finished and handed the work back: shown like needs-input.
    private var yourTurn: Bool { board.awaitsUser(card) }
    private var hasProject: Bool { AppStore.effectiveT3(card, board) != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            titleRow
            chips
            if hasProject || card.agent != nil { StagePipeline(card: card, role: role, starting: starting, yourTurn: yourTurn) }
            statusLine
            actions
        }
        .padding(11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(hovering && !floating ? Theme.cardHover : Theme.card, in: RoundedRectangle(cornerRadius: 9))
        .overlay { border }
        .shimmer(starting)
        .contentShape(RoundedRectangle(cornerRadius: 9))
        .shadow(color: .black.opacity(hovering ? 0.35 : 0.18), radius: hovering ? 8 : 2, y: hovering ? 4 : 1)
        .offset(y: hovering && !floating ? -1 : 0)
        .onHover { hovering = $0 }
        .animation(Theme.snappy, value: hovering)
        .animation(.smooth(duration: 0.35), value: card.agent)
        .animation(.smooth(duration: 0.35), value: starting)
        .contextMenu { CardMenu(card: card, board: board) }
    }

    @ViewBuilder
    private var border: some View {
        if card.agent?.needsInput == true || yourTurn {
            BreathingGlow(color: Theme.amber)
        } else if starting {
            RunningBorder(color: Theme.indigo)
        } else if card.agent?.status.isActive == true {
            RunningBorder(color: Theme.blue)
        } else {
            RoundedRectangle(cornerRadius: 9)
                .strokeBorder(isSelected ? Theme.blue : (hovering ? Theme.hairlineStrong : Theme.hairline),
                              lineWidth: isSelected ? 1.5 : 1)
        }
    }

    private var titleRow: some View {
        HStack(alignment: .top, spacing: 6) {
            Group {
                if let l = card.linearIssue {
                    Text("\(Text(l.identifier).font(.system(size: 11, weight: .semibold, design: .monospaced)).foregroundStyle(Theme.textFaint))  \(Text(card.title))")
                } else {
                    Text(card.title)
                }
            }
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(isDone ? Theme.textDim : Theme.text)
            .lineLimit(3)
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if card.isHandsOff {
                Chip(text: "You", tint: Theme.amber, symbol: "hand.raised.fill")
                    .help("Hands-off: you handle this card; the master leaves it alone")
            }
            if card.agent != nil && !card.movesWithAgent && autoMove {
                Image(systemName: "pin.fill").font(.system(size: 10)).foregroundStyle(Theme.textFaint)
                    .help(card.autoMoveOffByMove == true ? "Auto-move off: you moved this card out of Done"
                                                          : "Auto-move off: this card stays where you put it")
            }
            if let col = store.pinnedLinearColumn(card) {
                Chip(text: "Linear: \(col.name)", tint: Theme.textFaint, symbol: "pin")
                    .help("Auto-move is off, so Clawban kept this card here. Linear has it in \(col.name). "
                          + "Move the card to set Linear, or turn auto-move back on to follow Linear.")
            }
            if let l = card.linearIssue, let url = URL(string: l.url) {
                Button { NSWorkspace.shared.open(url) } label: {
                    Image(systemName: "arrow.up.right.square").font(.system(size: 11)).foregroundStyle(Theme.textFaint)
                }
                .buttonStyle(.plain)
                .opacity(hovering ? 1 : 0.5)
                .help("Open \(l.identifier) in Linear")
            } else if card.isLocalOnly && board.isLinear {
                Chip(text: "Local", symbol: "icloud.slash")
                    .help("Not synced to Linear")
            } else if card.dirty && board.isLinear {
                Image(systemName: "icloud.and.arrow.up").font(.system(size: 11)).foregroundStyle(Theme.textFaint)
                    .help("Not yet in Linear")
            }
        }
    }

    @ViewBuilder
    private var chips: some View {
        let settled = card.agent?.isSettled == true
        let hasChips = card.priority != .none || card.dueDate != nil || !card.labels.isEmpty || !card.notes.isEmpty || settled
        if hasChips {
            HStack(spacing: 5) {
                if settled { Chip(text: "settled", symbol: "checkmark.seal") }
                if card.priority != .none {
                    Chip(text: card.priority.label.lowercased(),
                         tint: card.priority == .urgent || card.priority == .high ? card.priority.tint : nil,
                         symbol: card.priority.symbol)
                }
                ForEach(card.labels.prefix(3), id: \.self) { Chip(text: $0) }
                if let due = card.dueDate {
                    Chip(text: DueFormat.text(due), tint: DueFormat.isOverdue(due) && !isDone ? Theme.red : nil, symbol: "calendar")
                }
                if !card.notes.isEmpty {
                    Image(systemName: "text.alignleft").font(.system(size: 10)).foregroundStyle(Theme.textFaint)
                }
            }
        }
    }

    @ViewBuilder
    private var statusLine: some View {
        if starting {
            HStack(spacing: 6) {
                Spinner(color: Theme.indigo, size: 10)
                Text("Starting agent in T3…")
            }
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(Theme.indigo)
        } else if let a = card.agent {
            Group {
                if a.needsInput {
                    VStack(alignment: .leading, spacing: 2) {
                        Label("Waiting for you", systemImage: "hand.raised.fill").fontWeight(.semibold)
                        if let what = a.waitingRequest {
                            Text(what).lineLimit(2).foregroundStyle(Theme.amber.opacity(0.85))
                        }
                    }
                    .foregroundStyle(Theme.amber)
                } else if let hold = AgentHold.reason(a, column: board.columns.first { $0.id == card.columnID }?.name,
                                                      nextColumn: AgentHold.nextColumn(a, board: board, autoMove: autoMove && card.movesWithAgent)) {
                    // Still working (running, or T3 holds the thread, e.g. watching its PR): say why the card
                    // hasn't moved on, ahead of the PR line.
                    VStack(alignment: .leading, spacing: 4) {
                        AgentHoldLine(reason: hold, startedAt: a.startedAt)
                        if let summary = PRLogic.statusSummary(a.pullRequests) { prLine(summary, a) }
                    }
                } else if a.status.isFinishedBadly {
                    Text(a.status == .missing ? "Thread missing in T3" : "Agent stopped · \(a.status.rawValue)")
                        .foregroundStyle(Theme.red)
                } else if yourTurn {
                    Label("Your turn · agent finished\(a.updatedAt.map { " " + $0.formatted(.relative(presentation: .named)) } ?? "")",
                          systemImage: "arrowshape.turn.up.left.fill")
                        .fontWeight(.semibold)
                        .foregroundStyle(Theme.amber)
                        .help(YourTurn.help)
                } else if let summary = PRLogic.statusSummary(a.pullRequests) {
                    prLine(summary, a)
                } else {
                    Text("Agent finished\(a.updatedAt.map { " · " + $0.formatted(.relative(presentation: .named)) } ?? "")")
                        .foregroundStyle(Theme.textDim)
                }
            }
            .font(.system(size: 12))
        }
    }

    private var autoMove: Bool { store.t3(for: card)?.autoMoveCards == true }

    private func prLine(_ summary: (text: String, anyOpen: Bool), _ a: CardAgent) -> some View {
        HStack(spacing: 6) {
            Text(verbatim: summary.text).foregroundStyle(summary.anyOpen ? Theme.green : Theme.purple)
            if summary.anyOpen { PRBadgeChips(pullRequests: a.pullRequests) }
        }
    }

    @ViewBuilder
    private var actions: some View {
        if let a = card.agent {
            HStack(spacing: 6) {
                ReviewButton(pullRequests: a.pullRequests)
                Button { T3Client.open(link: a.link) } label: {
                    Label("Open in T3", systemImage: "arrow.up.forward.app")
                }
                .buttonStyle(CardButtonStyle(tint: a.needsInput || yourTurn ? Theme.amber : nil))
            }
        } else if hasProject && !isDone && !starting {
            Button { Task { await agents.startAgent(cardID: card.id) } } label: {
                Label("Start", systemImage: "play.fill")
            }
            .buttonStyle(CardButtonStyle())
            .opacity(hovering || floating ? 1 : 0.75)
        }
    }
}

/// Todo · Agent · PR · Merged, like Yardmaster's Plan · Build · AI review · Human · Done.
struct StagePipeline: View {
    var card: Card
    var role: ColumnRole?
    var starting: Bool
    var yourTurn = false

    enum S { case pending, active, done, attention, failed, open }

    private var stages: [(String, S)] {
        let done = role == .done
        guard let a = card.agent else {
            if starting { return [("Todo", .done), ("Agent", .active), ("PR", .pending), ("Merged", .pending)] }
            return [("Todo", done ? .done : .open), ("Agent", .pending), ("PR", .pending), ("Merged", done ? .done : .pending)]
        }
        let agent: S = a.needsInput || yourTurn ? .attention : a.status.isActive ? .active : a.status.isFinishedBadly ? .failed : .done
        let pr: S = a.allPRsDone ? .done : a.hasOpenPR ? .open : a.hasMergedPR ? .done : .pending
        let merged: S = a.allPRsDone || done ? .done : .pending
        return [("Todo", .done), ("Agent", agent), ("PR", pr), ("Merged", merged)]
    }

    var body: some View {
        HStack(spacing: 5) {
            ForEach(Array(stages.enumerated()), id: \.offset) { i, stage in
                if i > 0 { Text("·").foregroundStyle(Theme.textFaint) }
                if stage.0 == "PR", let prs = card.agent?.pullRequests, !prs.isEmpty {
                    PRStageButton(card: card)
                } else {
                    HStack(spacing: 4) {
                        indicator(stage.1)
                        Text(stage.0).foregroundStyle(color(stage.1))
                            .fontWeight(stage.1 == .active || stage.1 == .attention ? .semibold : .regular)
                    }
                }
            }
        }
        .font(.system(size: 11))
    }

    @ViewBuilder
    private func indicator(_ s: S) -> some View {
        switch s {
        case .pending: Circle().strokeBorder(Theme.textFaint, lineWidth: 1).frame(width: 7, height: 7)
        case .done: Circle().fill(Theme.green.opacity(0.85)).frame(width: 7, height: 7)
        case .open: Circle().strokeBorder(Theme.green, lineWidth: 1.5).frame(width: 7, height: 7)
        case .active: Spinner(color: Theme.blue, size: 8, lineWidth: 1.5)
        case .attention: PulseDot(color: Theme.amber, size: 6)
        case .failed: Image(systemName: "xmark").font(.system(size: 7, weight: .black)).foregroundStyle(Theme.red)
        }
    }

    private func color(_ s: S) -> Color {
        switch s {
        case .pending: Theme.textFaint
        case .done: Theme.textDim
        case .open: Theme.green
        case .active: Theme.blue
        case .attention: Theme.amber
        case .failed: Theme.red
        }
    }
}

/// The pipeline's PR stage once the agent has opened PRs: "PR" or "3 PRs", colored by all of them together
/// (failing checks red, all merged purple, open green, drafts gray). Click for the list.
struct PRStageButton: View {
    @Environment(AgentMonitor.self) private var agents
    var card: Card
    @State private var showing = false

    var body: some View {
        let prs = card.agent?.pullRequests ?? []
        let agg = PRLogic.aggregate(prs.map { ($0, agents.prs.box($0.url).details) })
        let color = Theme.prColor(agg)
        Button { showing.toggle() } label: {
            HStack(spacing: 4) {
                Group {
                    switch agg {
                    case .failing: Image(systemName: "xmark").font(.system(size: 7, weight: .black)).foregroundStyle(color)
                    case .merged: Circle().fill(color).frame(width: 7, height: 7)
                    case .draft: Circle().strokeBorder(color, style: StrokeStyle(lineWidth: 1.2, dash: [1.6, 1.4])).frame(width: 7, height: 7)
                    default: Circle().strokeBorder(color, lineWidth: 1.5).frame(width: 7, height: 7)
                    }
                }
                .frame(width: 8, height: 8)
                Text(prs.count > 1 ? "\(prs.count) PRs" : "PR")
                    .foregroundStyle(color)
                    .fontWeight(agg == .failing || prs.count > 1 ? .semibold : .regular)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(prs.count > 1 ? "\(prs.count) pull requests" : "Pull request " + PRLogic.numberLabel(prs.first?.number ?? 0))
        .popover(isPresented: $showing, arrowEdge: .bottom) {
            CardPRPopover(card: card).environment(agents)
        }
    }
}

// MARK: Skeleton

struct SkeletonColumns: View {
    var body: some View {
        ForEach(0..<4, id: \.self) { col in
            VStack(alignment: .leading, spacing: 8) {
                RoundedRectangle(cornerRadius: 4).fill(Color.white.opacity(0.07)).frame(width: 90, height: 12)
                    .padding(.horizontal, 4).padding(.vertical, 6)
                ForEach(0..<(3 - col % 2), id: \.self) { row in
                    VStack(alignment: .leading, spacing: 8) {
                        RoundedRectangle(cornerRadius: 3).fill(Color.white.opacity(0.08)).frame(height: 11)
                        RoundedRectangle(cornerRadius: 3).fill(Color.white.opacity(0.06)).frame(width: 140 - CGFloat(row * 20), height: 11)
                        HStack(spacing: 5) {
                            ForEach(0..<3, id: \.self) { _ in
                                RoundedRectangle(cornerRadius: 3).fill(Color.white.opacity(0.05)).frame(width: 42, height: 14)
                            }
                        }
                    }
                    .padding(11)
                    .background(Theme.card, in: RoundedRectangle(cornerRadius: 9))
                    .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(Theme.hairline))
                }
            }
            .padding(8)
            .frame(width: 292)
            .frame(maxHeight: .infinity, alignment: .top)
            .background(Theme.column, in: RoundedRectangle(cornerRadius: 10))
            .shimmer(cornerRadius: 10)
        }
    }
}

// MARK: Context menu

struct CardMenu: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var card: Card
    var board: Board

    var body: some View {
        Menu("Move to") {
            ForEach(board.columns.filter { $0.id != card.columnID }) { col in
                Button(col.name) { withAnimation(Theme.springy) { store.moveCard(card.id, toColumn: col.id, byUser: true) } }
            }
        }
        Menu("Priority") {
            ForEach(Priority.allCases) { p in
                Button { var c = card; c.priority = p; store.updateCard(c) } label: {
                    Label(p.label, systemImage: p.symbol)
                }
            }
        }
        Divider()
        Toggle(isOn: Binding(get: { card.isHandsOff }, set: { on in
            var c = card; c.masterHandsOff = on ? true : nil; store.updateCard(c)
        })) { Label("Master hands-off (I handle this)", systemImage: "hand.raised") }
        if card.agent != nil {
            Toggle(isOn: Binding(get: { card.movesWithAgent }, set: { store.setAutoMove($0, cardID: card.id) })) {
                Label("Auto-move with agent", systemImage: "arrow.right.circle")
            }
            .disabled(AppStore.effectiveT3(card, board)?.autoMoveCards != true)
        }
        if AppStore.effectiveT3(card, board) != nil || card.agent != nil {
            if let a = card.agent {
                Button("Open Thread in T3 Code") { T3Client.open(link: a.link) }
                if store.awaitsUser(card) {
                    Button("Dismiss \u{201C}Your Turn\u{201D}", systemImage: "bell.slash") { store.setTurnDismissed(true, cardID: card.id) }
                } else if a.turnDismissed == true {
                    Button("Restore \u{201C}Your Turn\u{201D}", systemImage: "bell") { store.setTurnDismissed(false, cardID: card.id) }
                }
                if a.isSettled {
                    Button("Unsettle Thread") { Task { await agents.setSettled(false, cardID: card.id) } }
                } else {
                    Button("Settle Thread") { Task { await agents.setSettled(true, cardID: card.id) } }
                        .disabled(a.status.isActive)
                }
            } else {
                Button("Start Agent in T3 Code") { Task { await agents.startAgent(cardID: card.id) } }
            }
        }
        if board.isLinear && card.isLocalOnly && card.linear == nil {
            Button("Create Linear Ticket", systemImage: "icloud.and.arrow.up") { store.createLinearTicket(for: card.id) }
        }
        if card.canLinkLinearIssue {
            Button("Link Linear Ticket…", systemImage: "link") {
                NotificationCenter.default.post(name: .linkLinearIssue, object: card.id)
            }
        }
        if let l = card.linearIssue, let url = URL(string: l.url) {
            Button("Open \(l.identifier) in Linear") { NSWorkspace.shared.open(url) }
            Button("Copy \(l.identifier)") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(l.identifier, forType: .string)
            }
        }
        Divider()
        Button(card.linear != nil ? "Delete (archives in Linear)" : "Delete", role: .destructive) {
            withAnimation(Theme.springy) { store.deleteCard(card.id) }
        }
    }
}


/// "Review" on a card. One open PR: one click opens it. Several: a menu listing each PR plus "Open all open PRs".
struct ReviewButton: View {
    @Environment(AgentMonitor.self) private var agents
    var pullRequests: [PullRequestRef]

    private var open: [PullRequestRef] { pullRequests.filter { $0.state == "open" } }

    private func launch(_ prs: [PullRequestRef]) {
        for pr in prs { PROpener.open(pr.url) }
    }

    var body: some View {
        if open.count == 1 {
            Button("Review") { launch(open) }
                .buttonStyle(CardButtonStyle(tint: Theme.blue, prominent: true))
        } else if open.count > 1 {
            Menu {
                ForEach(pullRequests, id: \.url) { pr in
                    Button(PRLogic.menuTitle(pr, title: agents.prs.box(pr.url).details?.title)) { launch([pr]) }
                }
                Divider()
                Button("Open all open PRs (\(open.count))") { launch(open) }
            } label: {
                Text(verbatim: "Review " + String(open.count))
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(CardButtonStyle(tint: Theme.blue, prominent: true))
        }
    }
}
