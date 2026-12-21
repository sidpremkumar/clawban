import SwiftUI

struct BoardView: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(ThemeStore.self) private var themes
    /// The selected board. The chrome (toolbar, sheets, panels) acts on it; canvases of recent boards stay alive behind it.
    var board: Board
    @Binding var editingBoard: Board?
    @State private var filter = BoardFilter()
    @State private var alive = AliveBoards()
    @State private var drags = BoardDragRegistry()
    @State private var addRequest: UUID?
    @State private var prPanelOpen = false
    @State private var panelLayout = CardPanelLayout()
    /// The captain panel's measured width (divider included) and its board, while it is shown and, after it
    /// closes, until it has slid out (see `MateInset`). Only `MateInset` reads it, so a drag re-evaluates
    /// the padding, not this body (and with it the selected canvas).
    @State private var mateRoom = MateRoomBox()
    @State private var quickTaskOpen = false
    @State private var canvasSheetOpen = false
    @State private var importTarget: ColumnTarget?
    /// A column's "New T3 Session…": the quick task sheet, placing the card in that column.
    @State private var sessionTarget: ColumnTarget?
    /// "Import T3 Session…": a thread the user started in T3 Code, as a card (in that column, or by its state).
    @State private var t3ImportTarget: ColumnTarget?
    @State private var forceT3ImportTarget: ColumnTarget?
    @State private var linkTarget: LinkTarget?
    @State private var prLabelsTarget: PRLabelsTarget?
    @State private var switchThreadTarget: PRLabelsTarget?
    @State private var resyncOpen = false

    /// The room the selected canvas leaves on its trailing edge for the captain panel (see `MateInset`).
    private func mateInset(active: Bool = true) -> MateInset {
        MateInset(board: board.id, room: mateRoom, layout: panelLayout, active: active)
    }
    /// The captain takes the window instead of the board (`MatePanelState.fullView`), once the board has a captain.
    private var showsFullView: Bool { store.showsShippingYard(board) }
    /// About when `Theme.springy` (the toggle's animation) has landed.
    private static let mateSlide: Duration = .milliseconds(400)

    /// Search and Show Done for the selected board; another board's leftovers read as defaults.
    private var currentFilter: BoardFilter { filter.resolved(for: board.id) }
    private var searchBinding: Binding<String> {
        Binding(get: { currentFilter.search }, set: { var f = currentFilter; f.search = $0; filter = f })
    }
    private var showDoneBinding: Binding<Bool> {
        Binding(get: { currentFilter.showDone }, set: { var f = currentFilter; f.showDone = $0; filter = f })
    }

    var body: some View {
        let _ = Perf.hit("body.BoardView")
        @Bindable var store = store
        // Canvases of recent boards stay built and hidden, so a switch is a show/hide. The toolbar, search
        // field and sheets are one set, so switching doesn't re-lay out the window's toolbar either.
        // The captain panel sits in the room the selected canvas leaves on its trailing edge (trailing inset).
        // Only the selected canvas makes room, so opening or closing it never changes the size the hidden
        // canvases are offered.
        canvases
            // A PR review board shows its review view over the kanban (kept alive underneath, so switching is instant).
            .overlay {
                if board.showsReview {
                    PRReviewBoardView(board: board, openBoardSettings: { editingBoard = board })
                        .id(board.id)
                        .modifier(mateInset())
                        .transition(.opacity)
                }
            }
            // The canvas's ScrollView stretches under the next bar (safe-area expansion), so its own frame
            // is too big; the card panel docks to this area (minus the captain panel), clipped to the safe frame.
            .background {
                Color.clear
                    .modifier(mateInset())
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { Perf.hit("geo.canvas"); panelLayout.canvas = $0 }
            }
            .transaction(value: store.matePanelOpen) { $0.animation = nil }
            // Recent boards' open chat panels stay built and hidden (like their canvases), so a switch back is a
            // show/hide. Hidden ones don't poll (see `MateThreadPolling`) and aren't re-evaluated by the board.
            .overlay(alignment: .trailing) {
                ZStack(alignment: .trailing) {
                    ForEach(alive.rendered(selected: board.id), id: \.self) { id in
                        KeptMatePanelSlot(boardID: id, active: id == board.id, activeBoard: id == board.id ? board : nil,
                                          editingBoard: $editingBoard, layout: panelLayout, mateRoom: mateRoom,
                                          showsFullView: id == board.id && showsFullView)
                            .equatable()
                            .zIndex(id == board.id ? 1 : 0)
                    }
                }
                .frame(maxHeight: .infinity)
            }
            // The Shipping Yard covers the board, which isn't built under it (see `AliveCanvasSlot`).
            // Keyed by board id so transferring the Yard straight to another board resets per-board view state.
            .overlay {
                if showsFullView { ShippingYardView(board: board).id(board.id).transition(.opacity) }
            }
            .task(id: store.matePanelOpen) {
                // Opened: the board holds its width until the panel has slid in (see `MateInset`).
                if store.matePanelOpen {
                    guard store.matePanelIsSlidingIn(board.id) else { return }
                    try? await Task.sleep(for: Self.mateSlide)
                    if !Task.isCancelled { mateRoom.landed += 1 }
                    return
                }
                // Closed: keep the room until the panel has slid out of it.
                guard mateRoom.room != nil else { return }
                try? await Task.sleep(for: Self.mateSlide)
                if !Task.isCancelled, !store.matePanelOpen { mateRoom.room = nil }
            }
        .background(Theme.canvas)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { Perf.hit("geo.safe"); panelLayout.safe = $0 }
        .safeAreaInset(edge: .top, spacing: 0) {
            VStack(spacing: 0) {
                // One bar per board: switching boards swaps it instead of animating the old bar into the new
                // one. Its `.animation(value: waiting)` and numeric-text transitions otherwise ran on every
                // switch, rendering text frames on the main thread (about half of a board switch's cost).
                NextBar(board: board, onSelectCard: revealAndSelect, onJumpToCard: jumpTo).id(board.id)
                banners
            }
        }
        .navigationTitle(board.name)
        .onChange(of: board.id, initial: true) {
            alive.visit(board.id)
            drags.retain(Set(alive.ids))
            // What used to reset when the whole board view was rebuilt per board (search and Show Done
            // already read as defaults for the new board).
            filter = BoardFilter()
            if prPanelOpen { prPanelOpen = false }
            addRequest = nil
            // The new board's panel (open or not) is its own; a panel sliding out on the old one doesn't hold room.
            if mateRoom.room?.board != board.id { mateRoom.room = nil }
            // A notification's bar belongs to the board it opened.
            if let landing = store.landing, landing.boardID != board.id { store.landing = nil }
            if let spot = store.spotlight, spot.boardID != board.id { store.spotlight = nil }
        }
        .onChange(of: store.allBoardIDs) { _, ids in
            alive.prune(keeping: Set(ids))
            drags.retain(Set(alive.ids))
        }
        .searchable(text: searchBinding, placement: .toolbar, prompt: "Filter")
        .toolbar {
            // Left to right: everything about the board itself, its PRs, the main action, then the side panel.
            ToolbarItem { boardMenu }
            if board.isReviewBoard {
                ToolbarItem { reviewToggle }
            }
            if showsPRButton && !board.showsReview {
                ToolbarItem { BoardPRButton(board: board, isPresented: $prPanelOpen) }
            }
            if !board.showsReview { ToolbarItem { newMenu } }
            ToolbarItem {
                Toggle(isOn: Binding(get: { store.matePanelOpen || showsFullView }, set: { v in
                    withAnimation(Theme.springy) {
                        // In the Shipping Yard the button goes back to the board.
                        if !v, showsFullView { store.updateMatePanel(for: board.id) { $0.fullView = false } } else { store.matePanelOpen = v }
                    }
                })) {
                    MateToolbarLabel(board: board)
                }
                .help("Captain: show or hide the chat with the agent that runs this board (⌥⌘M)")
                .keyboardShortcut("m", modifiers: [.command, .option])
            }
            if board.mate != nil {
                ToolbarItem {
                    Toggle(isOn: Binding(get: { showsFullView }, set: { v in
                        withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.fullView = v } }
                    })) {
                        ShippingYardToolbarLabel(board: board, isOpen: showsFullView)
                    }
                    .help(ShippingYard.help)
                    .keyboardShortcut("y", modifiers: [.command, .option])
                }
            }
        }
        // These handlers exist once, so they only ever act on the selected board.
        .onReceive(NotificationCenter.default.publisher(for: .newCard)) { _ in
            let columns = board.visibleColumns(showDone: currentFilter.showDone)
            addRequest = columns.first(where: { $0.role == .todo })?.id ?? columns.first?.id
        }
        .onReceive(NotificationCenter.default.publisher(for: .newTask)) { _ in quickTaskOpen = true }
        .sheet(isPresented: $quickTaskOpen) { QuickTaskSheet(boardID: board.id) }
        .sheet(isPresented: $canvasSheetOpen) { LinkCanvasSheet(boardID: board.id) }
        .sheet(isPresented: $resyncOpen) { DueResyncSheet(boardID: board.id) }
        .sheet(item: $sessionTarget) { target in QuickTaskSheet(boardID: board.id, columnID: target.columnID) }
        // No column: the card goes to To Do (or, on a Linear board, the issue's status column).
        .onReceive(NotificationCenter.default.publisher(for: .importLinearIssue)) { _ in
            importTarget = ColumnTarget(columnID: nil)
        }
        .sheet(item: $importTarget) { target in LinearImportSheet(boardID: board.id, columnID: target.columnID) }
        .onReceive(NotificationCenter.default.publisher(for: .importT3Session)) { _ in
            t3ImportTarget = ColumnTarget(columnID: nil)
        }
        .sheet(item: $t3ImportTarget) { target in
            if RuntimeRegistry.interactiveRuntime(for: board) == .rex {
                RexImportSheet(boardID: board.id, columnID: target.columnID)
            } else {
                T3ImportSheet(boardID: board.id, columnID: target.columnID)
            }
        }
        .sheet(item: $forceT3ImportTarget) { target in
            T3ImportSheet(boardID: board.id, columnID: target.columnID)
        }
        // A card's "Link Linear Ticket…" (context menu): only this board's cards.
        .onReceive(NotificationCenter.default.publisher(for: .linkLinearIssue)) { note in
            guard let id = note.object as? UUID, store.card(id)?.boardID == board.id else { return }
            linkTarget = LinkTarget(cardID: id)
        }
        .sheet(item: $linkTarget) { target in LinkLinearIssueSheet(cardID: target.cardID) }
        // A card's "PR Labels…" (context menu): only this board's cards.
        .onReceive(NotificationCenter.default.publisher(for: .editCardPRLabels)) { note in
            guard let id = note.object as? UUID, store.card(id)?.boardID == board.id else { return }
            prLabelsTarget = PRLabelsTarget(cardID: id)
        }
        .sheet(item: $prLabelsTarget) { target in CardPRLabelsSheet(cardID: target.cardID) }
        // A card's "Switch Thread…" (context menu): only this board's cards.
        .onReceive(NotificationCenter.default.publisher(for: .switchCardThread)) { note in
            guard let id = note.object as? UUID, store.card(id)?.boardID == board.id else { return }
            switchThreadTarget = PRLabelsTarget(cardID: id)
        }
        .sheet(item: $switchThreadTarget) { target in ThreadSwitchSheet(cardID: target.cardID) }
    }

    /// "⋯": what you do to the board as a whole, and rarely. Isolated so `linear.isSyncing` doesn't invalidate `BoardView.body`.
    private var boardMenu: some View {
        BoardOptionsMenu(
            board: board,
            showDoneBinding: showDoneBinding,
            linearURL: linearURL,
            onResync: { resyncOpen = true },
            onLinkCanvas: { canvasSheetOpen = true },
            onEditBoard: { editingBoard = board }
        )
    }

    /// A review board's switch between the review view and its kanban cards.
    private var reviewToggle: some View {
        Picker("View", selection: Binding(
            get: { board.showsReview },
            set: { v in withAnimation(Theme.snappy) { store.updateReview(board.id) { $0.showsKanban = v ? nil : true } } }
        )) {
            Label("Review", systemImage: "arrow.triangle.pull").tag(true)
            Label("Cards", systemImage: "square.grid.3x1.below.line.grid.1x2").tag(false)
        }
        .pickerStyle(.segmented)
        .help("Switch between reviewing pull requests and this board's cards")
    }

    /// The main action: a click starts a session, the arrow has the other ways to add a card.
    private var newMenu: some View {
        let isRexBoard = RuntimeRegistry.interactiveRuntime(for: board) == .rex
        let showMixedImport = isRexBoard && T3Client.isInstalled && !board.hasAgentWorkspace
        return Menu {
            Button(isRexBoard ? "New Rex Session…" : "New T3 Session…") { quickTaskOpen = true }
            Button("New Card") { NotificationCenter.default.post(name: .newCard, object: nil) }
            Divider()
            Button(isRexBoard ? "Import Rex Session…" : "Import T3 Session…") { t3ImportTarget = ColumnTarget(columnID: nil) }
            if showMixedImport {
                Button("Import T3 Session…") { forceT3ImportTarget = ColumnTarget(columnID: nil) }
            }
            Button("Import Linear Issue…") { importTarget = ColumnTarget(columnID: nil) }
        } label: {
            Label("New Session", systemImage: "plus").labelStyle(.titleAndIcon)
        } primaryAction: {
            quickTaskOpen = true
        }
        .help(isRexBoard
              ? "New Rex Session: start a coding agent in Rex on its own card, or make a new board (⌘N)"
              : "New T3 Session: start a coding agent on its own card, or make a new board (⌘N)")
    }

    /// The pull request button shows once the board can have agent PRs.
    private var showsPRButton: Bool { board.hasAgentWorkspace || store.summary(for: board.id).hasAgentOrT3 }

    /// The selected board's canvas on top of the kept-alive ones.
    /// Each slot is isolated so hidden boards never register `boardSignal(hiddenID)` on `BoardView.body`.
    private var canvases: some View {
        ZStack(alignment: .topLeading) {
            ForEach(alive.rendered(selected: board.id), id: \.self) { id in
                let active = id == board.id
                AliveCanvasSlot(
                    boardID: id,
                    activeBoard: active ? board : nil,
                    drag: drags.drag(for: id),
                    filter: active ? currentFilter : BoardFilter(boardID: id),
                    addRequest: $addRequest,
                    onImport: { importTarget = ColumnTarget(columnID: $0) },
                    onNewSession: { sessionTarget = ColumnTarget(columnID: $0) },
                    onImportSession: { t3ImportTarget = ColumnTarget(columnID: $0) },
                    onImportT3Session: { forceT3ImportTarget = ColumnTarget(columnID: $0) }
                )
                // Outside the hosting view, so the canvas takes its new size in the same layout pass as
                // the panel, not whenever the hosted graph next updates.
                .modifier(mateInset(active: active))
                .opacity(active ? 1 : 0)
                .allowsHitTesting(active)
                .accessibilityHidden(!active)
                .zIndex(active ? 1 : 0)
            }
        }
    }

    private var linearURL: URL? {
        // Issue URLs look like https://linear.app/<workspace>/issue/KEY-1/…; reuse the workspace.
        guard let l = board.linear,
              let issueURL = store.summary(for: board.id).firstLinearURL.flatMap({ URL(string: $0) }),
              let ws = issueURL.pathComponents.dropFirst().first else { return nil }
        return URL(string: "https://linear.app/\(ws)/team/\(l.teamKey)/all")
    }

    @ViewBuilder
    private var banners: some View {
        // Just arrived from a notification: what it was and who asked, until dismissed or the board changes.
        if let landing = store.landing, landing.boardID == board.id {
            Banner(text: landing.text, symbol: "bell.badge.fill", tint: Theme.accent,
                   actionTitle: landing.t3Link == nil ? nil : "Open in T3",
                   onAction: landing.t3Link.map { link in { AgentOpener.openT3Link(link) } },
                   onDismiss: { store.landing = nil })
        }
        if board.isLinear && !linear.isConfigured {
            Banner(text: "Connect Linear in Settings (⌘,) to sync this board.", symbol: "key.fill", tint: Theme.amber)
        } else if let err = board.linear?.lastSyncError {
            Banner(text: err.contains("Linear refused") ? err : "Linear sync failed: \(err)", symbol: "exclamationmark.triangle.fill", tint: Theme.amber)
        }
        if let err = agents.lastError {
            let mentionsT3 = err.localizedCaseInsensitiveContains("t3") || err.localizedCaseInsensitiveContains("thread")
            let isRexErr = !mentionsT3 && (board.rex != nil || err.localizedCaseInsensitiveContains("rex"))
            let offersRexLaunch = isRexErr && (agents.rexReachable == false
                                               || err.localizedCaseInsensitiveContains("not running")
                                               || err.localizedCaseInsensitiveContains("remote control")
                                               || err.localizedCaseInsensitiveContains("not reachable")
                                               || err.localizedCaseInsensitiveContains("connect")
                                               || err.localizedCaseInsensitiveContains("daemon"))
            Banner(
                text: isRexErr ? "Rex: \(err)" : "T3 Code: \(err)",
                symbol: "exclamationmark.octagon.fill",
                tint: Theme.red,
                actionTitle: offersRexLaunch ? (err.localizedCaseInsensitiveContains("remote control") ? "Enable Remote Control" : "Start Rex") : nil,
                onAction: offersRexLaunch ? { Self.openRexApp() } : nil
            )
        }
        if let notice = store.notice {
            let isRemoteControl = notice.localizedCaseInsensitiveContains("remote control")
            Banner(
                text: notice,
                symbol: isRemoteControl ? "exclamationmark.triangle.fill" : "link.badge.plus",
                tint: Theme.amber,
                actionTitle: isRemoteControl ? "Open Rex" : nil,
                onAction: isRemoteControl ? { Self.openRexApp() } : nil,
                onDismiss: { store.notice = nil }
            )
        }
    }

    private static func openRexApp() {
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: RexClient.rexAppBundleID) {
            NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
        }
    }

    /// A "needs you" item in the bar: reveal and select the card, then scroll the board to it and pulse it, as a
    /// notification click does but without its bar.
    private func jumpTo(_ card: Card) {
        revealAndSelect(card)
        store.spotlight = CardSpotlight(cardID: card.id, boardID: board.id)
    }

    /// Makes sure `card` is visible on the canvas (turning on Show Done or clearing filters/Shipping Yard that hide it)
    /// and selects it so its detail popover opens.
    private func revealAndSelect(_ card: Card) {
        var f = currentFilter
        var changed = false
        if board.isClosedColumn(card.columnID), !f.showDone {
            f.showDone = true
            changed = true
        }
        let q = f.search.trimmingCharacters(in: .whitespaces)
        if !q.isEmpty,
           !card.title.localizedCaseInsensitiveContains(q),
           !card.notes.localizedCaseInsensitiveContains(q),
           !(card.linearIssue?.identifier.localizedCaseInsensitiveContains(q) ?? false),
           !card.labels.contains(where: { $0.localizedCaseInsensitiveContains(q) }) {
            f.search = ""
            changed = true
        }
        if changed { filter = f }

        let panel = store.matePanel(for: board.id)
        let leavingFull = panel.fullView
        let clearingMission = panel.filterMissionID != nil && card.missionID != panel.filterMissionID
        if leavingFull || clearingMission {
            store.updateMatePanel(for: board.id) { state in
                if leavingFull { state.fullView = false }
                if clearingMission { state.filterMissionID = nil }
            }
            changed = true
        }

        if changed {
            let id = card.id
            Task { @MainActor in
                await Task.yield()
                store.selectedCardID = id
            }
        } else {
            store.selectedCardID = card.id
        }
    }
}

