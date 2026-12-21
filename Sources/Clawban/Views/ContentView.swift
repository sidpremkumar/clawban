import SwiftUI

/// ⌘B: hides the main window's sidebar, or brings it back.
private struct SidebarToggle: ViewModifier {
    @Binding var visibility: NavigationSplitViewVisibility

    func body(content: Content) -> some View {
        content.onReceive(NotificationCenter.default.publisher(for: .toggleSidebar)) { _ in
            withAnimation(Theme.snappy) { visibility = visibility == .detailOnly ? .all : .detailOnly }
        }
    }
}

struct ContentView: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.openWindow) private var openWindow
    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    @AppStorage("rexOnboardingBannerDismissed") private var rexBannerDismissed = false
    @State private var showingNewBoard = false
    @State private var showingRexOnboarding = false
    @State private var showingTour = false
    @AppStorage(GettingStarted.seenKey) private var tourSeen = false
    @State private var rexInstalled = false
    @State private var editingBoard: Board?
    /// New Board for a suggested captain, filled in.
    @State private var prefillBoard: BoardPrefill?
    @State private var suggestedMates = SuggestedMates()
    @State private var showingAgentSearch = false
    /// The pasted link ⌘K opens with, if it was opened by a paste.
    @State private var searchSeed = ""
    /// Read once at launch: feeding the live width back as `ideal` would fight the user's drag.
    @State private var sidebarWidth = PanelWidth.sidebar.saved()
    @State private var sidebarSaver = SidebarWidthSaver()
    @State private var sidebarMotion = SidebarMotion()
    @State private var history = NavigationHistory()
    /// ⌘B (View ▸ Show/Hide Sidebar) flips this.
    @State private var columnVisibility: NavigationSplitViewVisibility = .all

    private var splitView: some View {
        NavigationSplitView(columnVisibility: $columnVisibility) {
            SidebarView(showingNewBoard: $showingNewBoard, editingBoard: $editingBoard, prefillBoard: $prefillBoard,
                        onOpenRexOnboarding: { showingRexOnboarding = true })
                .environment(suggestedMates)
                .environment(history)
                .modifier(SidebarHeldWidth(initial: sidebarWidth, motion: sidebarMotion))
                .navigationSplitViewColumnWidth(min: PanelWidth.sidebar.min, ideal: sidebarWidth, max: PanelWidth.sidebar.max)
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { Perf.hit("geo.sidebar"); sidebarSaver.resized($0) }
        } detail: {
            if store.showingBridge {
                BridgeView()
                    .modifier(DetailHeaderBackground())
            } else if let board = store.board(store.selectedBoardID) {
                VStack(spacing: 0) {
                    if Self.showsSeededRexBanner(board: board, t3Installed: T3Client.isInstalled,
                                                 rexEnabled: rexEnabled, dismissed: rexBannerDismissed,
                                                 rexInstalled: rexInstalled) {
                        Banner(
                            text: "Rex detected on this Mac — enable Rex Runtime to launch and import active Rex sessions.",
                            symbol: "terminal.fill",
                            tint: Theme.accent,
                            actionTitle: "Enable Rex…",
                            onAction: { showingRexOnboarding = true },
                            onDismiss: { rexBannerDismissed = true }
                        )
                    }
                    // No `.id(board.id)`: BoardView keeps its toolbar across boards and keeps recent canvases alive.
                    BoardView(board: board, editingBoard: $editingBoard)
                        .modifier(DetailHeaderBackground())
                }
            } else {
                let offerRex = !T3Client.isInstalled && rexInstalled
                ContentUnavailableView {
                    Label("No board", systemImage: offerRex ? "terminal" : "rectangle.3.group")
                } description: {
                    Text(offerRex
                         ? "Enable Rex Runtime to import active Rex sessions into a \"Rex Sessions\" board, or create a board."
                         : "Make a board for chores, or link one to a Linear project.")
                } actions: {
                    if offerRex {
                        Button(rexEnabled ? "Import Active Rex Sessions…" : "Use Rex Runtime…") {
                            showingRexOnboarding = true
                        }
                        .buttonStyle(ActionButtonStyle(tier: .primary))
                    }
                    Button("New Board…") { showingNewBoard = true }
                        .buttonStyle(ActionButtonStyle(tier: offerRex ? .secondary : .primary))
                    Button("Getting Started") { showingTour = true }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Theme.canvas)
                .modifier(DetailHeaderBackground())
            }
        }
        .modifier(SidebarToggle(visibility: $columnVisibility))
        // Any way of showing or hiding the sidebar (⌘B, the toolbar button, a double-click on the divider).
        .onChange(of: columnVisibility) { sidebarMotion.began() }
        .containerBackground(Theme.canvas, for: .window)
        // A window-wide toolbar background would cover the top of the sidebar's floating panel.
        // The detail column paints its own header instead.
        .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
        .background { WindowThemeBridge(palette: Theme.palette) }
        // The card panel lives in BoardView, over the board's trailing edge.
        .background { CloseCardPanelShortcut() }
        .background { MouseNavigationMonitor(back: { history.goBack(in: store) }, forward: { history.goForward(in: store) }) }
        // Every board or card-panel change is a place to come back to, however it was made.
        // Isolated in a child view so selecting a card doesn't re-evaluate ContentView, BoardView, or SidebarView.
        .background { NavigationHistoryRecorder(history: history) }
        .onReceive(NotificationCenter.default.publisher(for: .navigateBack)) { _ in history.goBack(in: store) }
        .onReceive(NotificationCenter.default.publisher(for: .navigateForward)) { _ in history.goForward(in: store) }
    }

    var body: some View {
        splitView
        .sheet(isPresented: $showingNewBoard) {
            BoardSettingsSheet(existing: nil)
        }
        .sheet(item: $editingBoard) { board in
            BoardSettingsSheet(existing: board)
        }
        .sheet(item: $prefillBoard) { prefill in
            BoardSettingsSheet(existing: nil, prefill: prefill)
        }
        .sheet(isPresented: $showingAgentSearch, onDismiss: { searchSeed = "" }) {
            AgentSearchSheet(initialQuery: searchSeed)
        }
        .sheet(isPresented: $showingRexOnboarding) {
            RexImportSheet(boardID: nil, onboardingMode: true)
        }
        .sheet(isPresented: $showingTour) {
            GettingStartedView(onNewBoard: { showingNewBoard = true })
        }
        .onReceive(NotificationCenter.default.publisher(for: .showGettingStarted)) { _ in showingTour = true }
        .task {
            if GettingStarted.requested { showingTour = true }
            if GettingStarted.shouldShow(seen: tourSeen, isDemo: ClawbanApp.isDemo, isTesting: ClawbanApp.isTesting) {
                showingTour = true
                tourSeen = true  // Once it has been up, never by itself again.
            }
        }
        .onChange(of: showingTour) { _, showing in if !showing { GettingStarted.requested = false } }
        .background { PastedLinkRouter(store: store) { text in
            guard !showingNewBoard, editingBoard == nil, prefillBoard == nil, !showingAgentSearch, !showingRexOnboarding, !showingTour else { return }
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
        .task(id: rexEnabled) {
            // Only probe Rex installation on T3-absent Macs so T3-only users incur zero filesystem probes (`D1`).
            guard !T3Client.isInstalled else { rexInstalled = false; return }
            rexInstalled = await Task.detached { TrustedBinaryLocator.locateRex() != nil }.value
        }
        .onDisappear { AgentSearchRequest.mainWindowShown = false }
        .onReceive(NotificationCenter.default.publisher(for: .findAgent)) { _ in
            // ⌘K toggles; it waits while another sheet is up.
            if showingAgentSearch { showingAgentSearch = false }
            else if !showingNewBoard && editingBoard == nil && !showingRexOnboarding { showingAgentSearch = true }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            let boardID = store.selectedBoardID
            Task { await agents.refreshOnActivation(boardID: boardID) }
        }
        .onReceive(NotificationCenter.default.publisher(for: .showBridge)) { _ in
            // ⇧⌘B toggles: a second press goes back to the board underneath.
            withAnimation(Theme.snappy) { store.showingBridge.toggle() }
        }
        .onReceive(NotificationCenter.default.publisher(for: .newBoard)) { _ in showingNewBoard = true }
        .onReceive(NotificationCenter.default.publisher(for: .newTask)) { _ in
            // BoardView handles ⌘N; with no board to put a session on, the only thing to make is a board.
            if store.board(store.selectedBoardID) == nil { showingNewBoard = true }
        }
        .onReceive(NotificationCenter.default.publisher(for: .editBoard)) { _ in
            editingBoard = store.board(store.selectedBoardID)
        }
    }

    /// True ONLY on T3-absent Macs when Rex is installed, not yet enabled, not dismissed, and viewing seeded unlinked `"Chores"`.
    static func showsSeededRexBanner(board: Board, t3Installed: Bool, rexEnabled: Bool,
                                     dismissed: Bool, rexInstalled: Bool) -> Bool {
        !t3Installed && !rexEnabled && !dismissed && rexInstalled
            && board.name == "Chores" && !board.hasAgentWorkspace && !board.isLinear
    }
}

/// Fills the space behind the toolbar with the theme's toolbar color, over the detail column only, so the
/// sidebar keeps its full height and rounded top corners.
private struct DetailHeaderBackground: ViewModifier {
    func body(content: Content) -> some View {
        content.safeAreaInset(edge: .top, spacing: 0) {
            Color.clear.frame(height: 0).background(Theme.toolbar, ignoresSafeAreaEdges: [.top, .horizontal])
        }
    }
}

/// Whether the sidebar is sliding open or shut, so `SidebarHeldWidth` can keep its content still while it does.
@MainActor
final class SidebarMotion {
    private var sliding: ContinuousClock.Instant?
    /// About when the split view's show/hide animation has finished.
    private static let slide: Duration = .milliseconds(600)

    var isSliding: Bool { sliding.map { .now < $0 } ?? false }

    func began() {
        sliding = .now + Self.slide
        // Settings → Diagnostics → "Log performance timings": the frames the main thread serves during the slide.
        PerfTimings.dragBegan(.sidebar)
        Task { @MainActor in
            try? await Task.sleep(for: Self.slide)
            PerfTimings.dragEnded()
        }
    }
}

/// Lays the sidebar's content out at the sidebar's own width and keeps it that width while the split view slides the
/// column open or shut, so the content is clipped and revealed instead of being laid out again for every frame of
/// the slide (every row, at every width in between). Measured in a Release build on a demo board: about 310 ms to
/// about 230 ms of main-thread CPU per toggle, and the longest gap between frames from 35 ms to 19 ms.
/// A drag on the divider still resizes the content live.
private struct SidebarHeldWidth: ViewModifier {
    var motion: SidebarMotion
    @State private var held: CGFloat

    init(initial: CGFloat, motion: SidebarMotion) {
        self.motion = motion
        _held = State(initialValue: initial)
    }

    func body(content: Content) -> some View {
        content
            .frame(width: held)
            // minWidth 0: the fixed frame above would otherwise be the column's minimum width, and the sidebar
            // could be dragged wider but never narrower (it collapsed instead).
            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
                // Not mid-slide (the width runs from 0 to its full size), and not collapsed.
                guard !motion.isSliding, width >= PanelWidth.sidebar.min - 1, width != held else { return }
                held = width
            }
            // Cut off at the column's edge, running on under the toolbar like the sidebar's own background.
            .mask { Rectangle().ignoresSafeArea() }
            .overlay(alignment: .trailing) {
                Rectangle().fill(Theme.sidebarBorder).frame(width: 1).ignoresSafeArea()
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

/// One row of the sidebar's Agents section. Reads its own card, so one agent updating redraws only its row.
struct AgentRow: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var cardID: UUID
    @State private var hovering = false
    @State private var picking = false

    var body: some View {
        if let card = store.card(cardID) { rowContent(card) }
    }

    /// Click opens the agent's chat in the captain panel; the board view is one right-click away. A To Review row's click
    /// opens its PR in Linear instead (several: a popover to pick one), and its trailing chat button opens the agent's
    /// chat on its board (falling back to T3/Rex if it can't chat). Other rows show a T3/Rex icon on hover. The
    /// trailing button is a sibling of the row's button so its click doesn't do both.
    private func rowContent(_ card: Card) -> some View {
        let isOpenOnBoard = !store.isClosedColumn(card.columnID, on: card.boardID)
        let hasFailed = isOpenOnBoard && card.agent?.hasFailed == true
        let yourTurn = isOpenOnBoard && card.agent?.finishedAwaitingUser == true
        let needsUser = hasFailed || card.agent?.needsInput == true || yourTurn
        let isToReview = isOpenOnBoard && (card.agent.map { $0.hasOpenPR && !$0.isWorking && !$0.needsInput && !$0.isSettled } ?? false)
        let prPairs: [(PullRequestRef, PRDetails?)] = isToReview
            ? (card.agent?.pullRequests ?? []).map { ($0, agents.prs.box($0.url).details) }
            : []
        let prs = prPairs.isEmpty ? [] : PRLogic.reviewable(prPairs)
        let status = prPairs.isEmpty ? nil : PRLogic.reviewStatus(prPairs)
        return HStack(spacing: 4) {
            Button {
                switch prs.count {
                case 0:
                    // The chat opens here, in the captain panel; the icon beside it goes to T3 or Rex.
                    if !withAnimation(Theme.springy, { store.openAgentChat(cardID: card.id) }) { Self.open(card, store: store) }
                case 1: PROpener.openInLinear(prs[0].url)
                default: picking.toggle()
                }
            } label: {
                HStack(spacing: 7) {
                    if card.agent?.isWorking == true {
                        Spinner(color: Theme.sidebarMuted, size: 10, lineWidth: 1.5)
                            .frame(width: 15)
                    } else {
                        Image(systemName: card.agent?.symbol(awaitingUser: yourTurn) ?? "gearshape")
                            .dsFont(.meta, weight: .medium)
                            .foregroundStyle(needsUser ? (hasFailed ? Theme.redText : Theme.amberText) : Theme.sidebarMuted)
                            .frame(width: 15)
                    }
                    Text(card.title)
                        .dsFont(.body)
                        .foregroundStyle(Theme.sidebarText)
                        .lineLimit(1)
                    if let status {
                        Spacer(minLength: 2)
                        ReviewStatusIndicators(status: status, runtime: card.agent?.effectiveRuntime ?? .t3)
                    } else if let a = card.agent, a.status.isActive {
                        Spacer(minLength: 2)
                        TimelineView(.periodic(from: a.startedAt, by: 60)) { ctx in
                            Text(Elapsed.minutes(ctx.date.timeIntervalSince(a.startedAt)))
                                .dsFont(.mono)
                                .foregroundStyle(Theme.sidebarMuted)
                                .lineLimit(1)
                        }
                        .opacity(hovering && AgentOpener.canOpen(agent: a) ? 0 : 1)
                    }
                }
                // The whole row is the button, not just the icon and text.
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(agentHelp(card, prs: prs, status: status, hasFailed: hasFailed))
            .popover(isPresented: $picking, arrowEdge: .bottom) {
                PRReviewPicker(pullRequests: prs, openPR: PROpener.openInLinear) { picking = false }.environment(agents)
            }
            if Self.trailingAction(agent: card.agent, hasReviewablePRs: !prs.isEmpty, hovering: hovering) == .chat {
                AgentChatIconButton(cardID: card.id)
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5)
        .background(hovering ? Theme.sidebarRowHover : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(alignment: .trailing) {
            if case .openApp(let runtime) = Self.trailingAction(agent: card.agent, hasReviewablePRs: !prs.isEmpty, hovering: hovering) {
                AgentOpenIconButton(runtime: runtime) { Self.open(card, store: store) }
                    .padding(.trailing, 4)
            }
        }
        .onHover { hovering = $0 }
        .contextMenu {
            if prs.count == 1 {
                Button("Open PR in Linear") { PROpener.openInLinear(prs[0].url) }
                Button("Open PR on GitHub") { PROpener.openOnGitHub(prs[0].url) }
            }
            if card.agent?.canChat == true {
                Button("Open Chat", systemImage: "bubble.left") {
                    withAnimation(Theme.springy) { _ = store.openAgentChat(cardID: card.id) }
                }
            }
            if let agent = card.agent, AgentOpener.canOpen(agent: agent) {
                Button { Self.open(card, store: store) } label: { AgentOpenMenuLabel(runtime: agent.effectiveRuntime) }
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

    /// What the trailing icon button on a sidebar agent row does.
    enum TrailingAction: Equatable {
        case chat
        case openApp(AgentRuntimeKind)
    }

    static func trailingAction(agent: CardAgent?, hasReviewablePRs: Bool, hovering: Bool) -> TrailingAction? {
        guard let agent else { return nil }
        if hasReviewablePRs {
            if agent.canChat { return .chat }
            if AgentOpener.canOpen(agent: agent) { return .openApp(agent.effectiveRuntime) }
            return nil
        }
        guard hovering, AgentOpener.canOpen(agent: agent) else { return nil }
        return .openApp(agent.effectiveRuntime)
    }

    /// Open the agent via AgentOpener (T3 or Rex), or show its card when it has no open target.
    static func open(_ card: Card, store: AppStore) {
        Task { @MainActor in
            _ = await AgentOpener.open(card: card, store: store)
        }
    }

    private func agentHelp(_ card: Card, prs: [PullRequestRef], status: PRLogic.ReviewStatus?, hasFailed: Bool) -> String {
        let canOpen = card.agent.map(AgentOpener.canOpen(agent:)) == true
        let runtimeName = card.agent?.effectiveRuntime == .rex ? "Rex" : "T3 Code"
        let action = prs.count == 1 ? "Open the PR in Linear"
            : prs.count > 1 ? "Choose which of \(prs.count) open PRs to open in Linear"
            : card.agent?.canChat == true ? "Open the agent's chat (right-click for more)"
            : !canOpen ? "Show on the board"
            : "Open in \(runtimeName) (right-click to show it on the board)"
        if let status { return "\(status.text)\n\(action)" }
        if hasFailed {
            return "\(card.agent?.failure ?? T3Failures.genericMessage)\n\(action)"
        }
        guard let bg = card.agent?.backgroundWork, card.agent?.isBackgroundWorking == true else { return action }
        return "\(card.agent?.effectiveRuntime == .rex ? "Rex" : "T3"): Waiting · \(AgentHold.t3Wording(bg))\n\(action)"
    }
}

/// One board row of the sidebar. Reads its board and summary only, so card churn elsewhere doesn't redraw it.
struct BoardRow: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    var boardID: UUID
    var sectionID: UUID?
    @Binding var editingBoard: Board?
    @Binding var confirmDelete: Board?
    @Binding var confirmCompletion: Board?
    @State private var hovering = false
    @State private var dropTargeted = false
    @State private var renaming = false

    private var isSelected: Bool {
        if let target = store.boardClickTarget { return target == boardID }
        return !store.showingBridge && store.selectedBoardID == boardID
    }

    var body: some View {
        if let board = store.board(boardID) { rowContent(board) }
    }

    /// The icon, name and badges; only badges that ask something of the user get a color or an icon.
    /// Just the board icon and a text field while renaming.
    private func rowLabel(_ board: Board) -> some View {
        let summary = store.summary(for: board.id)
        let count = summary.openCount
        let waiting = summary.needingUserIDs.count
        return HStack(spacing: 7) {
            BoardIconView(board: board, size: 15)
                .foregroundStyle(isSelected ? Theme.sidebarText : Theme.sidebarMuted)
                .frame(width: 16)
            if renaming {
                InlineNameField(placeholder: "Board name", name: board.name) { name in
                    renaming = false
                    if let name { store.renameBoard(board.id, to: name) }
                }
                .dsFont(.body)
                .foregroundStyle(Theme.sidebarText)
                .padding(.vertical, -3)  // Same row height as the plain name.
                .padding(.leading, -5)
            } else {
                Text(board.name)
                    .dsFont(.body, weight: isSelected ? .semibold : .regular)
                    .foregroundStyle(Theme.sidebarText)
                    .lineLimit(1)
                    .opacity(board.isCompleted ? 0.6 : 1)
                Spacer(minLength: 4)
                let needs = board.inboxNeedsUserCount + waiting
                HStack(spacing: 5) {
                    if board.linear?.lastSyncError != nil {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .dsFont(.micro)
                            .foregroundStyle(Theme.amberText)
                            .help(board.linear?.lastSyncError ?? "")
                    }
                    // Crisp amber status dot + tabular mono count when waiting; quiet mono count otherwise.
                    if needs > 0 {
                        HStack(spacing: 4) {
                            StatusDot(color: Theme.amber, size: 6)
                            Text("\(needs)")
                                .dsFont(.mono, weight: .semibold)
                                .foregroundStyle(Theme.amberText)
                        }
                        .help("\(needs) waiting for you on this board: cards and inbox items")
                    } else if count > 0 {
                        Text("\(count)")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.sidebarMuted)
                    }
                }
                .opacity(hovering ? 0 : 1)  // Keeps exact width while hover rename pencil takes its place.
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5.5)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(isSelected ? Theme.selectionFill : (hovering ? Theme.sidebarRowHover : .clear),
                    in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.md)
                .strokeBorder(isSelected ? Theme.selectionBorder : .clear, lineWidth: 1)
        )
        .overlay(alignment: .top) {
            if dropTargeted {
                Capsule().fill(Theme.accent).frame(height: 2).padding(.horizontal, 4)
            }
        }
        .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
    }

    @ViewBuilder
    private func rowContent(_ board: Board) -> some View {
        Group {
            if renaming {
                rowLabel(board)
            } else {
                // ⌘-click while a PR review board is on show adds this board's captain to the PR chat instead.
                Button { if !Navigator.mentionCaptainIfCommandHeld(boardID: board.id, store: store) { store.selectBoardFromClick(board.id) } } label: { rowLabel(board) }
                    .buttonStyle(.plain)
                    // Open the board on press, like Finder's sidebar: a Button fires on release, and a click that
                    // moved a pixel became a drag and never opened the board. A passive mouse-down listener, not a
                    // SwiftUI DragGesture: a gesture here takes the drag away from `.draggable` and boards can't move.
                    .background(MouseDownInside {
                        if !Navigator.mentionCaptainIfCommandHeld(boardID: board.id, store: store) { store.selectBoardFromClick(board.id) }
                    })
                    .draggable(SidebarDrag.board(board.id)) { DragChip(text: board.name) }
                    .overlay(alignment: .trailing) {
                        if hovering {
                            HeaderIconButton(symbol: "pencil", help: "Rename board") { renaming = true }
                                .accessibilityLabel("Rename board")
                                .padding(.trailing, 3)
                        }
                    }
            }
        }
        .onHover { hovering = $0 }
        .dropDestination(for: String.self) { items, _ in
            dropTargeted = false
            guard let drag = items.compactMap(SidebarDrag.parse).first, case .board(let moving) = drag,
                  moving != board.id, !board.isCompleted else { return false }
            store.moveBoard(moving, toSection: sectionID, before: board.id)
            return true
        } isTargeted: { dropTargeted = $0 && !board.isCompleted }
        .contextMenu {
            Button("Board Settings…") { editingBoard = board }
            Menu("Move to Section") {
                Button("Boards / Linear (default)") { store.setSection(nil, forBoard: board.id) }
                ForEach(store.sections) { section in
                    Button(section.name) { store.setSection(section.id, forBoard: board.id) }
                }
            }
            if board.isLinear {
                Button("Sync Now") { Task { await linear.sync(boardID: board.id) } }
            }
            Divider()
            Button(board.isCompleted ? "Reopen Board…" : "Complete Board…") { confirmCompletion = board }
            Button("Delete Board…", role: .destructive) { confirmDelete = board }
        }
    }
}

struct SidebarView: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(SuggestedMates.self) private var suggested
    @Environment(NavigationHistory.self) private var history
    @Binding var showingNewBoard: Bool
    @Binding var editingBoard: Board?
    @Binding var prefillBoard: BoardPrefill?
    var onOpenRexOnboarding: () -> Void = {}
    @AppStorage(SuggestedMates.collapsedKey) private var suggestionsCollapsed = false
    @AppStorage(BoardCompletion.collapsedKey) private var completedCollapsed = true
    /// The natural height of the pinned sections' content.
    @State private var pinnedHeight: CGFloat = 0
    private static let pinnedMaxHeight: CGFloat = 240
    @State private var confirmDelete: Board?
    /// The board whose Complete Board… or Reopen Board… waits for confirmation.
    @State private var confirmCompletion: Board?
    /// Naming a section: a new one (`id` nil) or a rename.
    @State private var sectionEdit: SectionEdit?
    @State private var sectionName = ""

    struct SectionEdit: Identifiable {
        let id = UUID()
        var sectionID: UUID?
    }

    var body: some View {
        ScrollView(.vertical) {
            VStack(alignment: .leading, spacing: 2) {
                listContent
            }
            .task { store.adoptExistingReviewBoards() }
            .padding(.horizontal, 8)
            .padding(.top, 6)
            .padding(.bottom, 12)
        }
        .scrollIndicators(.automatic)
        .scrollContentBackground(.hidden)
        .background(Theme.sidebar.ignoresSafeArea())
        .safeAreaInset(edge: .bottom, spacing: 0) {
            VStack(spacing: 0) {
                pinnedSections
                IntegrationsFooter(onOpenRexOnboarding: onOpenRexOnboarding)
            }
        }
        // Rows scroll out of sight below the window buttons, not behind them.
        .safeAreaInset(edge: .top, spacing: 0) {
            Color.clear.frame(height: 0).background(Theme.sidebar, ignoresSafeAreaEdges: .top)
        }
        .task(id: linear.isConfigured) {
            if ClawbanApp.isDemo { suggested.loadDemo() }
            guard !ClawbanApp.isDemo, !ClawbanApp.isTesting else { return }
            while !Task.isCancelled {
                await suggested.refresh(client: linear.client)
                try? await Task.sleep(for: SuggestedMates.interval)
            }
        }
        .toolbar {
            ToolbarItemGroup {
                Button { history.goBack(in: store) } label: { Label("Back", systemImage: "chevron.left") }
                    .disabled(!history.canGoBack)
                    .help("Back (⌘[ or the mouse's back button)")
                Button { history.goForward(in: store) } label: { Label("Forward", systemImage: "chevron.right") }
                    .disabled(!history.canGoForward)
                    .help("Forward (⌘] or the mouse's forward button)")
            }
            ToolbarItem {
                Menu {
                    Button("New Board…") { showingNewBoard = true }
                    Button("New Section…") { sectionName = ""; sectionEdit = SectionEdit(sectionID: nil) }
                } label: { Label("New", systemImage: "plus") }
                    .help("New board (⇧⌘N) or sidebar section")
            }
        }
        .alert(sectionEdit?.sectionID == nil ? "New Section" : "Rename Section", isPresented: Binding(
            get: { sectionEdit != nil }, set: { if !$0 { sectionEdit = nil } })) {
            TextField("Name", text: $sectionName)
            Button(sectionEdit?.sectionID == nil ? "Create" : "Rename") {
                let name = sectionName.trimmingCharacters(in: .whitespacesAndNewlines)
                if !name.isEmpty {
                    if let id = sectionEdit?.sectionID { store.renameSection(id, to: name) } else { store.addSection(name: name) }
                }
                sectionEdit = nil
            }
            Button("Cancel", role: .cancel) { sectionEdit = nil }
        } message: {
            Text("Sections group boards in the sidebar. Move a board in with its right-click menu.")
        }
        .confirmationDialog("Delete “\(confirmDelete?.name ?? "")”?", isPresented: Binding(
            get: { confirmDelete != nil }, set: { if !$0 { confirmDelete = nil } }), presenting: confirmDelete) { b in
            Button("Delete Board", role: .destructive) { store.deleteBoard(b.id) }
        } message: { b in
            Text(b.isLinear
                 ? "Removes the board from Clawban. Issues in Linear are not touched."
                 : "Deletes the board and its cards. This can't be undone.")
        }
        .confirmationDialog(confirmCompletion.map { ($0.isCompleted ? "Reopen" : "Complete") + " “\($0.name)”?" } ?? "",
                            isPresented: Binding(get: { confirmCompletion != nil }, set: { if !$0 { confirmCompletion = nil } }),
                            presenting: confirmCompletion) { b in
            if b.isCompleted {
                Button("Reopen Board") { Task { await agents.reopenBoard(b.id) } }
            } else {
                Button("Complete Board") { Task { await agents.completeBoard(b.id) } }
            }
        } message: { b in
            if b.isCompleted {
                let hasT3Coord = [b.mate, b.minion].compactMap { $0 }.contains { $0.effectiveRuntime == .t3 }
                Text(!hasT3Coord ? "The board shows its own icon again."
                     : "Unsettles the captain and minion so they hear the board's updates again. Card threads stay as they are.")
            } else {
                Text(BoardCompletion.completeMessage(BoardCompletion.plan(board: b, cards: store.cards(in: b.id)),
                                                     runtime: b.effectiveRuntime))
            }
        }
    }

    /// The sidebar's rows: boards, Linear boards, the user's sections, then agents. Apart from `body`,
    /// which is too slow to type-check with them inline.
    @ViewBuilder
    private var listContent: some View {
        let isPRBoard: (UUID) -> Bool = { store.board($0)?.review?.preset != nil }
        let personal = store.boardIDs(linked: false).filter { !isPRBoard($0) }
        let linked = store.boardIDs(linked: true).filter { !isPRBoard($0) }
        let prBoards = (store.boardIDs(linked: false) + store.boardIDs(linked: true)).filter(isPRBoard)

        BridgeSidebarRow()
        dropHeader("Boards", section: nil).padding(.top, 6)
        ForEach(personal, id: \.self) { id in
            BoardRow(boardID: id, sectionID: nil, editingBoard: $editingBoard,
                     confirmDelete: $confirmDelete, confirmCompletion: $confirmCompletion)
        }

        if !linked.isEmpty {
            dropHeader("Linear", section: nil).padding(.top, 10)
            ForEach(linked, id: \.self) { id in
                BoardRow(boardID: id, sectionID: nil, editingBoard: $editingBoard,
                         confirmDelete: $confirmDelete, confirmCompletion: $confirmCompletion)
            }
        }

        prReviewSection(prBoards)

        ForEach(store.sections) { section in
            let ids = store.boardIDs(inSection: section.id)
            dropHeader(section.name, section: section.id)
                .padding(.top, 10)
                .draggable(SidebarDrag.section(section.id)) { DragChip(text: section.name) }
                .contextMenu {
                    Button("Rename Section…") { sectionName = section.name; sectionEdit = SectionEdit(sectionID: section.id) }
                    Button("Delete Section", role: .destructive) { store.deleteSection(section.id) }
                }
            ForEach(ids, id: \.self) { id in
                BoardRow(boardID: id, sectionID: section.id, editingBoard: $editingBoard,
                         confirmDelete: $confirmDelete, confirmCompletion: $confirmCompletion)
            }
        }

        SidebarAgentsSection()
    }

    /// The PR Review section: the review board and My PRs, each a button until it exists.
    @ViewBuilder
    private func prReviewSection(_ boards: [UUID]) -> some View {
        dropHeader("PR Review", section: nil).padding(.top, 10)
        ForEach(boards, id: \.self) { id in
            BoardRow(boardID: id, sectionID: nil, editingBoard: $editingBoard,
                     confirmDelete: $confirmDelete, confirmCompletion: $confirmCompletion)
        }
        ForEach(PRPreset.allCases.filter { p in !boards.contains { store.board($0)?.review?.preset == p } }, id: \.self) { p in
            Button { store.addPRBoard(p) } label: {
                Label(p.buttonTitle, systemImage: "plus").dsFont(.meta).foregroundStyle(Theme.sidebarMuted)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 10).padding(.vertical, 5).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(p == .needsReview ? "A board of the PRs people asked you to review"
                                    : "A board of your own open PRs: CI, reviewers, comments")
        }
    }

    /// Pinned under the scrolling rows: completed boards, then Linear projects the user is on that have no board yet.
    /// Both fold up. Expanded, they scroll past `pinnedMaxHeight` so they never crowd out the open boards.
    @ViewBuilder
    private var pinnedSections: some View {
        let completed = store.completedBoardIDs
        let suggestions = suggested.visible(linkedProjectIDs: store.linkedLinearProjectIDs)
        if !completed.isEmpty || !suggestions.isEmpty {
            VStack(spacing: 0) {
                Rectangle().fill(Theme.sidebarBorder).frame(height: 1)
                ScrollView(.vertical) {
                    VStack(alignment: .leading, spacing: 2) {
                        if !completed.isEmpty {
                            FoldHeader(title: "Completed · \(completed.count)", collapsed: $completedCollapsed,
                                       help: "Boards you completed. Right-click one to reopen it.")
                            if !completedCollapsed {
                                ForEach(completed, id: \.self) { id in
                                    BoardRow(boardID: id, sectionID: nil, editingBoard: $editingBoard,
                                             confirmDelete: $confirmDelete, confirmCompletion: $confirmCompletion)
                                }
                            }
                        }
                        if !suggestions.isEmpty {
                            FoldHeader(title: "Suggested Captains · \(suggestions.count)", collapsed: $suggestionsCollapsed,
                                       help: "Linear projects you're on that have no board yet.")
                            if !suggestionsCollapsed {
                                ForEach(suggestions) { SuggestedMateRow(project: $0, prefillBoard: $prefillBoard) }
                            }
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { pinnedHeight = $0 }
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(height: min(pinnedHeight, Self.pinnedMaxHeight))
            }
            .background(Theme.sidebar)
        }
    }

    /// A section header that takes dropped boards (into the section) and, for custom sections, dropped sections
    /// (reordering them before this one).
    private func dropHeader(_ title: String, section: UUID?) -> some View {
        DropHeader(title: title, section: section)
    }
}

/// The header of a section that folds up when clicked.
private struct FoldHeader: View {
    let title: String
    @Binding var collapsed: Bool
    let help: String

    var body: some View {
        Button {
            withAnimation(Theme.springy) { collapsed.toggle() }
        } label: {
            HStack(spacing: 5) {
                Text(title).dsFont(.meta, weight: .semibold).lineLimit(1)
                Image(systemName: "chevron.right")
                    .dsFont(.micro, weight: .bold)
                    .rotationEffect(.degrees(collapsed ? 0 : 90))
                Spacer(minLength: 0)
            }
            .foregroundStyle(Theme.sidebarMuted)
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("\(help) Click to \(collapsed ? "show" : "hide") them.")
        .accessibilityValue(collapsed ? "Collapsed" : "Expanded")
    }
}

private struct DropHeader: View {
    @Environment(AppStore.self) private var store
    let title: String
    let section: UUID?
    @State private var targeted = false

    var body: some View {
        Text(title)
            .dsFont(.meta, weight: .semibold)
            .foregroundStyle(Theme.sidebarMuted)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(targeted ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(targeted ? Theme.selectionBorder : .clear, lineWidth: 1))
            .contentShape(Rectangle())
            .dropDestination(for: String.self) { items, _ in
                targeted = false
                guard let drag = items.compactMap(SidebarDrag.parse).first else { return false }
                switch drag {
                case .board(let id): store.moveBoard(id, toSection: section)
                case .section(let id):
                    guard let section else { return false }
                    store.moveSection(id, before: section)
                }
                return true
            } isTargeted: { targeted = $0 }
    }
}

/// The picture that follows the pointer while dragging: the name, not the raw payload text.
private struct DragChip: View {
    let text: String
    var body: some View {
        Text(text).lineLimit(1)
            .padding(.horizontal, 10).padding(.vertical, 5)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 6))
    }
}

/// Syncs the hosting NSWindow's background color and titlebar chrome with the active theme so
/// the titlebar and window edges match the canvas instead of showing macOS's default grey chrome.
///
/// Window appearance (`darkAqua` / `aqua`) is owned by `.preferredColorScheme(themes.colorScheme)` on the
/// scene root (`ClawbanApp`); mutating `window.appearance` here synchronously re-enters AppKit's appearance
/// propagation and ping-pongs with SwiftUI's `AppKitWindowController` when switching light/dark themes.
private struct WindowThemeBridge: NSViewRepresentable {
    var palette: ThemePalette

    func makeNSView(context: Context) -> BridgeView {
        let v = BridgeView()
        v.palette = palette
        return v
    }

    func updateNSView(_ view: BridgeView, context: Context) {
        view.palette = palette
        view.apply()
    }

    final class BridgeView: NSView {
        var palette: ThemePalette = .classic

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            apply()
        }

        func apply() {
            guard let window else { return }
            let bg = palette.toolbarColor.nsColor
            if window.backgroundColor != bg { window.backgroundColor = bg }
            if !window.titlebarAppearsTransparent { window.titlebarAppearsTransparent = true }
            if window.titlebarSeparatorStyle != .none { window.titlebarSeparatorStyle = .none }
        }
    }
}

/// Records the board, card panel and captain view's chat into `NavigationHistory` without subscribing `ContentView.body`
/// to any of them.
private struct NavigationHistoryRecorder: View {
    @Environment(AppStore.self) private var store
    var history: NavigationHistory

    private var location: NavLocation {
        NavLocation(boardID: store.selectedBoardID, cardID: store.selectedCardID,
                    mate: store.selectedBoardID.map { MateSpot(store.matePanel(for: $0)) },
                    bridge: store.showingBridge)
    }

    var body: some View {
        Color.clear
            .onChange(of: location, initial: true) { _, place in
                history.record(place)
            }
    }
}

/// Isolated sidebar Agents section so agent group churn doesn't re-evaluate board sections or pinned lists.
private struct SidebarAgentsSection: View {
    @Environment(AppStore.self) private var store
    @AppStorage("sidebarActiveAgentsCollapsed") private var collapsed = false

    var body: some View {
        let groups = store.agentGroups
        if !groups.isEmpty {
            let total = groups.reduce(0) { $0 + $1.ids.count }
            Button {
                withAnimation(Theme.snappy) { collapsed.toggle() }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "chevron.right")
                        .dsFont(.micro, weight: .bold)
                        .rotationEffect(.degrees(collapsed ? 0 : 90))
                    Text("Active Agents")
                        .dsFont(.meta, weight: .semibold)
                    Spacer(minLength: 4)
                    Text("\(total)")
                        .dsFont(.mono)
                }
                .foregroundStyle(Theme.sidebarMuted)
                .padding(.horizontal, 8)
                .padding(.top, 12)
                .padding(.bottom, 3)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Active agents across boards. Click to \(collapsed ? "expand" : "collapse").")
            .accessibilityValue(collapsed ? "Collapsed" : "Expanded")

            if !collapsed {
                ForEach(groups) { entry in
                    HStack(spacing: 4) {
                        Text(entry.group.title)
                            .dsFont(.micro, weight: .semibold)
                            .foregroundStyle(Theme.sidebarMuted)
                        Text("\(entry.ids.count)")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.sidebarMuted.opacity(0.75))
                        Spacer()
                        if entry.group == .recentlyFinished {
                            Button("Clear All") { store.markAllFinishesRead() }
                                .buttonStyle(.plain)
                                .dsFont(.micro)
                                .foregroundStyle(Theme.sidebarMuted)
                                .help("Mark every finished run as seen")
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.top, 7)
                    .padding(.bottom, 2)

                    ForEach(entry.ids, id: \.self) { AgentRow(cardID: $0) }
                }
            }
        }
    }
}

/// Single shared local `.leftMouseDown` monitor for all `MouseDownInside` probes instead of one `NSEvent` monitor per board row.
@MainActor
private final class MouseDownRegistry {
    static let shared = MouseDownRegistry()
    private var probes: [ObjectIdentifier: WeakProbe] = [:]
    private var monitor: Any?

    private struct WeakProbe {
        weak var view: MouseDownInside.Probe?
    }

    func register(_ probe: MouseDownInside.Probe) {
        probes[ObjectIdentifier(probe)] = WeakProbe(view: probe)
        ensureMonitor()
    }

    func unregister(_ probe: MouseDownInside.Probe) {
        probes[ObjectIdentifier(probe)] = nil
        if probes.isEmpty, let monitor {
            NSEvent.removeMonitor(monitor)
            self.monitor = nil
        }
    }

    private func ensureMonitor() {
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .leftMouseDown) { [weak self] event in
            MainActor.assumeIsolated {
                self?.dispatch(event)
            }
            return event
        }
    }

    private func dispatch(_ event: NSEvent) {
        guard !event.modifierFlags.contains(.control), let eventWindow = event.window else { return }
        let loc = event.locationInWindow
        var dead: [ObjectIdentifier] = []
        for (key, weakProbe) in probes {
            guard let probe = weakProbe.view else {
                dead.append(key)
                continue
            }
            guard probe.window === eventWindow, !probe.isHiddenOrHasHiddenAncestor else { continue }
            if probe.bounds.contains(probe.convert(loc, from: nil)) {
                probe.action()
                break
            }
        }
        for key in dead { probes[key] = nil }
    }
}

/// Calls `action` on a plain left mouse-down inside this view, then lets the click carry on untouched, so the
/// view's buttons, `.draggable` and context menu work as before. Control-click (a context menu) is left alone.
struct MouseDownInside: NSViewRepresentable {
    var action: () -> Void

    func makeNSView(context: Context) -> Probe { Probe() }
    func updateNSView(_ view: Probe, context: Context) { view.action = action }
    static func dismantleNSView(_ view: Probe, coordinator: ()) { view.stop() }

    final class Probe: NSView {
        var action: () -> Void = {}

        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if window != nil {
                MouseDownRegistry.shared.register(self)
            } else {
                stop()
            }
        }

        func stop() {
            MouseDownRegistry.shared.unregister(self)
        }
    }
}

enum SidebarDrag {
    case board(UUID), section(UUID)

    static func board(_ id: UUID) -> String { "clawban-board:\(id.uuidString)" }
    static func section(_ id: UUID) -> String { "clawban-section:\(id.uuidString)" }

    static func parse(_ text: String) -> SidebarDrag? {
        let parts = text.split(separator: ":", maxSplits: 1).map(String.init)
        guard parts.count == 2, let id = UUID(uuidString: parts[1]) else { return nil }
        switch parts[0] {
        case "clawban-board": return .board(id)
        case "clawban-section": return .section(id)
        default: return nil
        }
    }
}

/// A Linear project the user is on that has no board: click to make its board and start a captain.
/// Gray throughout, so it reads as an offer and not as one of the user's boards.
struct SuggestedMateRow: View {
    @Environment(AppStore.self) private var store
    @Environment(SuggestedMates.self) private var suggested
    var project: LinearMyProject
    @Binding var prefillBoard: BoardPrefill?
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 4) {
            Button(action: open) {
                HStack(spacing: 7) {
                    Image(systemName: "sailboat").dsFont(.meta).foregroundStyle(Theme.sidebarMuted).frame(width: 16)
                    Text(project.name).dsFont(.body).foregroundStyle(Theme.sidebarMuted).lineLimit(1)
                    Spacer(minLength: 4)
                    Text(project.teams.nodes.map(\.key).joined(separator: ", "))
                        .dsFont(.mono).foregroundStyle(Theme.sidebarMuted).lineLimit(1)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Make a board for \(project.name) and start its captain")
            Button { suggested.dismiss(project.id) } label: {
                Image(systemName: "xmark").dsFont(.micro, weight: .bold).foregroundStyle(Theme.sidebarMuted)
            }
            .buttonStyle(.plain)
            .help("Don't suggest this project")
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5.5)
        .background(hovering ? Theme.sidebarRowHover : Theme.ink.opacity(0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .onHover { hovering = $0 }
        .contextMenu {
            Button("Make Board and Start Captain…", action: open)
            if let url = project.url, URL(string: url) != nil {
                Button("Open in Linear") { LinearOpener.open(url: url) }
            }
            Divider()
            Button("Don't Suggest") { suggested.dismiss(project.id) }
        }
    }

    private func open() {
        prefillBoard = SuggestedMates.prefill(for: project, boards: store.storage.boards)
    }
}