/// The room a board's captain panel takes beside it: the panel's measured width, divider included.
private struct MateRoom: Equatable {
    var board: UUID
    var width: CGFloat
}

/// The ring around the card a clicked notification is about: it pulses a few times, then fades away.
struct ArrivalRing: View {
    static let lifetime: TimeInterval = 6
    var at: Date
    @State private var bright = false
    @State private var gone = false

    var body: some View {
        RoundedRectangle(cornerRadius: DS.Radius.lg + 2)
            .stroke(Theme.focusRing, lineWidth: 2)
            .padding(-2)
            .opacity(gone ? 0 : (bright ? 1 : 0.3))
            .allowsHitTesting(false)
            .task(id: at) {
                gone = false
                for _ in 0..<3 {
                    withAnimation(.easeInOut(duration: 0.35)) { bright = true }
                    try? await Task.sleep(for: .milliseconds(450))
                    withAnimation(.easeInOut(duration: 0.35)) { bright = false }
                    try? await Task.sleep(for: .milliseconds(450))
                }
                withAnimation(.easeOut(duration: 0.8)) { gone = true }
            }
    }
}

/// Where the board view keeps its `MateRoom`: a reference, so setting it re-evaluates only what reads it.
@MainActor @Observable
private final class MateRoomBox {
    var room: MateRoom?
    /// Bumped once the panel has slid in, so the inset (which holds off until then) is read again.
    var landed = 0
}

/// The room the selected canvas leaves on its trailing edge for the captain panel, which sits beside the board in it,
/// never over it. The room never animates (that would re-lay out the board every frame): on open the panel slides in
/// over the board, which narrows once the panel has landed (narrowing it first leaves a bare strip of canvas color
/// where the panel is still arriving); on close the panel slides out of it and the board widens once it has gone.
/// Before the panel is measured, the board's saved width, so the first open doesn't snap a frame late./// A modifier, so the room changing (every step of a resize drag) re-evaluates this padding and not the board
/// view's body, which would rebuild the selected canvas's columns and cards each time.
private struct MateInset: ViewModifier {
    @Environment(AppStore.self) private var store
    var board: UUID
    var room: MateRoomBox
    var layout: CardPanelLayout
    /// False on a hidden canvas: no room, and nothing read.
    var active = true

    private var inset: CGFloat {
        guard active else { return 0 }
        _ = room.landed
        if store.matePanelOpen, store.matePanelIsSlidingIn(board) { return 0 }
        if let room = room.room, room.board == board { return room.width }
        guard store.matePanelOpen else { return 0 }
        return PanelWidth.mate.clamp(store.matePanelWidth(for: board), available: layout.safe.width) + 1
    }

    func body(content: Content) -> some View {
        let inset = inset
        content
            .padding(.trailing, inset)
            .animation(nil, value: inset)
    }
}

struct Banner: View {
    var text: String
    var symbol: String
    var tint: Color
    var actionTitle: String? = nil
    var onAction: (() -> Void)? = nil
    /// When set, the banner shows a close button.
    var onDismiss: (() -> Void)? = nil
    var body: some View {
        HStack(spacing: 8) {
            Label(text, systemImage: symbol)
                .dsFont(.body)
                .foregroundStyle(tint)
                .lineLimit(2)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let actionTitle, let onAction {
                Button(actionTitle, action: onAction)
                    .buttonStyle(ActionButtonStyle(tier: .secondary, tint: tint))
                    .fixedSize()
            }
            if let onDismiss {
                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon, tint: tint))
                .help("Dismiss")
            }
        }
            .padding(.horizontal, 16)
            .padding(.vertical, 7)
            .background(tint.opacity(0.1))
            .transition(.move(edge: .top).combined(with: .opacity))
    }
}

// MARK: Mission filter

/// "Mission: <title> · N cards, M done ✕" while the board shows only one mission's cards; ✕ shows them all again.
/// Its own view, reading only the board's layout, so the next bar doesn't re-evaluate for it.
struct MissionFilterChip: View {
    private enum PopoverTrigger { case cards, done }

    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(ThemeStore.self) private var themes
    var board: Board
    var onSelectCard: ((Card) -> Void)? = nil
    @State private var activePopover: PopoverTrigger?

    var body: some View {
        if !store.matePanelFullView(for: board.id),
           let m = Missions.boardFilter(store.matePanelFilterMissionID(for: board.id), in: board.allMissions) {
            let prog = store.summary(for: board.id).missionProgress[m.id] ?? BoardSummary.MissionProgress(done: 0, total: 0)
            let total = prog.total
            let finished = prog.done
            let cardsFilter: BoardCardRefFilter = (total > 0 && finished == total) ? .done : .open
            HStack(spacing: 4) {
                Image(systemName: "line.3.horizontal.decrease.circle.fill")
                Text("Mission: \(m.title)").fontWeight(.semibold)
                Text("·")
                missionCountButton(
                    "\(total) card\(total == 1 ? "" : "s")",
                    trigger: .cards,
                    initialFilter: cardsFilter,
                    missionID: m.id,
                    help: "Show this mission's cards"
                )
                if finished > 0 {
                    Text(",")
                    missionCountButton(
                        "\(finished) done",
                        trigger: .done,
                        initialFilter: .done,
                        missionID: m.id,
                        help: "Show this mission's done cards"
                    )
                }
                Button {
                    activePopover = nil
                    store.updateMatePanel(for: board.id) { $0.filterMissionID = nil }
                } label: {
                    Image(systemName: "xmark").dsFont(.micro, weight: .bold)
                }
                .buttonStyle(.plain)
                .help("Show every card again")
                .accessibilityLabel("Clear mission filter")
            }
            .dsFont(.meta)
            .foregroundStyle(Theme.green)
            .padding(.horizontal, 7).padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.green.opacity(0.12)))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.green.opacity(0.28), lineWidth: 0.5))
            .help("The board shows only this mission's cards")
            .onChange(of: board.id) { activePopover = nil }
        }
    }

    private func missionCountButton(
        _ text: String,
        trigger: PopoverTrigger,
        initialFilter: BoardCardRefFilter,
        missionID: UUID,
        help: String
    ) -> some View {
        CountRefButton(text: text, help: help, isActive: activePopover == trigger,
                       tint: Theme.green, hoverTint: Theme.green) {
            activePopover = activePopover == trigger ? nil : trigger
        }
        .popover(
            isPresented: Binding(
                get: { activePopover == trigger },
                set: { if !$0, activePopover == trigger { activePopover = nil } }
            ),
            arrowEdge: .bottom
        ) {
            BoardCardRefsPopover(board: board, initialFilter: initialFilter, missionID: missionID, onSelectCard: onSelectCard) {
                activePopover = nil
            }
            .environment(store)
            .environment(agents)
            .environment(themes)
        }
    }
}

// MARK: Column

struct ColumnView: View {
    @Environment(AppStore.self) private var store
    @Environment(\.uiTextScale) private var textScale
    var board: Board
    var column: BoardColumn
    var cardIDs: [UUID]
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
    var onImportT3Session: (UUID) -> Void = { _ in }

    @State private var adding = false
    @State private var newTitle = ""
    /// Non-nil while the column's name is edited: the store to save to (see `CardTitle.editing`).
    @State private var renaming: AppStore?
    @State private var editingColor = false
    @State private var window = ColumnCardWindow()
    @FocusState private var fieldFocused: Bool

    private var isTarget: Bool { drag.isDragging && drag.targetColumn == column.id }

    private func expandWindow(_ update: (inout ColumnCardWindow) -> Void) {
        var t = Transaction(animation: nil)
        t.disablesAnimations = true
        withTransaction(t) { update(&window) }
    }

    var body: some View {
        let _ = Perf.hit("body.ColumnView")
        Group {
            if column.collapsed == true { collapsed } else { expanded }
        }
        .background { if !floating { FrameProbe(registry: drag.frames, role: .column(column.id)) } }
        .onChange(of: addRequest) { _, req in
            if req == column.id { adding = true; addRequest = nil }
        }
        // A hidden canvas can't keep a text field focused.
        .background(CancelWhenInactive { adding = false; newTitle = ""; editingColor = false })
    }

    @Environment(\.canvasActive) private var canvasActive

    /// Changes when a notification lands on, or the bar spotlights, a card of this column, so the scroll runs once.
    private var landingScrollKey: Date? { landingCardID == nil ? nil : store.pointedCard?.at }

    private var landingCardID: UUID? {
        guard canvasActive, !floating, let id = store.pointedCard?.cardID, cardIDs.contains(id) else { return nil }
        return id
    }

    private var expanded: some View {
        let requiredCardID = landingCardID
        let visibleCardIDs = window.visibleIDs(in: cardIDs, including: requiredCardID)
        let hiddenCount = cardIDs.count - visibleCardIDs.count
        return VStack(alignment: .leading, spacing: 0) {
            header
            ScrollViewReader { proxy in
            ScrollView(.vertical) {
                // Plain VStack over a bounded window, never LazyVStack: on macOS 26 a tall LazyVStack
                // hits an AllItemsPhaseMutation / signalPrefetch loop that pins the main thread at 100% CPU.
                VStack(spacing: 0) {
                    let dragID = drag.cardID
                    let targetIndex: Int? = isTarget ? drag.targetIndex : nil
                    let gapBeforeCardID = ColumnCardWindow.gapBeforeCardID(
                        visibleCardIDs: visibleCardIDs,
                        draggedCardID: dragID,
                        targetIndex: targetIndex
                    )
                    let showsTrailingGap = ColumnCardWindow.showsTrailingDropGap(
                        visibleCardIDs: visibleCardIDs,
                        draggedCardID: dragID,
                        targetIndex: targetIndex
                    )
                    // Cards the claw is still coming for keep their place here until it lifts them.
                    let leaving = floating ? [:] : drag.flights.gaps(in: column.id, cardIDs: cardIDs)
                    ForEach(visibleCardIDs, id: \.self) { cardID in
                        if cardID == gapBeforeCardID {
                            DropGap(height: drag.cardSize.height, color: Theme.accent).padding(.bottom, BoardDragController.spacing)
                        }
                        if let height = leaving[cardID] { Color.clear.frame(height: height).transition(.identity) }
                        CardRowView(cardID: cardID, board: board, drag: drag, floating: floating,
                                   visibleCards: visibleCards)
                    }
                    if showsTrailingGap {
                        DropGap(height: drag.cardSize.height, color: Theme.accent).padding(.bottom, BoardDragController.spacing)
                    }
                    if hiddenCount == 0, let height = leaving[nil] { Color.clear.frame(height: height).transition(.identity) }
                    if !floating && hiddenCount > 0 {
                        ColumnShowMoreRow(
                            nextBatch: window.nextBatchCount(in: cardIDs, including: requiredCardID),
                            hiddenCount: hiddenCount,
                            onShowMore: { expandWindow { $0.showMore(in: cardIDs, including: requiredCardID) } },
                            onShowAll: { expandWindow { $0.showAll(in: cardIDs) } }
                        )
                    }
                    if cardIDs.isEmpty && !isTarget && leaving.isEmpty {
                        emptyHint
                    }
                    addCard
                }
                // A hovered card lifts and its border and shadow grow; without room above, the scroll view clipped
                // the top card's top edge.
                .padding(EdgeInsets(top: 4, leading: 8, bottom: 10, trailing: 8))
                .animation(Theme.springy, value: visibleCardIDs)
            }
            .scrollIndicators(.never)
            // A clicked notification's card, when it's in this column: expand the window if needed, then scroll it into view.
            .task(id: landingScrollKey) {
                guard let id = landingCardID else { return }
                expandWindow { _ = $0.reveal(id, in: cardIDs) }
                try? await Task.sleep(for: LandingScroll.settle)
                guard !Task.isCancelled else { return }
                withAnimation(Theme.snappy) { proxy.scrollTo(id) }
            }
            }
        }
        .background {
            if !floating && hiddenCount > 0 {
                SelectedCardWindowRevealer(cardIDs: cardIDs) { id in
                    expandWindow { _ = $0.reveal(id, in: cardIDs) }
                }
            }
        }
        .frame(width: 292 * textScale)  // Wider with ⌘+ so cards keep their shape
        .frame(maxHeight: .infinity, alignment: .top)
        .background(ColumnBackground(column: column))
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg)
            .strokeBorder(isTarget ? Theme.focusRing : Theme.hairline, lineWidth: isTarget ? 1.25 : 1))
        .animation(Theme.snappy, value: isTarget)
    }

    private var header: some View {
        HStack(spacing: 7) {
            Button { editingColor.toggle() } label: {
                HeaderBlock(column: column, flights: drag.flights)
                    .padding(2)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(-2)
            .help("Change column color")
            .accessibilityLabel("Change \(column.name) color")
            .popover(isPresented: $editingColor, arrowEdge: .bottom) {
                ColumnColorPopover(column: column) { hex in
                    store.setColumnColor(column.id, boardID: board.id, hex: hex)
                }
            }
            if let target = renaming {
                InlineNameField(placeholder: "Column name", name: column.name) { name in
                    renaming = nil
                    if let name { target.renameColumn(column.id, boardID: board.id, to: name) }
                }
                .dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
                .padding(.vertical, -3)  // Same header height as the plain name.
            } else {
                Text(column.name).dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
            }
            Text("\(cardIDs.count)").dsFont(.mono).foregroundStyle(Theme.textFaint)
                .contentTransition(.numericText())
                .animation(Theme.snappy, value: cardIDs.count)
            Spacer()
            // A Linear board's columns are the team's workflow states: their names come from Linear.
            if !board.isLinear, renaming == nil {
                HoverPencil(help: "Rename column") { renaming = store }
            }
            let isRexBoard = RuntimeRegistry.interactiveRuntime(for: board) == .rex
            let showMixedImport = isRexBoard && T3Client.isInstalled && !board.hasAgentWorkspace
            HeaderIconButton(symbol: "plus",
                             help: isRexBoard ? "New or imported Rex session, card, or Linear import"
                                              : "New or imported T3 session, card, or Linear import") {
                var choices = [
                    MenuChoice(title: isRexBoard ? "New Rex Session…" : "New T3 Session…") { onNewSession(column.id) },
                    MenuChoice(title: isRexBoard ? "Import Rex Session…" : "Import T3 Session…") { onImportSession(column.id) },
                ]
                if showMixedImport {
                    choices.append(MenuChoice(title: "Import T3 Session…") { onImportT3Session(column.id) })
                }
                choices.append(contentsOf: [
                    MenuChoice(title: "New Card") { adding = true },
                    MenuChoice(title: "Import from Linear…") { onImport(column.id) },
                ])
                MenuChoice.popUp(choices)
            }
            HeaderIconButton(symbol: "arrow.right.and.line.vertical.and.arrow.left", help: "Collapse column") { setCollapsed(true) }
        }
        .padding(.horizontal, 12)
        .padding(.top, 13)
        .padding(.bottom, 6)   // The other 4 pt are inside the scroll view, room for a hovered card's lift.
        .modifier(HoverScope())
        .pointerStyle(drag.isDraggingColumn ? .grabActive : .grabIdle)
        .gesture(columnDrag)
        .contextMenu { columnMenu }
    }

    /// Dragging the header (or the collapsed strip) reorders columns.
    private var columnDrag: some Gesture {
        DragGesture(minimumDistance: 4, coordinateSpace: .named(BoardDragController.space))
            .onChanged { value in
                guard renaming == nil else { return }  // Dragging inside the name field selects text.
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
        Button("Change Color…", systemImage: "paintpalette") { editingColor = true }
        Divider()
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
            HeaderBlock(column: column, flights: drag.flights)
                .popover(isPresented: $editingColor, arrowEdge: .trailing) {
                    ColumnColorPopover(column: column) { hex in
                        store.setColumnColor(column.id, boardID: board.id, hex: hex)
                    }
                }
            Text("\(cardIDs.count)").dsFont(.mono, weight: .semibold).foregroundStyle(Theme.textDim)
            Text(column.name)
                .dsFont(.body, weight: .semibold)
                .foregroundStyle(Theme.text)
                .fixedSize()
                .frame(width: 18, height: 140, alignment: .center)
                .rotationEffect(.degrees(90))
            Spacer()
        }
        .padding(.top, 12)
        .frame(width: 42)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(ColumnBackground(column: column))
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg)
            .strokeBorder(isTarget ? Theme.focusRing : Theme.hairline, lineWidth: isTarget ? 1.4 : 1))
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

    private var emptyHint: some View {
        Text("No cards")
            .dsFont(.meta)
            .foregroundStyle(Theme.textFaint)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 18)
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, style: StrokeStyle(lineWidth: 1, dash: [4, 4])))
            .padding(.bottom, BoardDragController.spacing)
    }

    @ViewBuilder
    private var addCard: some View {
        if adding {
            TextField("Card title", text: $newTitle, axis: .vertical)
                .textFieldStyle(.plain)
                .dsFont(.body)
                .lineLimit(1...4)
                .padding(10)
                .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.focusRing, lineWidth: 1))
                .focused($fieldFocused)
                .onAppear { fieldFocused = true }
                .onSubmit {
                    if PRCardTitle.isPRLink(newTitle) {
                        // A pasted PR link is titled with the PR's name; gh is asked off the main thread.
                        let link = newTitle
                        newTitle = ""
                        Task {
                            let title = await PRCardTitle.title(forLink: link) ?? link
                            withAnimation(Theme.springy) { _ = store.addCard(title: title, boardID: board.id, columnID: column.id) }
                        }
                    } else {
                        withAnimation(Theme.springy) {
                            if store.addCard(title: newTitle, boardID: board.id, columnID: column.id) != nil { newTitle = "" }
                        }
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

/// Isolated observer mounted only when a column hides cards past its window, so selecting a hidden card
/// (for example from a popover or the next bar) expands the window to mount its row and open its popover
/// without making normal columns depend on `store.selectedCardID`.
private struct SelectedCardWindowRevealer: View {
    @Environment(AppStore.self) private var store
    @Environment(\.canvasActive) private var canvasActive
    var cardIDs: [UUID]
    var onReveal: (UUID) -> Void

    var body: some View {
        Color.clear
            .onChange(of: store.selectedCardID, initial: true) { _, id in
                guard canvasActive, let id, cardIDs.contains(id) else { return }
                onReveal(id)
            }
    }
}

private struct ColumnShowMoreRow: View {
    var nextBatch: Int
    var hiddenCount: Int
    var onShowMore: () -> Void
    var onShowAll: () -> Void
    @State private var hoveringMore = false
    @State private var hoveringAll = false

    var body: some View {
        HStack(spacing: 4) {
            Button(action: onShowMore) {
                HStack(spacing: 5) {
                    Image(systemName: "chevron.down").dsFont(.micro, weight: .semibold)
                    Text("Show \(nextBatch) more")
                        .dsFont(.meta)
                    if hiddenCount > nextBatch {
                        Text("(\(hiddenCount) hidden)")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textFaint)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(hoveringMore ? Theme.text : Theme.textDim)
            .background(Theme.ink.opacity(hoveringMore ? 0.06 : 0.03), in: RoundedRectangle(cornerRadius: DS.Radius.md))
            .onHover { hoveringMore = $0 }
            .animation(Theme.snappy, value: hoveringMore)

            if hiddenCount > nextBatch {
                Button("Show all", action: onShowAll)
                    .buttonStyle(.plain)
                    .dsFont(.meta)
                    .foregroundStyle(hoveringAll ? Theme.text : Theme.textDim)
                    .padding(.horizontal, 9)
                    .padding(.vertical, 7)
                    .background(Theme.ink.opacity(hoveringAll ? 0.06 : 0.03), in: RoundedRectangle(cornerRadius: DS.Radius.md))
                    .contentShape(Rectangle())
                    .onHover { hoveringAll = $0 }
                    .animation(Theme.snappy, value: hoveringAll)
            }
        }
        .padding(.bottom, BoardDragController.spacing)
    }
}

/// One card in a column. Reads only its own card from the store, so a card's agent changing re-evaluates this
/// row (and its equatable CardView) and not the column or its siblings.
struct CardRowView: View {
    @Environment(AppStore.self) private var store
    var cardID: UUID
    var board: Board
    var drag: BoardDragController
    var floating: Bool
    var visibleCards: (UUID) -> [Card]

    /// When a clicked notification (or the "needs you" bar) pointed at this card (only for the first few seconds).
    private var arrival: Date? {
        guard !floating, let pointed = store.pointedCard, pointed.cardID == cardID,
              pointed.at.timeIntervalSinceNow > -ArrivalRing.lifetime else { return nil }
        return pointed.at
    }

    var body: some View {
        let _ = Perf.hit("body.CardRowView")
        if let card = store.card(cardID) {
            let isDragged = drag.cardID == cardID
            let isCarried = !isDragged && drag.flights.carries(cardID)
            CardView(card: card, board: board, isSelected: store.selectedCardID == cardID,
                     relations: store.relations(for: cardID, boardID: board.id))
                .equatable()
                .background { if !floating { FrameProbe(registry: drag.frames, role: .card(cardID)) } }
                .opacity(isDragged || isCarried ? 0 : 1)
                .overlay { if isCarried { LandingOutline(color: Theme.accent) } }
                .overlay { if let at = arrival { ArrivalRing(at: at) } }
                .frame(height: isDragged ? 0 : nil, alignment: .top)
                .padding(.bottom, isDragged ? 0 : BoardDragController.spacing)
                .transition(.asymmetric(insertion: .scale(scale: 0.94).combined(with: .opacity),
                                        removal: .scale(scale: 0.94).combined(with: .opacity)))
                .modifier(MateMentionHint(active: !floating && store.matePanelIsOpen(for: board.id)))
                .onTapGesture {
                    guard store.editingTitleCardID != cardID else { return }
                    // ⌘-click with the captain panel open: mention the card in the chat instead of opening it.
                    if store.matePanelOpen, NSEvent.modifierFlags.contains(.command) {
                        Navigator.mention(cardID, boardID: board.id, store: store)
                    } else {
                        store.selectedCardID = cardID
                    }
                }
                // The card's details open as a popover on the card itself; Esc or a click elsewhere closes it.
                .popover(isPresented: floating ? .constant(false) : Binding(
                    get: { store.selectedCardID == cardID },
                    set: { if !$0, store.selectedCardID == cardID { store.selectedCardID = nil } }),
                         arrowEdge: .trailing) {
                    CardDetailView(cardID: cardID)
                }
                .gesture(
                    DragGesture(minimumDistance: 4, coordinateSpace: .named(BoardDragController.space))
                        .onChanged { value in
                            // Dragging inside the title field selects text.
                            guard store.editingTitleCardID != cardID else { return }
                            if !drag.isDragging, let card = store.card(cardID) {
                                let sourceIndex = visibleCards(card.columnID).firstIndex(where: { $0.id == card.id }) ?? 0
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
    }
}

/// The lifted column that follows the pointer during a column drag. Its own view, so pointer moves
/// re-render only this and not the board.
struct FloatingColumn: View {
    var board: Board
    var column: BoardColumn
    var cardIDs: [UUID]
    var drag: BoardDragController
    var visibleCards: (UUID) -> [Card]

    var body: some View {
        ColumnView(board: board, column: column, cardIDs: cardIDs, drag: drag, visibleCards: visibleCards,
                   shownColumnIDs: [], addRequest: .constant(nil), floating: true)
            .frame(width: drag.columnStart.width, height: drag.columnStart.height)
            .scaleEffect(drag.columnSettling ? 1 : 1.025)
            .shadow(color: .black.opacity(Theme.shadowOpacity(drag.columnSettling ? 0.25 : 0.55)),
                    radius: drag.columnSettling ? 3 : 22, y: drag.columnSettling ? 1 : 14)
            .offset(x: drag.columnX, y: drag.columnStart.minY)
            .allowsHitTesting(false)
    }
}

struct HeaderIconButton: View {
    var symbol: String
    var help: String
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
        }
        .buttonStyle(ActionButtonStyle(tier: .icon))
        .pointerStyle(.default)  // Over a draggable header, buttons keep the arrow.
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
                    Image(systemName: "plus").dsFont(.meta, weight: .semibold)
                    Text("Add card").dsFont(.body)
                    Spacer()
                }
                .padding(.leading, 10)
                .padding(.vertical, 7)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(hovering && !hoveringImport ? Theme.text : Theme.textFaint)
            if let onImport {
                Button(action: onImport) {
                    Image(systemName: "square.and.arrow.down")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .opacity(hovering ? 1 : 0.65)
                .onHover { hoveringImport = $0 }
                .help("Import from Linear…")
                .padding(.trailing, 4)
            }
        }
        .background(Theme.ink.opacity(hovering ? 0.05 : 0), in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .onHover { hovering = $0 }
        .animation(Theme.snappy, value: hovering)
        .animation(Theme.snappy, value: hoveringImport)
    }
}

// MARK: Card

struct CardView: View, Equatable {
    @Environment(AgentMonitor.self) private var agents
    /// Only written (Answer opens the card's popover), so it adds no dependency to the body.
    @Environment(AppStore.self) private var store
    var card: Card
    var board: Board
    var floating = false
    var isSelected = false
    /// This card's parent and subtasks, from the board's `BoardSummary.relations`; nil for a card with neither.
    var relations: CardRelations?

    /// With `.equatable()`: a parent re-evaluating with the same card doesn't re-run the body. Of the board only what
    /// a card renders counts (its columns, T3 project and whether it's a Linear board), so sync stamps and
    /// the like don't redraw every card.
    nonisolated static func == (a: CardView, b: CardView) -> Bool {
        a.card == b.card && a.floating == b.floating && a.isSelected == b.isSelected && a.relations == b.relations
            && a.board.id == b.board.id && a.board.columns == b.board.columns && a.board.t3 == b.board.t3
            && a.board.rex == b.board.rex && a.board.isLinear == b.board.isLinear
    }

    private var starting: Bool { agents.startingCardIDs.contains(card.id) }
    private var role: ColumnRole? { board.columns.first { $0.id == card.columnID }?.role }
    private var isDone: Bool { role == .done || role == .canceled }
    /// The agent finished and handed the work back: shown like needs-input.
    private var yourTurn: Bool { board.awaitsUser(card) }
    /// The agent's run failed (not settled, not in Done/Canceled): shown in red until it's retried in T3.
    private var failed: Bool { board.hasFailedAgent(card) }
    private var hasProject: Bool { AppStore.effectiveWorkspaceRoot(card, board) != nil }
    private var canStart: Bool { card.agent == nil && hasProject && !isDone && !starting }
    private var showsActionFooter: Bool { !starting && (card.agent != nil || canStart) }
    private var includeDueInHeader: Bool { !canStart }
    private var hasMetaHeader: Bool {
        CardHeaderMeta.hasHeader(card, board: board, autoMove: autoMove, includeDueInHeader: includeDueInHeader)
    }

    var body: some View {
        let _ = Perf.hit("body.CardView")
        let column = board.columns.first { $0.id == card.columnID }
        let done = column?.role == .done || column?.role == .canceled
        let need = NeedsYou.of(card, on: board)
        let isStarting = starting
        let isWorking = isStarting || (need == nil && card.agent?.status.isActive == true)
        let specialBorder = need.map { ($0.failed ? Theme.red : Theme.amber).opacity(0.8) }
        let canStartCard = card.agent == nil && hasProject && !done && !isStarting
        let hasActiveFooter = !isStarting && card.agent != nil && (isWorking || need != nil || card.agent?.hasOpenPR == true)
        let dueInHeader = !canStartCard
        let showMetaHeader = CardHeaderMeta.hasHeader(card, board: board, autoMove: autoMove, includeDueInHeader: dueInHeader)
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 6) {
                CardTitleSection(card: card, board: board, isDone: done, hasHeader: showMetaHeader) {
                    metaHeader(isDone: done, includeDueInHeader: dueInHeader)
                }
                if let relations { HStack(spacing: 5) { SubtaskChips(relations: relations) } }
                bodyStatus(isStarting: isStarting, need: need, columnName: column?.name)
                if !hasActiveFooter {
                    if let a = card.agent, !isStarting {
                        quietAgentRow(a)
                    } else if canStartCard {
                        backlogInlineRow(isDone: done)
                    }
                }
            }
            .padding(.horizontal, 11)
            .padding(.top, 9)
            .padding(.bottom, hasActiveFooter ? 8 : 9)

            if hasActiveFooter, let a = card.agent {
                Rectangle()
                    .fill(Theme.hairline)
                    .frame(height: 1)
                actionFooter(a)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        // Hover state lives in the chrome, so pointer moves restyle only the card's frame: the content
        // above isn't re-evaluated, and the shadow is on the plain background shape, not on the content.
        .modifier(CardChrome(floating: floating, isSelected: isSelected, special: specialBorder, working: isWorking,
                             statusTint: column.map(Theme.accent(for:))))
        .contentShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
        // Animate only what the card shows changing, not every polled field (last message, visit times…): an
        // animated transaction re-lays out the whole canvas every frame for its duration.
        .animation(.smooth(duration: 0.35), value: card.agent.map(AgentLook.init))
        .animation(.smooth(duration: 0.35), value: isStarting)
        .contextMenu { CardMenu(card: card, board: board) }
    }

    /// Zone 1: Linear-style metadata row above the title so `CardTitle` always gets full width.
    private func metaHeader(isDone: Bool, includeDueInHeader: Bool) -> some View {
        let secondary = CardHeaderMeta.secondaryText(card)
        return HStack(alignment: .center, spacing: 5) {
            if let l = card.linearIssue {
                CardLinearIDLink(issue: l)
                    .layoutPriority(2)
            }
            if card.priority != .none {
                Image(systemName: card.priority.symbol)
                    .dsFont(.micro, weight: .semibold)
                    .foregroundStyle(priorityColor)
                    .help("Priority: \(card.priority.label)")
                    .fixedSize()
            }
            if includeDueInHeader, let due = card.dueDate {
                let overdue = !isDone && DueFormat.isOverdue(due)
                Text("Due " + DueFormat.text(due))
                    .dsFont(.mono, weight: overdue ? .semibold : .medium)
                    .foregroundStyle(overdue ? Theme.redText : Theme.textFaint)
                    .lineLimit(1)
                    .fixedSize()
                    .layoutPriority(1)
            }
            if !secondary.isEmpty {
                Text(secondary)
                    .dsFont(.micro, weight: .medium)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            Spacer(minLength: 4)
            HStack(spacing: 5) {
                if card.isHandsOff {
                    Image(systemName: "hand.raised.fill")
                        .uiFont(size: 9.5)
                        .foregroundStyle(Theme.textDim)
                        .help("Hands-off: you handle this card; the captain leaves it alone")
                }
                if card.agent != nil && !card.movesWithAgent && autoMove {
                    Image(systemName: "pin.fill")
                        .uiFont(size: 9.5)
                        .foregroundStyle(Theme.textFaint)
                        .help(card.autoMoveOffByMove == true
                              ? "Auto-move off: this card was reopened out of Done, so it goes back to Done only by hand"
                              : "Auto-move off: this card stays where you put it")
                }
                if let col = AppStore.pinnedLinearColumn(card, board) {
                    Chip(text: col.name, tint: Theme.textFaint, symbol: "pin")
                        .help("Auto-move is off, so Clawban kept this card here. Linear has it in \(col.name). "
                              + "Move the card to set Linear, or turn auto-move back on to follow Linear.")
                }
                if card.isLocalOnly && board.isLinear {
                    Image(systemName: "icloud.slash")
                        .uiFont(size: 10)
                        .foregroundStyle(Theme.textFaint)
                        .help("Not synced to Linear")
                } else if card.dirty && board.isLinear {
                    Image(systemName: "icloud.and.arrow.up")
                        .uiFont(size: 10)
                        .foregroundStyle(Theme.textFaint)
                        .help("Not yet in Linear")
                }
                if let l = card.linearIssue {
                    if let a = l.assignee {
                        AssigneeAvatar(assignee: a, size: 16)
                            .help(a.isYou ? "Assigned to you in Linear" : "Assigned to \(a.name) in Linear")
                    } else {
                        Image(systemName: "person.crop.circle.dashed")
                            .font(.system(size: 13))
                            .foregroundStyle(Theme.textFaint)
                            .help("Unassigned in Linear")
                    }
                }
            }
            .fixedSize()
            .layoutPriority(2)
        }
        .frame(minHeight: 16)
    }

    private var priorityColor: Color {
        switch card.priority {
        case .urgent: Theme.red
        case .high: Theme.amber
        case .medium, .low, .none: Theme.textFaint
        }
    }

    /// Zone 2 status: only what the agent is doing or asking. PR controls live in Zone 3 (`actionFooter`).
    @ViewBuilder
    private func bodyStatus(isStarting: Bool, need: NeedsYou?, columnName: String?) -> some View {
        if isStarting {
            HStack(spacing: 6) {
                AgentClaw(color: Theme.working)
                Text((card.effectiveRuntime ?? board.effectiveRuntime) == .rex
                     ? "Starting agent in Rex…" : "Starting agent in T3…")
            }
            .uiFont(size: 12)
            .foregroundStyle(Theme.working)
        } else if let a = card.agent {
            if let loop = a.loopState, loop.showsBadge {
                let tint = loop.isPaused ? Theme.redText : Theme.amberText
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 4) {
                        Image(systemName: loop.kind.symbol)
                            .dsFont(.micro, weight: .semibold)
                        Text(loop.badgeLabel)
                            .dsFont(.micro, weight: .semibold)
                            .lineLimit(1)
                    }
                    .foregroundStyle(tint)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(tint.opacity(0.13), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(tint.opacity(0.32), lineWidth: 0.75))
                    .help(loop.helpText)
                    if let summary = loop.summary, !summary.isEmpty {
                        Text(summary)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .lineLimit(2)
                    }
                }
            }
            if let need, need.headline != a.loopState?.badgeLabel {
                VStack(alignment: .leading, spacing: 2) {
                    Text(need.headline)
                        .dsFont(.meta, weight: .semibold)
                        .foregroundStyle(need.failed ? Theme.redText : Theme.text)
                    if let detail = need.detail {
                        Text(detail)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .lineLimit(2)
                    }
                }
                .help(need.failed
                      ? (a.failure ?? T3Failures.genericMessage) + "\n\n" + T3Failures.suggestedFix(a.failure, branch: a.branch)
                      : yourTurn ? YourTurn.help : need.detail ?? need.headline)
            } else if need == nil, let hold = AgentHold.reason(a, column: columnName,
                                                  nextColumn: AgentHold.nextColumn(a, board: board, autoMove: autoMove && card.movesWithAgent)) {
                AgentHoldLine(reason: hold, startedAt: a.startedAt)
                    .dsFont(.meta)
            } else if need == nil, a.status.isFinishedBadly {
                Text(a.status == .missing
                     ? (a.effectiveRuntime == .rex ? "Pane missing in Rex" : "Thread missing in T3")
                     : "Agent stopped (\(a.status.rawValue))")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
            } else if need == nil, board.mateHasIt(card) {
                Text("Agent finished, the captain has it")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .help(YourTurn.withMateHelp)
            } else if need == nil, a.loopState?.showsBadge != true, a.pullRequests.isEmpty {
                Text("Agent finished\(a.updatedAt.map { " " + $0.formatted(.relative(presentation: .named)) } ?? "")")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
            }
        }
    }

    /// Zone 3 for active, blocked, or open-PR cards: hairline amber secondary CTA (`NextBar` owns the single filled primary CTA)
    /// or PR control on the left, quiet agent icons pinned on the right.
    private func actionFooter(_ a: CardAgent) -> some View {
        let isRex = a.effectiveRuntime == .rex
        let hasAnswerButton = isRex ? a.needsInput : (a.waitingRequest != nil)
        return HStack(spacing: 6) {
            if isRex && a.needsInput {
                Button("Answer") {
                    let store = store
                    Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.amberText))
                .help("Open this waiting agent in Rex")
                .fixedSize()
                if !a.pullRequests.isEmpty {
                    CardPRLine(card: card, style: .compact)
                }
            } else if !isRex && a.waitingRequest != nil {
                // Opens the card's popover, which holds the request's form.
                Button("Answer") { store.selectedCardID = card.id }
                    .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.amberText))
                    .help(Self.answerHelp(a.waitingKind))
                    .fixedSize()
                if !a.pullRequests.isEmpty {
                    CardPRLine(card: card, style: .compact)
                }
            } else if !a.pullRequests.isEmpty {
                CardPRLine(card: card, style: .footer)
            }
            Spacer(minLength: 4)
            HStack(spacing: 2) {
                if a.canChat { AgentChatIconButton(cardID: card.id) }
                AgentOpenIconButton(runtime: a.effectiveRuntime,
                                    help: failed && !hasAnswerButton
                                        ? (isRex ? "Open in Rex to see the error" : "Open in T3 to see the error and Retry") : nil) {
                    let store = store
                    Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                }
            }
            .fixedSize()
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 6)
    }

    /// Quiet inline bottom row for idle/settled/done agent cards (no heavy separator band).
    private func quietAgentRow(_ a: CardAgent) -> some View {
        HStack(spacing: 6) {
            if !a.pullRequests.isEmpty {
                CardPRLine(card: card, style: .footer)
            }
            Spacer(minLength: 4)
            HStack(spacing: 2) {
                if a.canChat { AgentChatIconButton(cardID: card.id) }
                AgentOpenIconButton(runtime: a.effectiveRuntime) {
                    let store = store
                    Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                }
            }
            .fixedSize()
        }
        .padding(.top, 2)
    }

    /// Inline bottom metadata line for startable backlog cards: always-visible, keyboard-accessible `Start` without a heavy divider band.
    private func backlogInlineRow(isDone: Bool) -> some View {
        let isRex = (card.effectiveRuntime ?? board.effectiveRuntime) == .rex
        return HStack(spacing: 6) {
            if let due = card.dueDate {
                let overdue = !isDone && DueFormat.isOverdue(due)
                Text("Due " + DueFormat.text(due))
                    .dsFont(.mono, weight: overdue ? .semibold : .medium)
                    .foregroundStyle(overdue ? Theme.redText : Theme.textFaint)
                    .lineLimit(1)
            }
            Spacer(minLength: 4)
            Button("Start") { Task { await agents.startAgent(cardID: card.id) } }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .help(isRex ? "Start an agent on this card in Rex" : "Start an agent on this card in T3 Code")
                .fixedSize()
        }
        .padding(.top, 2)
    }

    private var autoMove: Bool { CardDetailView.boardAllowsAutoMove(card: card, board: board) }

    static func answerHelp(_ kind: T3RequestKind?) -> String {
        switch kind {
        case .approval: return "Approve or decline what the agent wants to run"
        case .secret: return "Give the agent the secret it asked for"
        case .link: return "See what the agent asked"
        case .question, nil: return "Answer the agent's question"
        }
    }
}

/// Pure formatting rules for the Linear-style card header row.
enum CardHeaderMeta {
    /// Up to 2 labels plus `settled` when the card's agent is settled.
    static func secondaryText(_ card: Card) -> String {
        var parts = Array(card.labels.prefix(2))
        if card.agent?.isSettled == true { parts.append("settled") }
        return parts.joined(separator: " · ")
    }

    static func hasHeader(_ card: Card, board: Board, autoMove: Bool, includeDueInHeader: Bool) -> Bool {
        card.linearIssue != nil
            || card.priority != .none
            || (includeDueInHeader && card.dueDate != nil)
            || !secondaryText(card).isEmpty
            || card.isHandsOff
            || (card.agent != nil && !card.movesWithAgent && autoMove)
            || AppStore.pinnedLinearColumn(card, board) != nil
            || (board.isLinear && (card.isLocalOnly || card.dirty))
    }
}

/// Clickable Linear identifier in a card's top metadata row (e.g. `ENG-412`).
private struct CardLinearIDLink: View {
    var issue: CardLinear
    @State private var hovering = false

    var body: some View {
        if URL(string: issue.url) != nil {
            Button { LinearOpener.open(url: issue.url, identifier: issue.identifier) } label: {
                Text(verbatim: issue.identifier)
                    .dsFont(.mono)
                    .underline(hovering)
                    .foregroundStyle(hovering ? Theme.text : Theme.textFaint)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .pointerStyle(.link)
            .onHover { hovering = $0 }
            .help(LinearOpener.currentTarget == .donzo && LinearOpener.donzoInstalled
                  ? "Open \(issue.identifier) in Donzo" : "Open \(issue.identifier) in Linear")
        } else {
            Text(verbatim: issue.identifier)
                .dsFont(.mono)
                .foregroundStyle(Theme.textFaint)
        }
    }
}

/// Compact summary for a card's single-line PR control in the action footer.
enum CardPRFooterLabel {
    static func text(_ prs: [(PullRequestRef, PRDetails?)], compact: Bool = false) -> String {
        guard !prs.isEmpty else { return "" }
        if compact {
            return prs.count == 1 ? PRLogic.numberLabel(prs[0].0.number) : "\(prs.count) PRs"
        }
        let reviewable = PRLogic.reviewable(prs)
        if prs.count == 1 {
            let (ref, details) = prs[0]
            let num = PRLogic.numberLabel(ref.number)
            let state = PRLogic.state(ref, details)
            switch state {
            case .merged: return "Merged · \(num)"
            case .closed: return "Closed · \(num)"
            case .draft: return "Draft \(num)"
            case .open, .unknown:
                let suffix = singleSignal(ref: ref, details: details)
                return suffix.map { "Review \(num) · \($0)" } ?? "Review \(num)"
            }
        }
        guard !reviewable.isEmpty else {
            return PRLogic.cardLine(prs)
        }
        let base = reviewable.count == 1
            ? "Review \(PRLogic.numberLabel(reviewable[0].number))"
            : "Review \(reviewable.count) PRs"
        let failing = prs.filter { PRLogic.isFailing($0.0, $0.1) }.count
        if failing > 0 { return "\(base) · \(failing) failing" }
        let merged = prs.filter { PRLogic.state($0.0, $0.1) == .merged }.count
        if merged > 0 { return "\(base) · \(merged) merged" }
        return base
    }

    private static func singleSignal(ref: PullRequestRef, details: PRDetails?) -> String? {
        if PRLogic.isFailing(ref, details) { return "failing" }
        guard let details else { return nil }
        if details.review == .changesRequested { return "changes" }
        if details.inMergeQueue { return details.queuePosition.map { "queue #\($0)" } ?? "queued" }
        if details.review == .approved { return "approved" }
        if details.autoMerge { return "auto-merge" }
        return nil
    }
}

/// The gray summary line for a card's metadata (kept for callers and tests).
enum CardDetails {
    static func text(_ card: Card) -> String {
        var parts: [String] = []
        if let id = card.linearIssue?.identifier { parts.append(id) }
        if card.priority != .none { parts.append(card.priority.label) }
        if let due = card.dueDate { parts.append("Due " + DueFormat.text(due)) }
        parts += card.labels.prefix(2)
        if card.agent?.isSettled == true { parts.append("settled") }
        return parts.joined(separator: " · ")
    }
}

/// A card's frame: background, border and the hover lift. Owns the hover state so that moving the pointer
/// across a board re-renders this thin layer only.
private struct CardChrome: ViewModifier {
    var floating: Bool
    var isSelected: Bool
    var special: Color?
    var working: Bool
    /// The card's column color, used only when Settings → "Color by status" is on.
    var statusTint: Color?
    @AppStorage(Theme.statusColorsKey) private var statusColors = false
    @AppStorage(Theme.loudWorkingKey) private var loudWorking = false
    @State private var hovering = false
    @Environment(\.clawGrip) private var grip

    func body(content: Content) -> some View {
        let lift = hovering && !floating
        let tint = statusColors ? statusTint : nil
        // Opt-in: a light runs around the card's border while an agent works. Not while the claw holds it (the outline is dented).
        let orbit = working && loudWorking && special == nil && !isSelected && grip == nil
        let border = special ?? (isSelected ? Theme.focusRing
                                 : working ? Theme.working.opacity(hovering ? 0.55 : 0.35)
                                 : tint.map { $0.opacity(hovering ? 0.65 : 0.4) }
                                 ?? (hovering ? Theme.hairlineStrong : Theme.cardBorder))
        let lineWidth = special != nil || isSelected ? 1.5 : 1
        content
            .environment(\.rowHovered, lift)
            .background {
                if let grip {
                    DentedCardShape(grip: grip).fill(lift ? Theme.cardHover : Theme.card)
                        .shadow(color: .black.opacity(Theme.shadowOpacity(hovering ? 0.32 : 0.16)), radius: hovering ? 7 : 2.5, y: hovering ? 3 : 1)
                    if let tint, !working {
                        DentedCardShape(grip: grip)
                            .fill(LinearGradient(colors: [tint.opacity(0.17), tint.opacity(0.04)], startPoint: .top, endPoint: .bottom))
                    }
                    if working {
                        DentedCardShape(grip: grip)
                            .fill(Theme.working.opacity(0.06))
                    }
                    DentShade(grip: grip)
                } else {
                    RoundedRectangle(cornerRadius: DS.Radius.lg).fill(lift ? Theme.cardHover : Theme.card)
                        .shadow(color: .black.opacity(Theme.shadowOpacity(hovering ? 0.32 : 0.16)), radius: hovering ? 7 : 2.5, y: hovering ? 3 : 1)
                    if let tint, !working {
                        RoundedRectangle(cornerRadius: DS.Radius.lg)
                            .fill(LinearGradient(colors: [tint.opacity(0.17), tint.opacity(0.04)], startPoint: .top, endPoint: .bottom))
                    }
                    if working {
                        RoundedRectangle(cornerRadius: DS.Radius.lg)
                            .fill(Theme.working.opacity(0.06))
                    }
                }
            }
            .overlay {
                if orbit {
                    // A comet circling the border. It runs as a Core Animation layer, so it costs no main-thread frames.
                    RunningBorder(color: Theme.working)
                } else if let grip {
                    // Twice the width, clipped to the outline: a border that stays inside and follows the dents.
                    DentedCardShape(grip: grip).stroke(border, lineWidth: lineWidth * 2).clipShape(DentedCardShape(grip: grip))
                } else {
                    RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(border, lineWidth: lineWidth)
                }
            }
            .offset(y: lift ? -1 : 0)
            // One shape for hover hit-testing: without it every pointer move tested each text run and chip.
            .contentShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
            .onHover { hovering = $0 }
            .animation(Theme.snappy, value: hovering)
    }
}

/// Isolated "⋯" board menu so `linear.isSyncing` doesn't re-evaluate `BoardView.body` or its active `BoardCanvas`.
private struct BoardOptionsMenu: View {
    @Environment(LinearSync.self) private var linear
    @Environment(AppStore.self) private var store
    var board: Board
    var showDoneBinding: Binding<Bool>
    var linearURL: URL?
    var onResync: () -> Void
    var onLinkCanvas: () -> Void
    var onEditBoard: () -> Void

    var body: some View {
        Menu {
            Toggle(isOn: showDoneBinding.animation(Theme.springy)) { Text("Show Done Column") }
            Divider()
            if board.isLinear {
                Button { Task { await linear.sync(boardID: board.id) } } label: {
                    Label(linear.isSyncing ? "Syncing with Linear…" : "Sync with Linear", systemImage: "arrow.triangle.2.circlepath")
                }
                .disabled(!linear.isConfigured || linear.isSyncing)
            }
            if let url = linearURL {
                Button { LinearOpener.open(url: url.absoluteString) } label: {
                    Label("Open in Linear", systemImage: "arrow.up.right.square")
                }
            }
            if board.dueToday != nil {
                Button(action: onResync) { Label("Check Linear for Missing Tickets…", systemImage: "arrow.triangle.2.circlepath") }
            }
            BoardCanvasMenu(board: board, link: onLinkCanvas)
            Divider()
            Button { store.setReviewBoard(board.id, enabled: !board.isReviewBoard) } label: {
                Label(board.isReviewBoard ? "Stop Reviewing PRs on This Board" : "Use as a PR Review Board", systemImage: "arrow.triangle.pull")
            }
            Button(action: onEditBoard) { Label("Board Settings…", systemImage: "slider.horizontal.3") }
        } label: {
            Label("Board Options", systemImage: "ellipsis")
        }
        .menuIndicator(.hidden)
        .help("Board options: Done column, Linear, canvases and settings")
    }
}

@MainActor
private final class HeldBoard { var board: Board? }

/// One board's chat panel in the board's trailing overlay. Open panels of boards that aren't selected stay built
/// but invisible and inert; only the selected board's reports its width for the board to make room.
private struct KeptMatePanelSlot: View, Equatable {
    @Environment(AppStore.self) private var store
    var boardID: UUID
    var active: Bool
    var activeBoard: Board?
    @Binding var editingBoard: Board?
    var layout: CardPanelLayout
    var mateRoom: MateRoomBox
    var showsFullView: Bool
    /// The board as it was when this slot was last shown, so a hidden panel isn't re-evaluated by the store's
    /// polling; not observed.
    @State private var held = HeldBoard()
    /// The panel's last measured width, reported to the board when this slot becomes the selected one.
    @State private var measured: CGFloat = 0

    /// A hidden slot is equal to itself, so the board re-evaluating never touches it.
    nonisolated static func == (a: KeptMatePanelSlot, b: KeptMatePanelSlot) -> Bool {
        !a.active && !b.active && a.boardID == b.boardID
    }

    var body: some View {
        let board: Board? = activeBoard ?? held.board ?? store.board(boardID)
        let _ = { if let activeBoard { held.board = activeBoard } }()
        let open = store.matePanelIsOpen(for: boardID)
        if let board, open, !showsFullView {
            MatePanelColumn(board: board, editingBoard: $editingBoard, layout: layout)
                .frame(maxHeight: .infinity)
                .environment(\.canvasActive, active)
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { w in
                    measured = w
                    guard active else { return }
                    Perf.hit("geo.mateWidth")
                    mateRoom.room = MateRoom(board: boardID, width: w)
                }
                .onChange(of: active) { _, now in
                    if now, measured > 0 { mateRoom.room = MateRoom(board: boardID, width: measured) }
                }
                .opacity(active ? 1 : 0)
                .allowsHitTesting(active)
                .accessibilityHidden(!active)
                .disabled(!active)
                .transition(.move(edge: .trailing))
        }
    }
}

/// Hosts one slot in `AliveBoards` without subscribing `BoardView.body` to hidden boards' `boardSignal` or `matePanel`.
private struct AliveCanvasSlot: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(LinearSync.self) private var linear
    @Environment(ThemeStore.self) private var themes
    var boardID: UUID
    /// Non-nil only when this slot is the active board on screen.
    var activeBoard: Board?
    var drag: BoardDragController
    var filter: BoardFilter
    @Binding var addRequest: UUID?
    var onImport: (UUID) -> Void
    var onNewSession: (UUID) -> Void
    var onImportSession: (UUID) -> Void
    var onImportT3Session: (UUID) -> Void
    /// Whether this slot's canvas has been mounted while active; prevents a hidden board whose Shipping Yard just
    /// closed (during a transfer to another board's Shipping Yard) from building its kanban canvas off-screen.
    @State private var mounted = false

    var body: some View {
        let active = activeBoard != nil
        let resolvedBoard: Board? = activeBoard ?? store.boardIndex(for: boardID).map { store.storage.boards[$0] }
        // Under the Shipping Yard the board can't be seen, so its columns and cards aren't built: switching to a
        // board in the Yard built them anyway, ~40% of the switch (290 ms of 580 on a 20-card board). Leaving the
        // Yard builds them then.
        if let b = resolvedBoard, store.showsShippingYard(b) || (!active && !mounted) {
            Color.clear
        } else if let b = resolvedBoard {
            let mission: UUID? = active
                ? Missions.boardFilter(store.matePanelFilterMissionID(for: boardID), in: b.allMissions)?.id
                : nil
            IsolatedCanvasHost(active: active, content:
                BoardCanvas(board: b, drag: drag,
                            search: filter.search, showDone: filter.showDone, missionFilter: mission, isActive: active,
                            addRequest: $addRequest,
                            onImport: onImport, onNewSession: onNewSession,
                            onImportSession: onImportSession, onImportT3Session: onImportT3Session)
                    .equatable()
                    .environment(store)
                    .environment(agents)
                    .environment(linear)
                    .environment(themes)
                    .preferredColorScheme(themes.colorScheme)
                    .tint(themes.palette.accent))
                .onAppear { mounted = true }
                .onDisappear { mounted = false }
        }
    }
}

/// The parts of a card's agent that change how the card looks.
struct AgentLook: Equatable {
    struct PRLook: Equatable {
        var number: Int
        var state: String?
    }
    var status: AgentStatus
    var needsInput: Bool
    var waitingRequest: String?
    var waitingKind: T3RequestKind?
    var failed: Bool
    var loopPaused: Bool
    var loopBadge: String?
    var settled: Bool
    var holding: Bool
    var prs: [PRLook]

    init(_ a: CardAgent) {
        status = a.status
        needsInput = a.needsInput
        waitingRequest = a.waitingRequest
        waitingKind = a.waitingKind
        failed = a.failure != nil
        loopPaused = a.isLoopPaused
        loopBadge = a.loopState?.showsBadge == true ? a.loopState?.badgeLabel : nil
        settled = a.isSettled
        holding = a.backgroundWork != nil
        prs = a.pullRequests.map { PRLook(number: $0.number, state: $0.state) }
    }
}

/// The card's unified PR action control in the footer: merges PR status and Review into one click target.
/// One PR opens on click; multiple PRs open the searchable, filterable `CardPRPopover`.
struct CardPRLine: View {
    enum Style {
        /// Primary footer slot: pill-styled when open/draft PRs are reviewable, quiet link when all PRs are merged/closed.
        case footer
        /// Compact link beside `[Answer]` on needs-you cards (`#31` or `3 PRs`).
        case compact
    }

    @Environment(AgentMonitor.self) private var agents
    var card: Card
    var style: Style = .footer
    @State private var showing = false
    @State private var hovering = false

    var body: some View {
        let prs = CardPRListLogic.deduplicated(card.agent?.pullRequests ?? [])
        let pairs = prs.map { ($0, agents.prs.box($0.url).details) }
        let single = prs.count == 1 ? prs[0] : nil
        let singleDetails = single.flatMap { agents.prs.box($0.url).details }
        let agg = PRLogic.aggregate(pairs)
        let isReviewable = !PRLogic.reviewable(pairs).isEmpty
        let showPill = style == .footer && isReviewable
        let text = CardPRFooterLabel.text(pairs, compact: style == .compact)

        Button {
            if let single {
                PRActions.open(single.url)
            } else if !prs.isEmpty {
                showing.toggle()
            }
        } label: {
            HStack(alignment: .center, spacing: 4) {
                if let single {
                    PRStateIcon(state: PRLogic.state(single, singleDetails), size: 10)
                } else {
                    PRAggregateIcon(aggregate: agg, size: 10)
                }
                Text(verbatim: text)
                    .dsFont(.meta, weight: showPill ? .semibold : .medium)
                    .underline(!showPill && hovering)
                    .foregroundStyle(showPill ? Theme.text : (hovering ? Theme.text : Theme.textDim))
                    .lineLimit(1)
                    .truncationMode(.tail)
                Image(systemName: single != nil ? "arrow.up.right" : "chevron.down")
                    .dsFont(.micro, weight: .semibold)
                    .foregroundStyle(hovering ? Theme.text : Theme.textFaint)
            }
            .padding(.horizontal, showPill ? 8 : 0)
            .padding(.vertical, showPill ? 4 : 2)
            .background(
                showPill ? Theme.ink.opacity(hovering ? 0.08 : 0.03) : .clear,
                in: RoundedRectangle(cornerRadius: DS.Radius.md)
            )
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.md)
                    .strokeBorder(showPill ? (hovering ? Theme.selectionBorder : Theme.hairlineStrong) : .clear, lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .pointerStyle(.link)
        .onHover { hovering = $0 }
        .animation(Theme.snappy, value: hovering)
        .help(helpText(single: single, details: singleDetails, pairs: pairs, count: prs.count))
        .accessibilityLabel(text)
        .accessibilityHint(single != nil ? "Opens pull request" : "Shows all \(prs.count) pull requests")
        .popover(isPresented: $showing, arrowEdge: .bottom) {
            CardPRPopover(card: card).environment(agents)
        }
        .contextMenu {
            if let single {
                PRRowContextMenu(ref: single)
                Divider()
                Button("Show PR Details…") { showing = true }
            } else if !prs.isEmpty {
                Button("Browse \(prs.count) Pull Requests…") { showing = true }
            }
        }
    }

    private func helpText(single: PullRequestRef?, details: PRDetails?, pairs: [(PullRequestRef, PRDetails?)], count: Int) -> String {
        guard let single else {
            let summary = PRLogic.cardLine(pairs)
            return "\(summary) — click to browse all \(count) pull requests"
        }
        var lines: [String] = []
        if let title = details?.title, !title.isEmpty {
            lines.append("\(PRLogic.numberLabel(single.number)) \(title)")
        } else {
            lines.append("Open PR \(PRLogic.numberLabel(single.number))")
        }
        let status = PRLogic.cardLine(pairs)
        if !status.isEmpty { lines.append(status) }
        lines.append(single.url)
        return lines.joined(separator: "\n")
    }
}

// MARK: Skeleton

struct SkeletonColumns: View {
    @Environment(\.uiTextScale) private var textScale
    var body: some View {
        ForEach(0..<4, id: \.self) { col in
            VStack(alignment: .leading, spacing: 8) {
                RoundedRectangle(cornerRadius: 4).fill(Theme.ink.opacity(0.07)).frame(width: 90, height: 12)
                    .padding(.horizontal, 4).padding(.vertical, 6)
                ForEach(0..<(3 - col % 2), id: \.self) { row in
                    VStack(alignment: .leading, spacing: 8) {
                        RoundedRectangle(cornerRadius: 3).fill(Theme.ink.opacity(0.08)).frame(height: 11)
                        RoundedRectangle(cornerRadius: 3).fill(Theme.ink.opacity(0.06)).frame(width: 140 - CGFloat(row * 20), height: 11)
                        HStack(spacing: 5) {
                            ForEach(0..<3, id: \.self) { _ in
                                RoundedRectangle(cornerRadius: 3).fill(Theme.ink.opacity(0.05)).frame(width: 42, height: 14)
                            }
                        }
                    }
                    .padding(11)
                    .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline))
                }
            }
            .padding(8)
            .frame(width: 292 * textScale)  // Wider with ⌘+ so cards keep their shape
            .frame(maxHeight: .infinity, alignment: .top)
            .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
            .shimmer(cornerRadius: DS.Radius.lg)
        }
    }
}

// MARK: Context menu

struct CardMenu: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var card: Card
    var board: Board

    /// "Move to Board": see `AppStore.movedToBoard` for what happens to the card's Linear ticket.
    private func moveToBoard(_ target: Board) {
        do {
            try withAnimation(Theme.springy) { try store.moveCard(card.id, toBoard: target.id) }
        } catch {
            let alert = NSAlert()
            alert.messageText = "Can't move \u{201C}\(card.title)\u{201D} to \(target.name)"
            alert.informativeText = error.localizedDescription
            alert.runModal()
        }
    }

    var body: some View {
        Menu("Move to") {
            ForEach(board.columns.filter { $0.id != card.columnID }) { col in
                Button(col.name) { withAnimation(Theme.springy) { store.moveCard(card.id, toColumn: col.id, byUser: true) } }
            }
        }
        let otherBoards = store.allBoardIDs.compactMap(store.board).filter {
            $0.id != board.id && $0.dueToday == nil && !$0.isCompleted
        }
        if !otherBoards.isEmpty {
            Menu("Move to Board") {
                ForEach(otherBoards) { target in
                    Button(target.name, systemImage: target.isLinear ? "arrow.triangle.2.circlepath" : "square.grid.3x1.below.line.grid.1x2") {
                        moveToBoard(target)
                    }
                }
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
        Toggle(isOn: Binding(get: { card.isHandsOff }, set: { store.setHandsOff($0, cardID: card.id) })) {
            Label("Captain hands-off (I handle this)", systemImage: "hand.raised")
        }
        if card.agent != nil {
            Toggle(isOn: Binding(get: { card.movesWithAgent }, set: { store.setAutoMove($0, cardID: card.id) })) {
                Label("Auto-move with agent", systemImage: "arrow.right.circle")
            }
            .disabled(!CardDetailView.boardAllowsAutoMove(card: card, board: board))
        }
        if AppStore.effectiveWorkspaceRoot(card, board) != nil || card.agent != nil {
            if let a = card.agent {
                let isRex = a.effectiveRuntime == .rex
                if a.canChat {
                    Button("Open Chat", systemImage: "bubble.left") {
                        withAnimation(Theme.springy) { _ = store.openAgentChat(cardID: card.id) }
                    }
                }
                Button {
                    let store = store
                    Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                } label: { AgentOpenMenuLabel(runtime: a.effectiveRuntime) }
                if !isRex {
                    Button("Switch Thread…", systemImage: "arrow.triangle.swap") {
                        NotificationCenter.default.post(name: .switchCardThread, object: card.id)
                    }
                }
                if store.awaitsUser(card) {
                    Button("Dismiss \u{201C}Your Turn\u{201D}", systemImage: "bell.slash") { store.setTurnDismissed(true, cardID: card.id) }
                } else if a.turnDismissed == true {
                    Button("Restore \u{201C}Your Turn\u{201D}", systemImage: "bell") { store.setTurnDismissed(false, cardID: card.id) }
                }
                if isRex {
                    if !a.isSettled {
                        Button("Settle Pane") { Task { await agents.setSettled(true, cardID: card.id) } }
                            .disabled(a.status.isActive)
                    }
                } else if a.isSettled {
                    Button("Unsettle Thread") { Task { await agents.setSettled(false, cardID: card.id) } }
                } else {
                    Button("Settle Thread") { Task { await agents.setSettled(true, cardID: card.id) } }
                        .disabled(a.status.isActive)
                }
            } else {
                let startRex = card.rex != nil || (card.t3 == nil && board.rex != nil)
                Button(startRex ? "Start Agent in Rex" : "Start Agent in T3 Code") {
                    Task { await agents.startAgent(cardID: card.id) }
                }
            }
            Button("PR Labels…", systemImage: "tag") {
                NotificationCenter.default.post(name: .editCardPRLabels, object: card.id)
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
        if let prs = card.agent.map({ CardPRListLogic.deduplicated($0.pullRequests) }), !prs.isEmpty {
            if prs.count == 1, let pr = prs.first {
                Button("Open PR \(PRLogic.numberLabel(pr.number))", systemImage: "arrow.triangle.pull") {
                    PRActions.open(pr.url)
                }
                Button("Open PR \(PRLogic.numberLabel(pr.number)) on GitHub") {
                    PRActions.openOnGitHub(pr.url)
                }
                Button("Copy PR \(PRLogic.numberLabel(pr.number)) Link") {
                    PRActions.copy(pr.url)
                }
            } else {
                let items = prs.map { PRItem(cardID: card.id, ref: $0, details: agents.prs.details($0.url)) }
                let sorted = PRLogic.sorted(items)
                Menu {
                    ForEach(sorted.prefix(CardPRListLogic.contextMenuLimit)) { item in
                        Button(PRLogic.menuTitle(item.ref, title: item.details?.title)) {
                            PRActions.open(item.ref.url)
                        }
                    }
                    if sorted.count > CardPRListLogic.contextMenuLimit {
                        Divider()
                        Text("…and \(sorted.count - CardPRListLogic.contextMenuLimit) more — open card to search")
                    }
                } label: {
                    Label("Pull Requests (\(prs.count))", systemImage: "arrow.triangle.pull")
                }
            }
        }
        if let l = card.linearIssue, URL(string: l.url) != nil {
            Button(LinearOpener.currentTarget == .donzo && LinearOpener.donzoInstalled
                   ? "Open \(l.identifier) in Donzo" : "Open \(l.identifier) in Linear") {
                LinearOpener.open(url: l.url, identifier: l.identifier)
            }
            Button("Open \(l.identifier) on linear.app") { LinearOpener.openInBrowser(l.url) }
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


/// "Review" on a card: the shared `PRReviewButton` (one open PR opens directly; several show a picker).
struct ReviewButton: View {
    var pullRequests: [PullRequestRef]

    var body: some View {
        PRReviewButton(pullRequests: pullRequests)
    }
}
