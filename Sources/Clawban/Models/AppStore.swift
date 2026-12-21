import Foundation
import Observation

/// Single source of truth. Every mutation goes through here so it is saved and,
/// for Linear boards, marked dirty for the next push.
@MainActor
@Observable
final class AppStore {
    /// The persisted state. Storage is observation-ignored: views register only the narrow signals the queries
    /// below hand out (one card, one board, a board's layout, derived aggregates), so one card's agent changing
    /// re-evaluates that card's views and not everything that reads the store. Reading `data` itself is the
    /// coarse dependency (any change), for rarely shown sheets and for services (where nothing is tracked).
    @ObservationIgnored var storage: AppData
    /// Keys in the store file this build can't read, put back on every save (see `UnknownStoreFields`).
    @ObservationIgnored private var unknownFields = UnknownStoreFields()
    var data: AppData {
        access(keyPath: \.data)
        return storage
    }

    /// Every mutation goes through here: the coarse `data` observers are notified, then the diff against the
    /// previous state bumps the narrow signals (see `publishChanges(from:)`). Reads are untracked.
    ///
    /// Inside `batch(_:)` a write only mutates: the state from before the batch is diffed once when it ends.
    private var live: AppData {
        get { storage }
        _modify {
            if batchDepth > 0 {
                if batchStart == nil {
                    // First write of the batch: remember the state to diff against, and tell `data` observers.
                    batchStart = storage
                    _$observationRegistrar.willSet(self, keyPath: \.data)
                }
                indexesDirty = true
                yield &storage
            } else {
                let old = storage
                _$observationRegistrar.willSet(self, keyPath: \.data)
                yield &storage
                _$observationRegistrar.didSet(self, keyPath: \.data)
                publishChanges(from: old)
            }
        }
    }

    @ObservationIgnored private var batchDepth = 0
    /// Hook wired by `AgentMonitor` so turning hands-off ON atomically suppresses card-bound queued messages/nudges.
    @ObservationIgnored var onHandsOffEnabled: ((UUID) -> Int)?
    /// The state before the open batch's first write (nil: nothing written yet).
    @ObservationIgnored private var batchStart: AppData?
    /// True when `save()` was called inside an open `batch`, so it runs once when the batch finishes.
    @ObservationIgnored private var pendingSaveInBatch = false
    /// Monotonic counter so `saveNow()` prevents an older in-flight detached `writeTask` from overwriting newer data.
    private final class SaveGenerationBox: @unchecked Sendable {
        private let lock = NSLock()
        private var value: UInt64 = 0
        func next() -> UInt64 {
            lock.lock()
            defer { lock.unlock() }
            value &+= 1
            return value
        }
        func current() -> UInt64 {
            lock.lock()
            defer { lock.unlock() }
            return value
        }
    }
    @ObservationIgnored private let saveGenerationBox = SaveGenerationBox()

    /// Run several writes as one change: observers and the narrow signals are notified once, at the end of the
    /// outermost batch, from the diff against the state before it (each `live` write otherwise diffs every card).
    /// Nested batches join the outer one. Saving is deferred until the outermost batch completes.
    func batch<T>(_ body: () throws -> T) rethrows -> T {
        batchDepth += 1
        defer {
            batchDepth -= 1
            if batchDepth == 0 {
                if let old = batchStart {
                    batchStart = nil
                    _$observationRegistrar.didSet(self, keyPath: \.data)
                    publishChanges(from: old)
                }
                if pendingSaveInBatch {
                    pendingSaveInBatch = false
                    save()
                }
            }
        }
        return try body()
    }

    /// Changes the card at `i` (and nothing else) and publishes only what one card can touch: its signal, its
    /// board's layout and summary, and the aggregates (`publishCardChanges`). Inside `batch` it's an ordinary write
    /// (the batch diffs once). Nothing is published when the change leaves the card as it was.
    func writeCard(at i: Int, _ change: (inout Card) -> Void) {
        guard batchDepth == 0 else {
            change(&live.cards[i])
            return
        }
        let old = storage.cards[i]
        var new = old
        change(&new)
        guard new != old else { return }
        _$observationRegistrar.willSet(self, keyPath: \.data)
        storage.cards[i] = new
        _$observationRegistrar.didSet(self, keyPath: \.data)
        publishCardChanges([(i, old, new)])
    }

    /// `writeCard` for several cards: `change` may change only the cards at `indices` (it gets every card, to read
    /// the others), and adds or removes none.
    func writeCards(at indices: Set<Int>, _ change: (inout [Card]) -> Void) {
        guard batchDepth == 0 else {
            change(&live.cards)
            return
        }
        let before = indices.map { ($0, storage.cards[$0]) }
        var cards = storage.cards
        change(&cards)
        precondition(cards.count == storage.cards.count, "writeCards added or removed cards")
        let changes = before.compactMap { idx, old -> (index: Int, old: Card, new: Card)? in
            let new = cards[idx]
            return new != old ? (idx, old, new) : nil
        }
        guard !changes.isEmpty else { return }
        _$observationRegistrar.willSet(self, keyPath: \.data)
        storage.cards = cards
        _$observationRegistrar.didSet(self, keyPath: \.data)
        publishCardChanges(changes)
    }

    /// Appends a single new card in O(1) without diffing every card when outside `batch`.
    func appendCardDirect(_ card: Card) {
        guard batchDepth == 0 else {
            live.cards.append(card)
            return
        }
        _$observationRegistrar.willSet(self, keyPath: \.data)
        let index = storage.cards.count
        storage.cards.append(card)
        _$observationRegistrar.didSet(self, keyPath: \.data)
        publishAppendedCard(card, at: index)
    }

    // Secondary O(1) lookup indexes (maintained incrementally; rebuilt lazily if `indexesDirty`).
    struct SortedBoardsCache {
        let allIDs: [UUID]
        let personalIDs: [UUID]
        let linkedIDs: [UUID]
        let bySection: [UUID: [UUID]]
        let completedIDs: [UUID]
        let hasLinear: Bool
        let linkedProjectIDs: Set<String>
        let sections: [BoardSection]
    }
    @ObservationIgnored var indexesDirty = false
    @ObservationIgnored var boardIndexByID: [UUID: Int] = [:]
    @ObservationIgnored var cardIndexByID: [UUID: Int] = [:]
    @ObservationIgnored var cardIDsByBoard: [UUID: [UUID]] = [:]
    @ObservationIgnored var columnCardIDsCache: [UUID: [UUID: [UUID]]] = [:]
    @ObservationIgnored var agentCardIDs: [UUID] = []
    @ObservationIgnored var cardIDsByPRURL: [String: [UUID]] = [:]
    @ObservationIgnored var cardIDByT3ThreadID: [String: UUID] = [:]
    @ObservationIgnored var cardIDByRexBlockID: [String: UUID] = [:]
    @ObservationIgnored var cardIDByRexAgentID: [String: UUID] = [:]
    @ObservationIgnored var closedColumnIDsByBoard: [UUID: Set<UUID>] = [:]
    @ObservationIgnored var doneColumnIDsByBoard: [UUID: Set<UUID>] = [:]
    @ObservationIgnored var sortedBoardsCache: SortedBoardsCache?
    @ObservationIgnored private var canvasHTMLCache: [String: String] = [:]

    // Narrow change tokens (see AppStoreObservation.swift).
    @ObservationIgnored var cardSignals: [UUID: StoreSignal] = [:]
    @ObservationIgnored var relationSignals: [UUID: StoreSignal] = [:]
    /// Told when cards on a board (by its id) change column, before the views update.
    @ObservationIgnored var cardMoveObservers: [UUID: ([CardRelocation]) -> Void] = [:]
    @ObservationIgnored var boardSignals: [UUID: StoreSignal] = [:]
    @ObservationIgnored var layoutSignals: [UUID: StoreSignal] = [:]
    @ObservationIgnored var summaries: [UUID: BoardSummary] = [:]
    /// Bumped when a board is added or removed, its order changes, or it turns Linear/personal.
    @ObservationIgnored let boardListSignal = StoreSignal()
    /// Bumped when any card is added or removed (what a lookup of a missing card waits on).
    @ObservationIgnored let cardSetSignal = StoreSignal()
    /// What the sidebar lists under Agents (ids by group), what the menu bar counts. Assigned only when it changed.
    var agentGroups: [AgentGroupEntry] = []
    var needingUserIDs: [UUID] = []
    /// The Bridge (everything waiting on the user, from every board) is on show in place of the selected board.
    /// Going to any board or card leaves it: see `selectedBoardID` and `selectedCardID`.
    var showingBridge = false
    var selectedBoardID: UUID? {
        didSet {
            // A hidden canvas's frozen copy sets this in its init, which runs this observer: that's no switch.
            if isFrozenCopy { return }
            // Any way of going to a board (a click, a link, back/forward, a row on the Bridge) leaves the Bridge.
            if showingBridge { showingBridge = false }
            // Anything but a sidebar click (a link, back/forward, a new board) settles which board it is.
            if !applyingBoardClick, boardClickTarget != nil {
                boardClickTask?.cancel()
                boardClickTarget = nil
            }
            if let oldID = oldValue, oldID != selectedBoardID {
                transferShippingYard(from: oldID, to: selectedBoardID)
            }
            if PerfTimings.enabled, selectedBoardID != oldValue, let id = selectedBoardID {
                PerfTimings.mark(.boardSwitch) { [weak self] in self?.perfShownCardCount(id) ?? -1 }
            }
        }
    }
    /// The board a sidebar click asked for while the switch to it is still held back (see `selectBoardFromClick`);
    /// the sidebar highlights it at once, the board follows.
    private(set) var boardClickTarget: UUID?
    @ObservationIgnored private var boardClickTask: Task<Void, Never>?
    @ObservationIgnored private var lastBoardClickApplied: ContinuousClock.Instant?
    @ObservationIgnored private var applyingBoardClick = false
    /// Set first thing by `init(frozenCopyOf:)`. Its copying of `selectedBoardID` went through the observer above
    /// and started a second board-switch timing partway through every switch, so the logged idle and frame times
    /// began late and each switch also logged a superseded line.
    @ObservationIgnored private var isFrozenCopy = false
    /// Boards switched to by sidebar clicks (tests count them).
    @ObservationIgnored private(set) var boardClicksApplied = 0
    /// A click this soon after the last switch waits for the clicks to stop (`boardClickQuiet`) and shows only the
    /// last board. A switch costs 250 to 1000 ms of main thread, so clicking through boards quickly otherwise ran
    /// every one of them in turn and the app trailed the pointer by seconds.
    @ObservationIgnored static var boardClickWindow: Duration = .milliseconds(600)
    @ObservationIgnored static var boardClickQuiet: Duration = .milliseconds(120)

    /// A click on a board in the sidebar. The first shows at once; the rest of a quick run only show the last.
    func selectBoardFromClick(_ id: UUID) {
        let now = ContinuousClock.now
        boardClickTask?.cancel()
        // The board under the Bridge is still the selected one: a click on it has to bring it back.
        if showingBridge { showingBridge = false }
        if boardClickTarget == nil, selectedBoardID == id { return }
        if let last = lastBoardClickApplied, now - last < Self.boardClickWindow {
            boardClickTarget = id
            boardClickTask = Task { @MainActor [weak self] in
                try? await Task.sleep(for: Self.boardClickQuiet)
                guard !Task.isCancelled else { return }
                self?.applyBoardClick(id)
            }
        } else {
            applyBoardClick(id)
        }
    }

    private func applyBoardClick(_ id: UUID) {
        lastBoardClickApplied = .now
        boardClickTarget = nil
        guard selectedBoardID != id else { return }
        applyingBoardClick = true
        selectedBoardID = id
        applyingBoardClick = false
        boardClicksApplied += 1
    }

    var selectedCardID: UUID? {
        didSet {
            if isFrozenCopy { return }
            if selectedCardID != nil, showingBridge { showingBridge = false }
            // Opening a card on a board must leave the Shipping Yard, which covers the canvas and its popovers.
            if let cardID = selectedCardID, let boardID = card(cardID)?.boardID,
               matePanels[boardID]?.fullView == true {
                updateMatePanel(for: boardID) { $0.fullView = false }
            }
        }
    }
    /// The card whose title is being edited on the board: a click or drag in its text field isn't one on the card.
    @ObservationIgnored var editingTitleCardID: UUID?
    /// Each board's captain panel: open or closed, its tab, its width. Boards not listed have a new board's (closed,
    /// Chat). Saved to `panelDefaults` on every change (see `MatePanelStates`).
    /// Observed per-board and split into state, width, and isOpen tokens so resizing or switching tabs/missions
    /// never invalidates cards or unrelated boards.
    @ObservationIgnored private(set) var matePanels: [UUID: MatePanelState] = [:]
    @ObservationIgnored private var matePanelSignals: [UUID: MatePanelSignals] = [:]
    /// Where `matePanels` is saved; nil keeps it in memory only.
    @ObservationIgnored private let panelDefaults: UserDefaults?
    /// When each board's captain panel last went from closed to open, for `matePanelIsSlidingIn`.
    @ObservationIgnored private var matePanelOpenedAt: [UUID: Date] = [:]
    /// About when the open animation (`Theme.springy`) has landed.
    static let matePanelSlide: TimeInterval = 0.4

    /// True while the board's captain panel is sliding in. The board keeps its full width until it lands: narrowing it
    /// at once leaves an empty strip of canvas color where the panel hasn't arrived yet. Not observed: whoever
    /// reads it re-reads after `matePanelSlide`.
    func matePanelIsSlidingIn(_ boardID: UUID) -> Bool {
        guard let at = matePanelOpenedAt[boardID] else { return false }
        return Date.now.timeIntervalSince(at) < Self.matePanelSlide
    }

    private func panelSignals(for boardID: UUID) -> MatePanelSignals {
        if let s = matePanelSignals[boardID] { return s }
        let s = MatePanelSignals()
        matePanelSignals[boardID] = s
        return s
    }

    /// The board's captain panel state. Its width isn't observed through this: read `matePanelWidth(for:)`.
    func matePanel(for boardID: UUID) -> MatePanelState {
        panelSignals(for: boardID).state.track()
        return matePanels[boardID] ?? MatePanelState()
    }

    /// Whether the board's captain takes the window. Read by the board view, which mustn't re-evaluate (and with it the
    /// canvas) when the chat switches mission, tab or agent: those change `matePanel(for:)` only.
    func matePanelFullView(for boardID: UUID) -> Bool {
        panelSignals(for: boardID).fullView.track()
        return matePanels[boardID]?.fullView ?? false
    }

    /// Whether the Shipping Yard covers the board: its captain takes the window (`MatePanelState.fullView`), which it
    /// only can once the board has a captain.
    func showsShippingYard(_ board: Board) -> Bool {
        board.mate != nil && matePanelFullView(for: board.id)
    }

    /// The mission the board shows only the cards of, if any (read by the canvas slots and the next bar).
    func matePanelFilterMissionID(for boardID: UUID) -> UUID? {
        panelSignals(for: boardID).filter.track()
        return matePanels[boardID]?.filterMissionID
    }

    /// Changes the board's captain panel state and saves it (only when something changed).
    func updateMatePanel(for boardID: UUID, _ change: (inout MatePanelState) -> Void) {
        let old = matePanels[boardID] ?? MatePanelState()
        var state = old
        change(&state)
        if !state.isOpen, !state.fullView { state.agentCardID = nil }   // the Captain button opens the captain again
        guard state != old else { return }
        var rest = state
        rest.width = old.width
        let widthChanged = state.width != old.width
        let restChanged = rest != old
        let openChanged = state.isOpen != old.isOpen
        matePanels[boardID] = state
        if openChanged { matePanelOpenedAt[boardID] = state.isOpen ? .now : nil }
        if let signals = matePanelSignals[boardID] {
            if widthChanged { signals.width.bump() }
            if restChanged { signals.state.bump() }
            if openChanged { signals.isOpen.bump() }
            if state.fullView != old.fullView { signals.fullView.bump() }
            if state.filterMissionID != old.filterMissionID { signals.filter.bump() }
        }
        if state.fullView, !old.fullView {
            clearOtherShippingYards(except: boardID)
        }
        if let panelDefaults { MatePanelStates.save(matePanels, to: panelDefaults) }
        if PerfTimings.enabled {
            let selectionChanged = state.missionID != old.missionID || state.matesOpen != old.matesOpen
                || state.agentCardID != old.agentCardID || state.tab != old.tab
            let event: PerfTimings.Event? = openChanged ? (state.isOpen ? .panelOpen : .panelClose)
                : widthChanged ? .panelWidth : selectionChanged ? .mateSelect : nil
            if let event { PerfTimings.mark(event) { [weak self] in self?.perfShownCardCount(boardID) ?? -1 } }
        }
    }

    /// Moving to another board transfers the Shipping Yard to it (when it has a captain) and closes the old board's,
    /// so switching boards never leaves earlier Shipping Yards open behind you.
    private func transferShippingYard(from oldID: UUID, to newID: UUID?) {
        guard matePanels[oldID]?.fullView == true else { return }
        let oldWasShowingYard = board(oldID).map { $0.mate != nil } ?? true
        updateMatePanel(for: oldID) { $0.fullView = false }
        if oldWasShowingYard, let newID, board(newID)?.mate != nil {
            updateMatePanel(for: newID) { $0.fullView = true }
        }
    }

    /// Closes the Shipping Yard on every board except `keptID`. Caller saves `matePanels` if needed.
    @discardableResult
    private func clearOtherShippingYards(except keptID: UUID?) -> Bool {
        var changed = false
        for id in Array(matePanels.keys) where id != keptID {
            guard var other = matePanels[id], other.fullView else { continue }
            other.fullView = false
            if !other.isOpen { other.agentCardID = nil }
            matePanels[id] = other
            if let signals = matePanelSignals[id] {
                signals.state.bump()
                signals.fullView.bump()
            }
            changed = true
        }
        return changed
    }

    /// Ensures saved panel state from earlier versions never leaves non-selected boards (or captainless boards) in
    /// the Shipping Yard.
    private func normalizeLoadedShippingYard() {
        let keptID = selectedBoardID.flatMap { id in board(id)?.mate != nil ? id : nil }
        if clearOtherShippingYards(except: keptID), let panelDefaults {
            MatePanelStates.save(matePanels, to: panelDefaults)
        }
    }

    /// For `PerfTimings`: the cards in the board's shown columns (Done and Canceled hidden, as after a switch), with
    /// its mission filter applied.
    func perfShownCardCount(_ boardID: UUID) -> Int {
        guard let b = board(boardID) else { return -1 }
        let columns = Set(b.visibleColumns(showDone: false).map(\.id))
        let mission = Missions.boardFilter(matePanel(for: boardID).filterMissionID, in: b.allMissions)?.id
        return Missions.filter(cards: cards(in: boardID).filter { columns.contains($0.columnID) }, missionID: mission).count
    }

    /// Opens the board's captain panel on `tab`.
    func openMatePanel(for boardID: UUID, tab: MatePanelTab) {
        updateMatePanel(for: boardID) { $0.isOpen = true; $0.tab = tab; $0.agentCardID = nil }
    }

    /// The board's captain panel width: the one the user dragged it to, else the width saved before widths were per
    /// board, else the ideal. Clamped to the panel's limits (not to the window; the view does that).
    func matePanelWidth(for boardID: UUID) -> CGFloat {
        panelSignals(for: boardID).width.track()
        if let w = matePanels[boardID]?.width { return PanelWidth.mate.clamp(CGFloat(w)) }
        return panelDefaults.map { PanelWidth.mate.saved(in: $0) } ?? PanelWidth.mate.ideal
    }

    func setMatePanelWidth(_ width: CGFloat, for boardID: UUID) {
        let w = Double(PanelWidth.mate.clamp(width).rounded())
        updateMatePanel(for: boardID) { $0.width = w }
    }

    /// Whether the selected board's captain panel is open. Tracks only `isOpen` for the selected board.
    /// Whether `boardID`'s captain panel is open. Tracks only that board's open state, not which board is selected: a
    /// card reads this for its own board, so switching boards doesn't re-evaluate every card on screen (it cut card
    /// row re-evaluations during switches to a third).
    func matePanelIsOpen(for boardID: UUID) -> Bool {
        panelSignals(for: boardID).isOpen.track()
        return matePanels[boardID]?.isOpen ?? false
    }

    var matePanelOpen: Bool {
        get {
            guard let id = selectedBoardID else { return false }
            panelSignals(for: id).isOpen.track()
            return matePanels[id]?.isOpen ?? false
        }
        set {
            guard let id = selectedBoardID else { return }
            updateMatePanel(for: id) { $0.isOpen = newValue }
        }
    }
    /// A one-line message for the user about something that happened in the background (e.g. a ticket that couldn't
    /// be linked after its sheet closed); shown as a dismissible banner on the board. Not persisted.
    var notice: String?
    /// Floating window-level toasts (chat errors, recovery actions, confirmations). Not persisted.
    let toasts = ToastCenter()
    /// The user just clicked a notification: the board shows what it was and who asked, and points at its card.
    /// Not persisted.
    var landing: NotificationLanding?
    /// A card picked from the "needs you" bar: the board scrolls to it and pulses it, without a bar. Not persisted.
    var spotlight: CardSpotlight?
    /// The card the board scrolls to and pulses: the landing's or the spotlight's, whichever is newer.
    var pointedCard: CardSpotlight? { CardSpotlight.target(landing: landing, spotlight: spotlight) }
    /// A card ⌘-clicked on the board while the captain panel is open: the open chat puts a mention of it at its cursor,
    /// then clears this. Not persisted.
    var mateMentionRequest: MateMentionRequest?
    /// A board whose inbox tray should open (set by `clawban://board/<id>/inbox`); the tray clears it once it has.
    var inboxExpandRequest: UUID?

    @ObservationIgnored private let fileURL: URL
    /// Board icon images live in an `icons` folder next to the store file.
    @ObservationIgnored let iconsDirectory: URL
    /// The captain's HTML canvases live in a `canvases` folder next to the store file, one `<id>.html` each.
    @ObservationIgnored let canvasesDirectory: URL
    /// Where `clawban_show_board` writes its pages, one file per board.
    var boardPagesDirectory: URL { fileURL.deletingLastPathComponent().appendingPathComponent("board-pages", isDirectory: true) }
    @ObservationIgnored private var saveTask: Task<Void, Never>?
    /// The save being encoded and written off the main thread (`save()`), so the next one writes after it.
    @ObservationIgnored private var writeTask: Task<Void, Never>?
    /// Called after a local edit to a Linear-backed card, so the sync engine can push soon.
    @ObservationIgnored var onLocalLinearChange: (() -> Void)?
    /// A card on a personal board that references a Linear issue moved to a column with this role: Linear's state
    /// should follow. (Cards on Linear boards are pushed by the sync instead.)
    @ObservationIgnored var onReferencedIssueMoved: ((_ issue: CardLinear, _ role: ColumnRole, _ columnName: String) -> Void)?

    /// `panelDefaults` is where each board's captain panel state is saved; nil (the default) uses the app's defaults
    /// for the app's own store file and keeps it in memory for any other file (tests).
    init(fileURL: URL? = nil, panelDefaults: UserDefaults? = nil) {
        let url = fileURL ?? AppStore.defaultFileURL()
        self.fileURL = url
        self.panelDefaults = panelDefaults ?? (fileURL == nil ? AppDefaults.current : nil)
        self.iconsDirectory = url.deletingLastPathComponent().appendingPathComponent("icons", isDirectory: true)
        self.canvasesDirectory = url.deletingLastPathComponent().appendingPathComponent("canvases", isDirectory: true)
        if let raw = try? Data(contentsOf: url) {
            if let decoded = try? AppStore.decoder.decode(AppData.self, from: raw) {
                storage = decoded
                unknownFields = UnknownStoreFields(
                    raw: raw,
                    knownTopKeys: Self.knownTopKeys,
                    knownBoardKeys: Self.knownBoardKeys,
                    knownCardKeys: Self.knownCardKeys
                )
            } else {
                // Never overwrite data we couldn't read: keep a copy next to it.
                let backup = url.deletingPathExtension()
                    .appendingPathExtension("unreadable-\(Int(Date.now.timeIntervalSince1970)).json")
                try? FileManager.default.copyItem(at: url, to: backup)
                storage = AppData()
            }
        } else {
            storage = AppData()
        }
        rebuildAllIndexes()
        if live.boards.isEmpty { seed() }
        if let panelDefaults = self.panelDefaults { matePanels = MatePanelStates.load(from: panelDefaults) }
        selectedBoardID = live.boards.sorted { $0.sortOrder < $1.sortOrder }.first?.id
        normalizeLoadedShippingYard()
        refreshAggregates()
    }

    private nonisolated static let knownTopKeys = Set(AppData.CodingKeys.allCases.map(\.rawValue))
    private nonisolated static let knownBoardKeys = Set(Board.CodingKeys.allCases.map(\.rawValue))
    private nonisolated static let knownCardKeys = Set(Card.CodingKeys.allCases.map(\.rawValue))

    /// A read-only stand-in for `other`, as it is now: what a hidden board canvas reads so later changes to
    /// the real store don't re-evaluate it. Never saved (nothing mutates it).
    init(frozenCopyOf other: AppStore) {
        fileURL = other.fileURL
        iconsDirectory = other.iconsDirectory
        canvasesDirectory = other.canvasesDirectory
        panelDefaults = nil
        storage = other.storage
        isFrozenCopy = true
        selectedBoardID = other.selectedBoardID
        selectedCardID = other.selectedCardID
        agentGroups = other.agentGroups
        needingUserIDs = other.needingUserIDs
        matePanels = other.matePanels
        for (id, summary) in other.summaries {
            summaries[id] = BoardSummary(snapshotOf: summary)
        }
        rebuildAllIndexes()
    }

    static func defaultFileURL() -> URL {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Clawban", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent("store.json")
        migrateLegacyStore(to: url)
        return url
    }

    /// The app used to be called Clawverview. Copy (never move) its store over on first launch as Clawban.
    private static func migrateLegacyStore(to url: URL) {
        let fm = FileManager.default
        guard !fm.fileExists(atPath: url.path) else { return }
        let legacy = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Clawverview", isDirectory: true)
            .appendingPathComponent("store.json")
        guard fm.fileExists(atPath: legacy.path) else { return }
        try? fm.copyItem(at: legacy, to: url)
    }

    nonisolated static let encoder: JSONEncoder = {
        let e = JSONEncoder()
        e.dateEncodingStrategy = .iso8601
        e.outputFormatting = [.prettyPrinted, .sortedKeys]
        return e
    }()

    /// Compact encoder used when `UnknownStoreFields.merged(into:)` will immediately re-parse and pretty-print.
    private nonisolated static let compactEncoder: JSONEncoder = {
        let e = JSONEncoder()
        e.dateEncodingStrategy = .iso8601
        return e
    }()

    nonisolated static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.dateDecodingStrategy = .iso8601
        return d
    }()

    private func seed() {
        let chores = Board(name: "Chores", symbol: "house", columns: Board.personalColumns(), sortOrder: 0)
        live.boards = [chores]
        let todo = chores.columns[0].id
        live.cards = [
            Card(boardID: chores.id, columnID: todo, title: "Drag me to Doing", sortOrder: 0),
            Card(boardID: chores.id, columnID: todo, title: "Make a Linear board from the + button",
                 notes: "Connect Linear in Settings (⌘,) first.", sortOrder: 1),
        ]
        save()
    }

    // MARK: Persistence

    /// Saves soon: 300 ms after the last change, the data as it is then is encoded and written off the main thread.
    /// The snapshot is taken after the wait, not per call, so a burst of writes doesn't hold an old copy of the
    /// cards that makes every following write copy them all. Writes run one at a time, in order.
    func save() {
        if batchDepth > 0 {
            pendingSaveInBatch = true
            return
        }
        saveTask?.cancel()
        saveTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled, let self else { return }
            let snapshot = self.storage
            let url = self.fileURL
            let unknown = self.unknownFields
            let genBox = self.saveGenerationBox
            let generation = genBox.next()
            let previous = self.writeTask
            self.writeTask = Task.detached(priority: .utility) {
                await previous?.value
                guard genBox.current() == generation else { return }
                let enc = unknown.isEmpty ? AppStore.encoder : AppStore.compactEncoder
                if let raw = try? enc.encode(snapshot) {
                    guard genBox.current() == generation else { return }
                    try? unknown.merged(into: raw).write(to: url, options: .atomic)
                }
            }
        }
    }

    /// Writes the data now, on this thread (at quit).
    func saveNow() {
        saveTask?.cancel()
        _ = saveGenerationBox.next()
        let enc = unknownFields.isEmpty ? AppStore.encoder : AppStore.compactEncoder
        if let raw = try? enc.encode(live) {
            try? unknownFields.merged(into: raw).write(to: fileURL, options: .atomic)
        }
    }

    // MARK: Secondary Indexes

    func ensureIndexes() {
        guard indexesDirty else { return }
        rebuildAllIndexes()
    }

    func rebuildAllIndexes() {
        rebuildBoardIndexes()
        rebuildCardIndexes()
        indexesDirty = false
    }

    func rebuildBoardIndexes() {
        boardIndexByID.removeAll(keepingCapacity: true)
        boardIndexByID.reserveCapacity(storage.boards.count)
        closedColumnIDsByBoard.removeAll(keepingCapacity: true)
        doneColumnIDsByBoard.removeAll(keepingCapacity: true)
        for (i, b) in storage.boards.enumerated() {
            boardIndexByID[b.id] = i
            var closed = Set<UUID>()
            var done = Set<UUID>()
            for col in b.columns {
                if col.role == .done {
                    closed.insert(col.id)
                    done.insert(col.id)
                } else if col.role == .canceled {
                    closed.insert(col.id)
                }
            }
            closedColumnIDsByBoard[b.id] = closed
            doneColumnIDsByBoard[b.id] = done
        }
        sortedBoardsCache = nil
    }

    func rebuildCardIndexes() {
        cardIndexByID.removeAll(keepingCapacity: true)
        cardIndexByID.reserveCapacity(storage.cards.count)
        cardIDsByBoard.removeAll(keepingCapacity: true)
        columnCardIDsCache.removeAll(keepingCapacity: true)
        agentCardIDs.removeAll(keepingCapacity: true)
        cardIDsByPRURL.removeAll(keepingCapacity: true)
        cardIDByT3ThreadID.removeAll(keepingCapacity: true)
        cardIDByRexBlockID.removeAll(keepingCapacity: true)
        cardIDByRexAgentID.removeAll(keepingCapacity: true)

        for (i, c) in storage.cards.enumerated() {
            cardIndexByID[c.id] = i
            guard !c.pendingArchive else { continue }
            cardIDsByBoard[c.boardID, default: []].append(c.id)
            if let a = c.agent {
                agentCardIDs.append(c.id)
                for pr in a.pullRequests {
                    var list = cardIDsByPRURL[pr.url] ?? []
                    if !list.contains(c.id) {
                        list.append(c.id)
                        cardIDsByPRURL[pr.url] = list
                    }
                }
                if a.effectiveRuntime == .rex, let rex = a.rex {
                    cardIDByRexBlockID[rex.blockID] = c.id
                    cardIDByRexAgentID[rex.agentID] = c.id
                } else {
                    cardIDByT3ThreadID[a.threadID] = c.id
                }
            }
        }
    }

    func indexAppendedCard(_ c: Card, at index: Int) {
        cardIndexByID[c.id] = index
        guard !c.pendingArchive else { return }
        cardIDsByBoard[c.boardID, default: []].append(c.id)
        if let a = c.agent {
            agentCardIDs.append(c.id)
            for pr in a.pullRequests {
                var list = cardIDsByPRURL[pr.url] ?? []
                if !list.contains(c.id) {
                    list.append(c.id)
                    cardIDsByPRURL[pr.url] = list
                }
            }
            if a.effectiveRuntime == .rex, let rex = a.rex {
                cardIDByRexBlockID[rex.blockID] = c.id
                cardIDByRexAgentID[rex.agentID] = c.id
            } else {
                cardIDByT3ThreadID[a.threadID] = c.id
            }
        }
    }

    func applyCardIndexUpdates(_ changes: [(index: Int, old: Card, new: Card)]) {
        var needsFullCardRebuild = false
        for (_, old, new) in changes {
            if old.boardID != new.boardID || old.pendingArchive != new.pendingArchive
                || (old.agent != nil) != (new.agent != nil) {
                needsFullCardRebuild = true
                break
            }
            if !new.pendingArchive {
                if old.agent?.pullRequests != new.agent?.pullRequests {
                    if let oldPRs = old.agent?.pullRequests {
                        for pr in oldPRs {
                            if var list = cardIDsByPRURL[pr.url] {
                                list.removeAll { $0 == old.id }
                                cardIDsByPRURL[pr.url] = list.isEmpty ? nil : list
                            }
                        }
                    }
                    if let newPRs = new.agent?.pullRequests {
                        for pr in newPRs {
                            var list = cardIDsByPRURL[pr.url] ?? []
                            if !list.contains(new.id) {
                                list.append(new.id)
                                cardIDsByPRURL[pr.url] = list
                            }
                        }
                    }
                }
                if old.agent?.threadID != new.agent?.threadID
                    || old.agent?.runtime != new.agent?.runtime
                    || old.agent?.rex?.blockID != new.agent?.rex?.blockID
                    || old.agent?.rex?.agentID != new.agent?.rex?.agentID {
                    if let oa = old.agent {
                        if oa.effectiveRuntime == .rex, let rex = oa.rex {
                            if cardIDByRexBlockID[rex.blockID] == old.id { cardIDByRexBlockID[rex.blockID] = nil }
                            if cardIDByRexAgentID[rex.agentID] == old.id { cardIDByRexAgentID[rex.agentID] = nil }
                        } else if cardIDByT3ThreadID[oa.threadID] == old.id {
                            cardIDByT3ThreadID[oa.threadID] = nil
                        }
                    }
                    if let na = new.agent {
                        if na.effectiveRuntime == .rex, let rex = na.rex {
                            cardIDByRexBlockID[rex.blockID] = new.id
                            cardIDByRexAgentID[rex.agentID] = new.id
                        } else {
                            cardIDByT3ThreadID[na.threadID] = new.id
                        }
                    }
                }
            }
        }
        if needsFullCardRebuild {
            rebuildCardIndexes()
        }
    }

    func cachedColumnCardIDs(in boardID: UUID, column columnID: UUID) -> [UUID] {
        ensureIndexes()
        if let cols = columnCardIDsCache[boardID] {
            return cols[columnID] ?? []
        }
        let ids = cardIDsByBoard[boardID] ?? []
        var grouped: [UUID: [(idx: Int, sortOrder: Double, id: UUID)]] = [:]
        for id in ids {
            guard let ci = cardIndexByID[id] else { continue }
            let c = storage.cards[ci]
            grouped[c.columnID, default: []].append((ci, c.sortOrder, id))
        }
        var sorted: [UUID: [UUID]] = [:]
        sorted.reserveCapacity(grouped.count)
        for (colID, var entries) in grouped {
            entries.sort { $0.sortOrder != $1.sortOrder ? $0.sortOrder < $1.sortOrder : $0.idx < $1.idx }
            sorted[colID] = entries.map(\.id)
        }
        columnCardIDsCache[boardID] = sorted
        return sorted[columnID] ?? []
    }

    private func sortedBoards() -> SortedBoardsCache {
        ensureIndexes()
        if let cache = sortedBoardsCache { return cache }
        let ordered = storage.boards.sorted { $0.sortOrder < $1.sortOrder }
        let sortedSections = (storage.sections ?? []).sorted { $0.sortOrder < $1.sortOrder }
        let sectionSet = Set(sortedSections.map(\.id))

        var allIDs: [UUID] = []
        allIDs.reserveCapacity(ordered.count)
        var personalIDs: [UUID] = []
        var linkedIDs: [UUID] = []
        var bySection: [UUID: [UUID]] = [:]
        var completedBoards: [(id: UUID, completedAt: Date)] = []
        var hasLinear = false
        var linkedProjectIDs = Set<String>()

        for b in ordered {
            allIDs.append(b.id)
            if b.isLinear { hasLinear = true }
            if let pid = b.linear?.projectID { linkedProjectIDs.insert(pid) }
            if b.isCompleted {
                completedBoards.append((b.id, b.completedAt ?? .distantPast))
            } else if let sid = b.sectionID, sectionSet.contains(sid) {
                bySection[sid, default: []].append(b.id)
            } else if b.isLinear {
                linkedIDs.append(b.id)
            } else {
                personalIDs.append(b.id)
            }
        }
        completedBoards.sort { $0.completedAt > $1.completedAt }
        let cache = SortedBoardsCache(
            allIDs: allIDs,
            personalIDs: personalIDs,
            linkedIDs: linkedIDs,
            bySection: bySection,
            completedIDs: completedBoards.map(\.id),
            hasLinear: hasLinear,
            linkedProjectIDs: linkedProjectIDs,
            sections: sortedSections
        )
        sortedBoardsCache = cache
        return cache
    }

    /// Sort order to place a new card at the end of `columnID` in O(1) without sorting or tracking card signals.
    func bottomSortOrder(in boardID: UUID, column columnID: UUID) -> Double {
        let ids = cachedColumnCardIDs(in: boardID, column: columnID)
        guard let lastID = ids.last, let ci = cardIndexByID[lastID] else { return 0 }
        return storage.cards[ci].sortOrder + 1
    }

    /// Sort order to place a card at the top of `columnID` in O(1) amortized.
    func topSortOrder(in boardID: UUID, column columnID: UUID, excluding: UUID? = nil) -> Double {
        let ids = cachedColumnCardIDs(in: boardID, column: columnID)
        for id in ids where id != excluding {
            if let ci = cardIndexByID[id] { return storage.cards[ci].sortOrder - 1 }
        }
        return 0
    }

    /// Active (non-pendingArchive) cards on `boardID` keyed by id, without registering per-card view observation.
    func activeCardMap(in boardID: UUID) -> [UUID: Card] {
        ensureIndexes()
        let ids = cardIDsByBoard[boardID] ?? []
        var map: [UUID: Card] = [:]
        map.reserveCapacity(ids.count)
        for id in ids {
            if let ci = cardIndexByID[id] { map[id] = storage.cards[ci] }
        }
        return map
    }

    /// Untracked O(1) lookups for services (AgentMonitor, MCPTools, LinearSync).
    func boardIndex(for id: UUID) -> Int? {
        ensureIndexes()
        return boardIndexByID[id]
    }

    func cardIndex(for id: UUID) -> Int? {
        ensureIndexes()
        return cardIndexByID[id]
    }

    func cardWithT3Thread(_ threadID: String) -> Card? {
        ensureIndexes()
        guard let id = cardIDByT3ThreadID[threadID], let ci = cardIndexByID[id] else { return nil }
        return storage.cards[ci]
    }

    func cardWithRexBlock(_ blockID: String) -> Card? {
        ensureIndexes()
        guard let id = cardIDByRexBlockID[blockID], let ci = cardIndexByID[id] else { return nil }
        return storage.cards[ci]
    }

    func cardWithRexAgent(_ agentID: String) -> Card? {
        ensureIndexes()
        guard let id = cardIDByRexAgentID[agentID], let ci = cardIndexByID[id] else { return nil }
        return storage.cards[ci]
    }

    func cardsWithPR(_ url: String) -> [Card] {
        ensureIndexes()
        guard let ids = cardIDsByPRURL[url] else { return [] }
        return ids.compactMap { cardIndexByID[$0].map { storage.cards[$0] } }
    }

    func isClosedColumn(_ columnID: UUID, on boardID: UUID) -> Bool {
        ensureIndexes()
        return closedColumnIDsByBoard[boardID]?.contains(columnID) ?? false
    }

    func doneColumnIDs(for boardID: UUID) -> Set<UUID> {
        ensureIndexes()
        return doneColumnIDsByBoard[boardID] ?? []
    }

    // MARK: Queries

    var boards: [Board] {
        boardListSignal.track()
        let ids = sortedBoards().allIDs
        var list: [Board] = []
        list.reserveCapacity(ids.count)
        for id in ids {
            boardSignal(id).track()
            if let bi = boardIndexByID[id] { list.append(storage.boards[bi]) }
        }
        return list
    }

    /// Every board's id, in order: tracks only membership and order, not any board's contents.
    var allBoardIDs: [UUID] {
        boardListSignal.track()
        return sortedBoards().allIDs
    }

    /// The open boards outside any section, in order, personal or linked, as ids: tracks only membership/order changes.
    func boardIDs(linked: Bool) -> [UUID] {
        boardListSignal.track()
        let cache = sortedBoards()
        return linked ? cache.linkedIDs : cache.personalIDs
    }

    /// Completed boards from every section, the latest completed first.
    var completedBoardIDs: [UUID] {
        boardListSignal.track()
        return sortedBoards().completedIDs
    }

    var hasLinearBoards: Bool {
        boardListSignal.track()
        return sortedBoards().hasLinear
    }

    /// The Linear projects boards mirror. A board's project is set when it's made, so this tracks only board membership.
    var linkedLinearProjectIDs: Set<String> {
        boardListSignal.track()
        return sortedBoards().linkedProjectIDs
    }

    /// The user's sidebar sections, in order.
    var sections: [BoardSection] {
        boardListSignal.track()
        return sortedBoards().sections
    }

    /// The section's open boards; completed ones are in `completedBoardIDs`.
    func boardIDs(inSection id: UUID) -> [UUID] {
        boardListSignal.track()
        return sortedBoards().bySection[id] ?? []
    }

    @discardableResult
    func addSection(name: String) -> BoardSection {
        let section = BoardSection(name: name, sortOrder: Double((live.sections ?? []).count))
        live.sections = (live.sections ?? []) + [section]
        save()
        return section
    }

    func renameSection(_ id: UUID, to name: String) {
        guard let i = live.sections?.firstIndex(where: { $0.id == id }) else { return }
        live.sections?[i].name = name
        save()
    }

    /// Deletes the section; its boards go back under Boards / Linear.
    func deleteSection(_ id: UUID) {
        batch {
            live.sections?.removeAll { $0.id == id }
            for i in live.boards.indices where live.boards[i].sectionID == id { live.boards[i].sectionID = nil }
        }
        save()
    }

    /// Puts a board in `sectionID` (nil: under Boards / Linear) just before `before`, or last. Ordering is kept
    /// per visible group, so only that group's order changes.
    func moveBoard(_ boardID: UUID, toSection sectionID: UUID?, before: UUID? = nil) {
        guard let i = boardIndex(for: boardID), boardID != before else { return }
        batch {
            live.boards[i].sectionID = sectionID
            let moved = live.boards[i]
            let sections = Set((live.sections ?? []).map(\.id))
            func group(_ b: Board) -> Bool {
                if let sectionID { return b.sectionID == sectionID }
                return b.isLinear == moved.isLinear && !(b.sectionID.map(sections.contains) ?? false)
            }
            var entries: [(index: Int, sortOrder: Double, id: UUID)] = []
            for (idx, b) in live.boards.enumerated() where group(b) && b.id != boardID {
                entries.append((idx, b.sortOrder, b.id))
            }
            entries.sort { $0.sortOrder < $1.sortOrder }
            let at = before.flatMap { bid in entries.firstIndex { $0.id == bid } } ?? entries.count
            entries.insert((i, moved.sortOrder, boardID), at: at)
            for (n, entry) in entries.enumerated() {
                live.boards[entry.index].sortOrder = Double(n)
            }
        }
        save()
    }

    /// Moves a section just before `before`, or to the end.
    func moveSection(_ id: UUID, before: UUID?) {
        guard id != before, var all = live.sections?.sorted(by: { $0.sortOrder < $1.sortOrder }),
              let from = all.firstIndex(where: { $0.id == id }) else { return }
        let section = all.remove(at: from)
        all.insert(section, at: before.flatMap { b in all.firstIndex { $0.id == b } } ?? all.count)
        for n in all.indices { all[n].sortOrder = Double(n) }
        live.sections = all
        save()
    }

    /// Marks the board completed (keeping the first completion time) or reopens it.
    func setCompleted(_ completed: Bool, boardID: UUID) {
        guard let i = boardIndex(for: boardID) else { return }
        live.boards[i].completedAt = completed ? (live.boards[i].completedAt ?? .now) : nil
        save()
    }

    func setSection(_ sectionID: UUID?, forBoard boardID: UUID) {
        guard let i = boardIndex(for: boardID) else { return }
        live.boards[i].sectionID = sectionID
        save()
    }

    func board(_ id: UUID?) -> Board? {
        guard let id else { return nil }
        ensureIndexes()
        guard let bi = boardIndexByID[id] else { boardListSignal.track(); return nil }
        boardSignal(id).track()
        return storage.boards[bi]
    }

    func card(_ id: UUID?) -> Card? {
        guard let id else { return nil }
        ensureIndexes()
        guard let ci = cardIndexByID[id] else { cardSetSignal.track(); return nil }
        cardSignal(id).track()
        return storage.cards[ci]
    }

    /// The ids of a column's cards in order: tracks only the board's card layout, not the cards themselves.
    func cardIDs(in boardID: UUID, column columnID: UUID) -> [UUID] {
        layoutSignal(boardID).track()
        return cachedColumnCardIDs(in: boardID, column: columnID)
    }

    /// `cardIDs(in:column:)` with only `missionID`'s cards (nil: all). Still tracks only the layout: a card joining or
    /// leaving a mission counts as a layout change (see `publishChanges`).
    func cardIDs(in boardID: UUID, column columnID: UUID, mission missionID: UUID?) -> [UUID] {
        guard let missionID else { return cardIDs(in: boardID, column: columnID) }
        layoutSignal(boardID).track()
        let ids = cachedColumnCardIDs(in: boardID, column: columnID)
        var filtered: [UUID] = []
        for id in ids {
            if let ci = cardIndexByID[id], storage.cards[ci].missionID == missionID {
                filtered.append(id)
            }
        }
        return filtered
    }

    func cards(in boardID: UUID, column columnID: UUID) -> [Card] {
        layoutSignal(boardID).track()
        let ids = cachedColumnCardIDs(in: boardID, column: columnID)
        var list: [Card] = []
        list.reserveCapacity(ids.count)
        for id in ids {
            if let ci = cardIndexByID[id] {
                cardSignal(id).track()
                list.append(storage.cards[ci])
            }
        }
        return list
    }

    func cards(in boardID: UUID) -> [Card] {
        layoutSignal(boardID).track()
        ensureIndexes()
        let ids = cardIDsByBoard[boardID] ?? []
        var list: [Card] = []
        list.reserveCapacity(ids.count)
        for id in ids {
            if let ci = cardIndexByID[id] {
                cardSignal(id).track()
                list.append(storage.cards[ci])
            }
        }
        return list
    }

    var cardsWithAgents: [Card] {
        access(keyPath: \.data)
        ensureIndexes()
        var list: [Card] = []
        list.reserveCapacity(agentCardIDs.count)
        for id in agentCardIDs {
            if let ci = cardIndexByID[id] { list.append(storage.cards[ci]) }
        }
        return list
    }

    /// The first agent card (not pending archive) with the PR `url`, in O(1) via `cardIDsByPRURL`.
    func cardWithPR(_ url: String) -> Card? {
        access(keyPath: \.data)
        ensureIndexes()
        guard let id = cardIDsByPRURL[url]?.first, let ci = cardIndexByID[id] else { return nil }
        return storage.cards[ci]
    }

    var cardsNeedingInput: [Card] {
        access(keyPath: \.data)
        ensureIndexes()
        var list: [Card] = []
        for id in agentCardIDs {
            if let ci = cardIndexByID[id], storage.cards[ci].agent?.needsInput == true {
                list.append(storage.cards[ci])
            }
        }
        return list
    }

    /// The card's board's captain (or minion) has its handed-back work, read without observation tracking (for the
    /// index-driven passes that already track `data`).
    func mateHasIt(_ card: Card, now: Date) -> Bool {
        guard let bi = boardIndexByID[card.boardID] else { return false }
        return Nudger.mateHasIt(card, on: storage.boards[bi], now: now)
    }

    /// The card's agent finished and handed the work back (see `Board.awaitsUser(_:)`).
    func awaitsUser(_ card: Card) -> Bool {
        board(card.boardID)?.awaitsUser(card) ?? false
    }

    /// Hide (or bring back) a card's "Your turn" until its agent runs again or needs input.
    func setTurnDismissed(_ dismissed: Bool, cardID: UUID) {
        guard var a = card(cardID)?.agent else { return }
        a.turnDismissed = dismissed ? true : nil
        setAgent(a, for: cardID)
    }

    /// The card's agent failed (see `Board.hasFailedAgent(_:)`).
    func hasFailedAgent(_ card: Card) -> Bool {
        board(card.boardID)?.hasFailedAgent(card) ?? false
    }

    /// The card's loop circuit breaker is paused (see `Board.hasLoopPausedAgent(_:)`).
    func hasLoopPausedAgent(_ card: Card) -> Bool {
        board(card.boardID)?.hasLoopPausedAgent(card) ?? false
    }

    /// The card waits on the user: its agent failed, is loop-paused, needs input, or it's the user's turn.
    func needsUser(_ card: Card) -> Bool {
        hasFailedAgent(card) || hasLoopPausedAgent(card) || card.agent?.needsInput == true || awaitsUser(card)
    }

    /// The card's agent is done and has an open PR waiting on review or merge: not working, not needing input,
    /// not settled, and the card isn't in a Done/Canceled column.
    func isToReview(_ card: Card) -> Bool { isToReview(card, on: board(card.boardID)) }

    /// `isToReview` with the card's board already looked up.
    func isToReview(_ card: Card, on board: Board?) -> Bool {
        guard let a = card.agent, a.hasOpenPR, !a.isWorking, !a.needsInput, !a.isSettled,
              let board else { return false }
        return !board.isClosedColumn(card.columnID)
    }

    /// Cards the sidebar lists under Agents: running, held by T3 for background work (a PR watch, an awaited
    /// session…), waiting on the user, or done with an open PR to review.
    var agentCardsInFlight: [Card] {
        access(keyPath: \.data)
        ensureIndexes()
        let now = Date.now
        var out: [Card] = []
        for id in agentCardIDs {
            guard let ci = cardIndexByID[id] else { continue }
            let c = storage.cards[ci]
            guard let a = c.agent else { continue }
            let isOpenOnBoard = closedColumnIDsByBoard[c.boardID].map { !$0.contains(c.columnID) } ?? false
            let inFlight = a.isWorking
                || (isOpenOnBoard && (a.hasFailed || a.isLoopPaused))
                || a.needsInput
                || (isOpenOnBoard && a.finishedAwaitingUser)
                || (isOpenOnBoard && a.hasOpenPR && !a.isWorking && !a.needsInput && !a.isSettled)
                || a.hasUnreadFinish(now: now)
            if inFlight { out.append(c) }
        }
        return out
    }

    /// What an in-flight agent is up to, in the order the sidebar groups them (most urgent first).
    enum AgentGroup: Int, CaseIterable, Identifiable {
        case failed, needsInput, yourTurn, toReview, withMate, running, background, recentlyFinished
        var id: Int { rawValue }
        var title: String {
            switch self {
            case .failed: "Failed"
            case .needsInput: "Needs Input"
            case .yourTurn: "Your Turn"
            case .toReview: "To Review"
            case .withMate: "With the Captain"
            case .running: "Running"
            case .background: "Waiting in Background"
            case .recentlyFinished: "Recently Finished"
            }
        }
    }

    func agentGroup(_ card: Card) -> AgentGroup? { agentGroup(card, on: board(card.boardID)) }

    /// `agentGroup` with the card's board already looked up.
    func agentGroup(_ card: Card, on board: Board?) -> AgentGroup? {
        guard let a = card.agent else { return nil }
        if (board?.hasFailedAgent(card) ?? false) || (board?.hasLoopPausedAgent(card) ?? false) { return .failed }
        if a.needsInput { return .needsInput }
        if board?.awaitsUser(card) ?? false { return .yourTurn }
        if isToReview(card, on: board) { return .toReview }
        if board?.mateHasIt(card) ?? false { return .withMate }
        if a.status.isActive { return .running }
        if a.isBackgroundWorking { return .background }
        if a.hasUnreadFinish() { return .recentlyFinished }
        return nil
    }

    /// Mark the agent's latest finish as seen (its sidebar row was clicked, or Mark as Read).
    func markFinishRead(cardID: UUID) {
        guard var agent = card(cardID)?.agent else { return }
        agent.finishAckedAt = .now
        setAgent(agent, for: cardID)
    }

    /// Mark every card in Recently Finished as seen ("Clear All" in the sidebar). Returns how many it cleared.
    @discardableResult
    func markAllFinishesRead() -> Int {
        ensureIndexes()
        let now = Date.now
        var indices = Set<Int>()
        for id in agentCardIDs {
            guard let ci = cardIndexByID[id] else { continue }
            let card = storage.cards[ci]
            guard let a = card.agent else { continue }
            let isOpenOnBoard = closedColumnIDsByBoard[card.boardID].map { !$0.contains(card.columnID) } ?? false
            let hasFailed = isOpenOnBoard && (a.hasFailed || a.isLoopPaused)
            let awaits = isOpenOnBoard && a.finishedAwaitingUser
            let toReview = isOpenOnBoard && a.hasOpenPR && !a.isWorking && !a.needsInput && !a.isSettled
            if !hasFailed && !a.needsInput && !awaits && !toReview && !a.status.isActive && !a.isBackgroundWorking
                && a.hasUnreadFinish(now: now) {
                indices.insert(ci)
            }
        }
        guard !indices.isEmpty else { return 0 }
        writeCards(at: indices) { cards in
            for ci in indices {
                cards[ci].agent?.finishAckedAt = now
            }
        }
        save()
        return indices.count
    }

    /// T3's latest finish and visit times for each agent card; saves only when something changed.
    /// Uses `writeCards` so untouched boards and cards are never diffed.
    func applyT3Visits(_ visits: [String: T3Visits.Visit]) {
        guard !visits.isEmpty else { return }
        ensureIndexes()
        var indices = Set<Int>()
        for id in agentCardIDs {
            guard let ci = cardIndexByID[id], let a = storage.cards[ci].agent,
                  let v = visits[a.threadID] else { continue }
            if a.lastFinishedAt != v.finishedAt || a.lastVisitedAt != v.visitedAt {
                indices.insert(ci)
            }
        }
        guard !indices.isEmpty else { return }
        writeCards(at: indices) { cards in
            for ci in indices {
                guard var a = cards[ci].agent, let v = visits[a.threadID] else { continue }
                a.lastFinishedAt = v.finishedAt
                a.lastVisitedAt = v.visitedAt
                cards[ci].agent = a
            }
        }
        save()
    }

    /// `agentCardsInFlight` by group, empty groups left out. Single O(A) pass over `agentCardIDs`.
    var agentCardsByGroup: [(group: AgentGroup, cards: [Card])] {
        access(keyPath: \.data)
        ensureIndexes()
        let now = Date.now
        var byGroup: [AgentGroup: [Card]] = [:]
        for id in agentCardIDs {
            guard let ci = cardIndexByID[id] else { continue }
            let card = storage.cards[ci]
            guard let a = card.agent else { continue }
            let isOpenOnBoard = closedColumnIDsByBoard[card.boardID].map { !$0.contains(card.columnID) } ?? false
            let group: AgentGroup?
            if isOpenOnBoard && (a.hasFailed || a.isLoopPaused) {
                group = .failed
            } else if a.needsInput {
                group = .needsInput
            } else if isOpenOnBoard && a.finishedAwaitingUser {
                group = mateHasIt(card, now: now) ? .withMate : .yourTurn
            } else if isOpenOnBoard && a.hasOpenPR && !a.isWorking && !a.isSettled {
                group = .toReview
            } else if a.status.isActive {
                group = .running
            } else if a.isBackgroundWorking {
                group = .background
            } else if a.hasUnreadFinish(now: now) {
                group = .recentlyFinished
            } else {
                group = nil
            }
            if let group { byGroup[group, default: []].append(card) }
        }
        return AgentGroup.allCases.compactMap { g in byGroup[g].map { (g, $0) } }
    }

    /// Every card waiting on the user across boards: failed, needs input, then "your turn". Single O(A) pass.
    var cardsNeedingUser: [Card] {
        access(keyPath: \.data)
        ensureIndexes()
        var failed: [Card] = [], input: [Card] = [], turn: [Card] = []
        for id in agentCardIDs {
            guard let ci = cardIndexByID[id] else { continue }
            let card = storage.cards[ci]
            guard let a = card.agent else { continue }
            let isOpenOnBoard = closedColumnIDsByBoard[card.boardID].map { !$0.contains(card.columnID) } ?? false
            let isFailed = isOpenOnBoard && (a.hasFailed || a.isLoopPaused)
            if isFailed {
                failed.append(card)
            } else if a.needsInput {
                input.append(card)
            }
            if !isFailed && isOpenOnBoard && a.finishedAwaitingUser && !mateHasIt(card, now: .now) {
                turn.append(card)
            }
        }
        return failed + input + turn
    }

    // MARK: Boards

    @discardableResult
    func addBoard(_ board: Board) -> Board {
        var b = board
        b.sortOrder = (live.boards.map(\.sortOrder).max() ?? -1) + 1
        live.boards.append(b)
        selectedBoardID = b.id
        save()
        return b
    }

    /// The board built from the tickets due on `day`, if there is one.
    func dueTodayBoard(day: String) -> Board? {
        live.boards.first { $0.dueToday?.day == day }
    }

    /// Adds a board without selecting it (the daily board appears on its own, without taking the user's place).
    @discardableResult
    func addBoardQuietly(_ board: Board) -> Board {
        var b = board
        b.sortOrder = (live.boards.map(\.sortOrder).max() ?? -1) + 1
        live.boards.append(b)
        save()
        return b
    }

    /// Adds the issues that aren't on the board yet as cards in its To Do column, most urgent first, without
    /// selecting any. Returns the cards added.
    @discardableResult
    /// Tickets the user deleted from the board are skipped, unless `includeDismissed` (a resync the user chose),
    /// which also takes them off the deleted list.
    func addDueIssues(_ issues: [LinearIssueDetail], boardID: UUID, includeDismissed: Bool = false) -> [Card] {
        guard let board = board(boardID) else { return [] }
        ensureIndexes()
        var have = Set<String>()
        var nextOrder = 0.0
        for id in (cardIDsByBoard[boardID] ?? []) {
            if let ci = cardIndexByID[id] {
                let c = storage.cards[ci]
                if let iid = c.linearIssue?.issueID { have.insert(iid) }
                if c.sortOrder >= nextOrder { nextOrder = c.sortOrder + 1 }
            }
        }
        // Also check pendingArchive cards on this board so tombstones aren't re-added.
        for c in storage.cards where c.boardID == boardID && c.pendingArchive {
            if let iid = c.linearIssue?.issueID { have.insert(iid) }
            if c.sortOrder >= nextOrder { nextOrder = c.sortOrder + 1 }
        }
        let dismissed = Set(board.dueToday?.dismissedIssueIDs ?? [])
        func rank(_ p: Int) -> Int { p == 0 ? 5 : p } // Linear: 1 urgent … 4 low, 0 none
        let fresh = issues.filter { !have.contains($0.id) && (includeDismissed || !dismissed.contains($0.id)) }
            .sorted { (rank($0.priority), $0.identifier) < (rank($1.priority), $1.identifier) }
        var added: [Card] = []
        batch {
            for issue in fresh {
                guard let card = try? LinearImport.card(from: issue, board: board, columnID: DueToday.column(for: issue, in: board), sortOrder: nextOrder) else { continue }
                nextOrder += 1
                live.cards.append(card)
                added.append(card)
            }
            if includeDismissed, !dismissed.isEmpty, let bi = boardIndex(for: boardID) {
                let back = Set(added.compactMap { $0.linearIssue?.issueID })
                let rest = (live.boards[bi].dueToday?.dismissedIssueIDs ?? []).filter { !back.contains($0) }
                live.boards[bi].dueToday?.dismissedIssueIDs = rest.isEmpty ? nil : rest
            }
        }
        if !added.isEmpty { save() }
        return added
    }

    func updateBoard(_ board: Board) {
        guard let i = boardIndex(for: board.id) else { return }
        let oldIcon = live.boards[i].icon
        live.boards[i] = board
        removeIconFile(replaced: oldIcon, by: board.icon)
        save()
    }

    /// A name typed in a one-line field: pasted line breaks become spaces. Nil if nothing is left.
    private static func cleanName(_ raw: String) -> String? {
        let name = raw.split(whereSeparator: \.isNewline).joined(separator: " ").trimmingCharacters(in: .whitespaces)
        return name.isEmpty ? nil : name
    }

    /// Renames a board in Clawban only: a linked Linear project or team keeps its name. An empty name is ignored.
    func renameBoard(_ id: UUID, to name: String) {
        guard let name = Self.cleanName(name), let i = live.boards.firstIndex(where: { $0.id == id }),
              live.boards[i].name != name else { return }
        live.boards[i].name = name
        save()
    }

    /// Renames a column; its role (what agents and auto-move go by) stays. Not on a Linear board, whose columns are
    /// the team's workflow states: the next sync would undo it.
    func renameColumn(_ columnID: UUID, boardID: UUID, to name: String) {
        guard let name = Self.cleanName(name), let i = live.boards.firstIndex(where: { $0.id == boardID }),
              !live.boards[i].isLinear, let c = live.boards[i].columns.firstIndex(where: { $0.id == columnID }),
              live.boards[i].columns[c].name != name else { return }
        live.boards[i].columns[c].name = name
        save()
    }

    /// Sets or clears a column's custom color override (local to Clawban; Linear sync leaves it alone).
    func setColumnColor(_ columnID: UUID, boardID: UUID, hex: String?) {
        let normalized = HexColor.normalize(hex)
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }),
              let c = live.boards[i].columns.firstIndex(where: { $0.id == columnID }),
              live.boards[i].columns[c].customColorHex != normalized else { return }
        live.boards[i].columns[c].customColorHex = normalized
        save()
    }

    /// Changes a board's watched PRs; saves only when they changed.
    func updatePRWatches(boardID: UUID, _ change: (inout [PRWatch]) -> Void) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        var list = live.boards[i].watchedPRs ?? []
        change(&list)
        let new: [PRWatch]? = list.isEmpty ? nil : list
        guard new != live.boards[i].watchedPRs else { return }
        live.boards[i].watchedPRs = new
        save()
    }

    /// Re-keys every `PRWatch` on `boardID` from `oldThreadID` to `newThreadID` (deduplicating by URL so an
    /// atomic session recycle never drops watches on the next poll).
    func rekeyPRWatches(boardID: UUID, from oldThreadID: String, to newThreadID: String) {
        guard oldThreadID != newThreadID else { return }
        updatePRWatches(boardID: boardID) { list in
            var seenURLsForNew = Set(list.filter { $0.threadID == newThreadID }.map(\.url))
            var next: [PRWatch] = []
            next.reserveCapacity(list.count)
            for var watch in list {
                if watch.threadID == oldThreadID {
                    guard seenURLsForNew.insert(watch.url).inserted else { continue }
                    watch.threadID = newThreadID
                }
                next.append(watch)
            }
            list = next
        }
    }

    /// Records explicit session-bound handoff digest provenance for a board coordinator or mission mate.
    func setHandoffDigest(_ provenance: HandoffDigestProvenance?, for boardID: UUID, role: SessionRecycler.TargetRole) {
        guard let i = boardIndex(for: boardID) else { return }
        switch role {
        case .mate:
            guard live.boards[i].handoffDigest != provenance else { return }
            live.boards[i].handoffDigest = provenance
            save()
        case .minion:
            guard live.boards[i].minionHandoffDigest != provenance else { return }
            live.boards[i].minionHandoffDigest = provenance
            save()
        case .missionMate(let missionID):
            updateMissions(boardID: boardID) { list in
                guard let k = list.firstIndex(where: { $0.id == missionID }),
                      list[k].handoffDigest != provenance else { return }
                list[k].handoffDigest = provenance
            }
        }
    }

    /// Change a board's missions. Saves only when something changed.
    func updateMissions(boardID: UUID, _ change: (inout [Mission]) -> Void) {
        guard let i = boardIndex(for: boardID) else { return }
        var list = live.boards[i].missions ?? []
        let before = list
        change(&list)
        guard list != before else { return }
        live.boards[i].missions = list.isEmpty ? nil : list
        save()
        // A mission mirrored to a Linear milestone changed what Linear shows (or whether it syncs yet): push soon.
        if live.boards[i].linear?.projectID != nil {
            let beforeByID = Dictionary(before.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
            if list.contains(where: { m in
                guard m.syncToLinear else { return false }
                guard let old = beforeByID[m.id] else { return true }
                return old.title != m.title || old.goal != m.goal || old.phase != m.phase
            }) {
                onLocalLinearChange?()
            }
        }
        // A done or cancelled mission stops filtering the board.
        let open = Missions.filterable(list)
        updateMatePanel(for: boardID) { $0.dropFilter(unlessIn: open) }
    }

    /// Opt a mission in or out of mirroring to a Linear milestone (docs/missions.md, "Linear"). Turning it on clears
    /// the note on why it stopped and asks for a sync soon; turning it off leaves the milestone in Linear as it is.
    func setMissionLinearSync(boardID: UUID, missionID: UUID, on: Bool) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }),
              let mi = live.boards[i].missions?.firstIndex(where: { $0.id == missionID }) else { return }
        var m = live.boards[i].missions![mi]
        guard m.syncToLinear != on || (on && m.linearNote != nil) else { return }
        m.syncToLinear = on
        if on { m.linearNote = nil }
        live.boards[i].missions![mi] = m
        save()
        if on, live.boards[i].linear?.projectID != nil { onLocalLinearChange?() }
    }

    /// Make `missionID` the board's live mission (nil: none).
    func setLiveMission(_ missionID: UUID?, boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }), live.boards[i].liveMissionID != missionID else { return }
        live.boards[i].liveMissionID = missionID
        save()
    }

    /// Set or clear a board's icon. A replaced image file is deleted.
    func setIcon(_ icon: BoardIcon?, for boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        let oldIcon = live.boards[i].icon
        live.boards[i].icon = icon
        removeIconFile(replaced: oldIcon, by: icon)
        save()
    }

    /// Write a validated image into the icons folder and make it the board's icon.
    func setIconImage(_ image: IconImage, for boardID: UUID) throws {
        guard board(boardID) != nil else { return }
        let name = try BoardIcons.write(image, boardID: boardID, to: iconsDirectory)
        setIcon(.image(fileName: name), for: boardID)
    }

    private func removeIconFile(replaced old: BoardIcon?, by new: BoardIcon?) {
        guard let name = old?.imageFileName, name != new?.imageFileName else { return }
        BoardIcons.remove(fileName: name, in: iconsDirectory)
    }

    /// Set the labels for agent PRs (empty clears them). A change clears the last labelling error.
    func setPRLabels(_ labels: [String], for boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        let new = labels.isEmpty ? nil : labels
        guard live.boards[i].prLabels != new else { return }
        live.boards[i].prLabels = new
        live.boards[i].prLabelError = nil
        save()
    }

    /// Link a canvas to the board. One already linked keeps its place and takes a new title when one is given.
    /// Returns the canvas as stored.
    @discardableResult
    func linkCanvas(id: String, title: String?, to boardID: UUID) -> LinkedCanvas? {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return nil }
        let name = title?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        var list = live.boards[i].linkedCanvases
        if let j = list.firstIndex(where: { $0.id == id }) {
            if !name.isEmpty && list[j].title != name { list[j].title = name }
        } else {
            list.append(LinkedCanvas(id: id, title: name.isEmpty ? "Canvas" : name))
        }
        live.boards[i].canvases = list
        save()
        return list.first { $0.id == id }
    }

    func unlinkCanvas(id: String, from boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }),
              live.boards[i].linkedCanvases.contains(where: { $0.id == id }) else { return }
        let list = live.boards[i].linkedCanvases.filter { $0.id != id }
        live.boards[i].canvases = list.isEmpty ? nil : list
        save()
    }

    // MARK: Board canvases (HTML the captain draws)

    static let canvasHTMLLimit = 2_000_000

    /// Create a canvas on the board (`id` nil), or replace one's HTML and bump its version. Returns it as stored.
    /// `summary` and `favorite` left nil keep what the canvas had; an empty summary clears it.
    @discardableResult
    func publishCanvas(boardID: UUID, id: String?, title: String?, html: String,
                       queries: [String: CanvasQuery]?, summary: String? = nil, favorite: Bool? = nil,
                       missionID: UUID? = nil) throws -> MateCanvas {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { throw CanvasError.noBoard }
        guard html.utf8.count <= Self.canvasHTMLLimit else { throw CanvasError.tooLarge }
        var list = live.boards[i].boardCanvases
        let name = title?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        var canvas: MateCanvas
        let existing = id.flatMap { id in list.firstIndex { $0.id == id } }
        if let id, existing == nil, !MateCanvas.isValidID(id) { throw CanvasError.badID }
        if let existing {
            canvas = list[existing]
            canvas.version += 1
            canvas.updatedAt = .now
            if !name.isEmpty { canvas.title = name }
            canvas.queries = queries?.isEmpty == true ? nil : queries
        } else {
            canvas = MateCanvas(id: id ?? MateCanvas.newID(), title: name.isEmpty ? "Canvas" : name,
                                 queries: queries?.isEmpty == true ? nil : queries)
        }
        if canvas.missionID == nil, let missionID { canvas.missionID = missionID }
        if let summary { canvas.summary = MateCanvas.cleanSummary(summary) }
        if let favorite { canvas.favorite = favorite ? true : nil }
        try FileManager.default.createDirectory(at: canvasesDirectory, withIntermediateDirectories: true)
        try Data(html.utf8).write(to: canvasesDirectory.appendingPathComponent("\(canvas.id).html"), options: .atomic)
        canvasHTMLCache[canvas.id] = html
        if let existing { list[existing] = canvas } else { list.append(canvas) }
        live.boards[i].localCanvases = list
        save()
        return canvas
    }

    /// Mark a canvas as one of the board's main canvases, or not. Its version and update time stay.
    func setCanvasFavorite(_ favorite: Bool, id: String, boardID: UUID) {
        guard let i = boardIndex(for: boardID),
              let c = live.boards[i].boardCanvases.firstIndex(where: { $0.id == id }),
              live.boards[i].boardCanvases[c].isFavorite != favorite else { return }
        var list = live.boards[i].boardCanvases
        list[c].favorite = favorite ? true : nil
        live.boards[i].localCanvases = list
        save()
    }

    func canvasHTML(id: String) -> String? {
        guard MateCanvas.isValidID(id) else { return nil }
        if let cached = canvasHTMLCache[id] { return cached }
        guard let html = try? String(contentsOf: canvasesDirectory.appendingPathComponent("\(id).html"), encoding: .utf8) else {
            return nil
        }
        canvasHTMLCache[id] = html
        return html
    }

    /// Makes `canvasID` the mission's canvas (nil unlinks it).
    func setMissionCanvas(_ canvasID: String?, missionID: UUID, boardID: UUID) {
        updateMissions(boardID: boardID) { list in
            guard let i = list.firstIndex(where: { $0.id == missionID }), list[i].canvasID != canvasID else { return }
            list[i].canvasID = canvasID
            list[i].updatedAt = .now
        }
    }

    func deleteCanvas(id: String, from boardID: UUID) {
        guard let i = boardIndex(for: boardID),
              live.boards[i].boardCanvases.contains(where: { $0.id == id }) else { return }
        let list = live.boards[i].boardCanvases.filter { $0.id != id }
        live.boards[i].localCanvases = list.isEmpty ? nil : list
        // A mission that showed it as its plan has none now (the next publish with `mission` sets a new one).
        if live.boards[i].allMissions.contains(where: { $0.canvasID == id }) {
            updateMissions(boardID: boardID) { missions in
                for m in missions.indices where missions[m].canvasID == id { missions[m].canvasID = nil }
            }
        }
        canvasHTMLCache[id] = nil
        try? FileManager.default.removeItem(at: canvasesDirectory.appendingPathComponent("\(id).html"))
        save()
    }

    func setPRLabelError(_ error: String?, for boardID: UUID) {
        guard let i = boardIndex(for: boardID), live.boards[i].prLabelError != error else { return }
        live.boards[i].prLabelError = error
        save()
    }

    /// Set a card's PR labels: nil uses the board's, empty means none. Replaces any legacy extra labels.
    func setPRLabelOverride(_ labels: [String]?, cardID: UUID) {
        guard let i = cardIndex(for: cardID) else { return }
        let new = labels.map(PRLabelLogic.normalize)
        guard live.cards[i].prLabelOverride != new || live.cards[i].prLabels != nil else { return }
        writeCard(at: i) { $0.prLabelOverride = new; $0.prLabels = nil }
        save()
    }

    /// Remember that a card's PR got its labels.
    func markPRLabelled(_ url: String, cardID: UUID) {
        guard let i = cardIndex(for: cardID) else { return }
        var list = live.cards[i].labelledPRs ?? []
        guard !list.contains(url) else { return }
        list.append(url)
        writeCard(at: i) { $0.labelledPRs = list }
        save()
    }

    func setMate(_ mate: MateLink?, for boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        live.boards[i].mate = Self.keepingVersion(mate, of: live.boards[i].mate)
        save()
    }

    /// Adds a note to a board's message board (mission mates and the board captain).
    func appendMateMessage(_ message: MateMessage, to boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        live.boards[i].appendMateMessage(message)
        save()
    }

    /// Records the captain a mission got (nil clears it). A rebuilt link for the same thread keeps its instructions version.
    func setMissionMate(_ mate: MateLink?, missionID: UUID, boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }),
              var list = live.boards[i].missions, let k = list.firstIndex(where: { $0.id == missionID }) else { return }
        list[k].mate = Self.keepingVersion(mate, of: list[k].mate)
        live.boards[i].missions = list
        save()
    }

    func setMinion(_ minion: MateLink?, for boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        live.boards[i].minion = Self.keepingVersion(minion, of: live.boards[i].minion)
        save()
    }

    /// A link rebuilt for the same thread (e.g. its T3 link refreshed) keeps the instructions version it had, so the
    /// thread isn't sent `MateUpdates` again.
    static func keepingVersion(_ new: MateLink?, of old: MateLink?) -> MateLink? {
        guard var new, let old, new.threadID == old.threadID, new.instructionsVersion == nil else { return new }
        new.instructionsVersion = old.instructionsVersion
        return new
    }

    /// Records that the board's captain or minion `threadID` has been told about instructions up to `version`.
    /// Does nothing when the thread is no longer the board's captain or minion.
    func setInstructionsVersion(_ version: Int, threadID: String, boardID: UUID) {
        guard let i = boardIndex(for: boardID) else { return }
        var changed = false
        if live.boards[i].mate?.threadID == threadID { live.boards[i].mate?.instructionsVersion = version; changed = true }
        if live.boards[i].minion?.threadID == threadID { live.boards[i].minion?.instructionsVersion = version; changed = true }
        if var list = live.boards[i].missions {
            var missionsChanged = false
            for k in list.indices where list[k].mate?.threadID == threadID {
                list[k].mate?.instructionsVersion = version
                missionsChanged = true
            }
            if missionsChanged {
                live.boards[i].missions = list
                changed = true
            }
        }
        if changed { save() }
    }

    // MARK: Inbox

    /// Resolved inbox items a board keeps; older ones are dropped.
    static let resolvedInboxLimit = 50

    /// Adds an item to the board's inbox.
    func addInboxItem(_ item: InboxItem, to boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        live.boards[i].inbox = (live.boards[i].inbox ?? []) + [item]
        save()
    }

    /// The inbox item with this id, and its board.
    func inboxItem(_ itemID: String) -> (board: Board, item: InboxItem)? {
        let id = itemID.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        for b in storage.boards {
            if let item = b.inbox?.first(where: { $0.id == id }) { return (b, item) }
        }
        return nil
    }

    /// Resolves an open item with what happened (the answer, or "Dismissed"), keeping at most
    /// `resolvedInboxLimit` resolved items on the board (the oldest go). Does nothing for a resolved or missing item.
    /// `withdrawnByMinion`: the minion took it back. If the captain already heard about it or is holding it, the captain is told
    /// in its next digest (it would otherwise keep believing the item is waiting).
    func resolveInboxItem(_ itemID: String, boardID: UUID, resolution: String, withdrawnByMinion: Bool = false,
                          at date: Date = .now) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }),
              var items = live.boards[i].inbox,
              let j = items.firstIndex(where: { $0.id == itemID && $0.isOpen }) else { return }
        items[j].resolvedAt = date
        items[j].resolution = resolution
        if withdrawnByMinion, items[j].digestedAt != nil || items[j].discussedAt != nil {
            items[j].withdrawnUnheardAt = date
        }
        let resolved = items.filter { !$0.isOpen }
        if resolved.count > Self.resolvedInboxLimit {
            let dropped = Set(resolved.sorted { ($0.resolvedAt ?? .distantPast) < ($1.resolvedAt ?? .distantPast) }
                .prefix(resolved.count - Self.resolvedInboxLimit).map(\.id))
            items.removeAll { dropped.contains($0.id) }
        }
        live.boards[i].inbox = items
        save()
    }

    /// Moves an open item to (or back from) "with the captain": still open, but out of the user's count and notifications.
    func holdInboxItem(_ itemID: String, boardID: UUID, held: Bool = true, at date: Date = .now) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }),
              var items = live.boards[i].inbox,
              let j = items.firstIndex(where: { $0.id == itemID && $0.isOpen }),
              (items[j].discussedAt != nil) != held else { return }
        items[j].discussedAt = held ? date : nil
        live.boards[i].inbox = items
        save()
    }

    /// Records that these items went out in a digest to the captain. `again`: they were sent again, so an item that
    /// had gone out before gets the new time and the captain's review is counted from this send.
    /// `automatic`: Clawban sent them again on its own (`InboxItem.autoResentAt`).
    func markInboxDigested(_ itemIDs: Set<String>, boardID: UUID, at date: Date = .now, again: Bool = false,
                           automatic: Bool = false) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }), var items = live.boards[i].inbox else { return }
        var changed = false
        for j in items.indices where itemIDs.contains(items[j].id) {
            if items[j].digestedAt == nil || (again && items[j].digestedAt != date) { items[j].digestedAt = date; changed = true }
            if automatic, items[j].autoResentAt == nil { items[j].autoResentAt = date; changed = true }
            if items[j].withdrawnUnheardAt != nil { items[j].withdrawnUnheardAt = nil; changed = true }
        }
        guard changed else { return }
        live.boards[i].inbox = items
        save()
    }

    /// Records that the captain finished a clean run after receiving these items and left them open for the user.
    func markInboxReviewed(_ itemIDs: Set<String>, boardID: UUID, at date: Date = .now) {
        guard !itemIDs.isEmpty, let i = live.boards.firstIndex(where: { $0.id == boardID }),
              var items = live.boards[i].inbox else { return }
        var changed = false
        for j in items.indices where itemIDs.contains(items[j].id)
            && items[j].isOpen && !items[j].isHeld && items[j].reviewedAt == nil {
            items[j].reviewedAt = date
            changed = true
        }
        guard changed else { return }
        live.boards[i].inbox = items
        save()
    }

    func markInboxNotified(_ itemIDs: Set<String>, boardID: UUID, at date: Date = .now) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }), var items = live.boards[i].inbox else { return }
        var changed = false
        for j in items.indices where itemIDs.contains(items[j].id) && items[j].notifiedAt == nil {
            items[j].notifiedAt = date
            changed = true
        }
        guard changed else { return }
        live.boards[i].inbox = items
        save()
    }

    /// Records that the captain was asked to bring these open items up with the user, who had its chat open.
    func markInboxPresented(_ itemIDs: Set<String>, boardID: UUID, at date: Date = .now) {
        guard !itemIDs.isEmpty, let i = live.boards.firstIndex(where: { $0.id == boardID }),
              var items = live.boards[i].inbox else { return }
        var changed = false
        for j in items.indices where itemIDs.contains(items[j].id) && items[j].presentedAt == nil {
            items[j].presentedAt = date
            changed = true
        }
        guard changed else { return }
        live.boards[i].inbox = items
        save()
    }

    /// Whether the board's captain chat is what its panel shows: the board chat on the Chat tab (or the Shipping Yard),
    /// not a mission, an agent's chat or the Crew.
    func captainChatShowing(_ boardID: UUID) -> Bool {
        guard let p = matePanels[boardID] else { return false }
        guard p.isOpen && p.tab == .chat || p.fullView else { return false }
        return p.missionID == nil && p.agentCardID == nil && !p.matesOpen
    }

    /// Records that the user said something that may answer these open items somewhere else (see `InboxItem.userSpokeAt`).
    func markInboxUserSpoke(_ itemIDs: Set<String>, boardID: UUID, at date: Date = .now) {
        guard !itemIDs.isEmpty, let i = live.boards.firstIndex(where: { $0.id == boardID }),
              var items = live.boards[i].inbox else { return }
        var changed = false
        for j in items.indices where itemIDs.contains(items[j].id) && items[j].isOpen {
            items[j].userSpokeAt = date
            changed = true
        }
        guard changed else { return }
        live.boards[i].inbox = items
        save()
    }

    func deleteBoard(_ id: UUID) {
        if let name = board(id)?.icon?.imageFileName { BoardIcons.remove(fileName: name, in: iconsDirectory) }
        batch {
            live.boards.removeAll { $0.id == id }
            live.cards.removeAll { $0.boardID == id }
        }
        if selectedBoardID == id { selectedBoardID = boards.first?.id }
        if matePanels[id] != nil {
            matePanels[id] = nil
            if let signals = matePanelSignals.removeValue(forKey: id) {
                signals.state.bump()
                signals.width.bump()
                signals.isOpen.bump()
            }
            if let panelDefaults { MatePanelStates.save(matePanels, to: panelDefaults) }
        } else {
            matePanelSignals[id] = nil
        }
        save()
    }

    func moveBoards(from source: IndexSet, to destination: Int) {
        var ordered = boards
        ordered.move(fromOffsets: source, toOffset: destination)
        batch {
            let idxByID = Dictionary(live.boards.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { a, _ in a })
            for (i, b) in ordered.enumerated() {
                if let j = idxByID[b.id] { live.boards[j].sortOrder = Double(i) }
            }
        }
        save()
    }

    // MARK: Columns (order is local; never marks cards dirty or pushes to Linear)

    /// Move a column `offset` places among the shown columns: past `visible` ones if given, else past
    /// columns that aren't hidden. Other columns keep their places. Returns false if it can't move.
    @discardableResult
    func moveColumn(boardID: UUID, columnID: UUID, by offset: Int, among visible: Set<UUID>? = nil) -> Bool {
        guard canMoveColumn(boardID: boardID, columnID: columnID, by: offset, among: visible),
              let columns = board(boardID)?.columns,
              let from = Self.shownColumnIDs(columns, among: visible).firstIndex(of: columnID) else { return false }
        return moveColumn(boardID: boardID, columnID: columnID, toShownIndex: from + offset, among: visible)
    }

    /// Put a column at `index` among the shown columns (see `ColumnOrder.moveOffsets`).
    @discardableResult
    func moveColumn(boardID: UUID, columnID: UUID, toShownIndex index: Int, among visible: Set<UUID>? = nil) -> Bool {
        guard let columns = board(boardID)?.columns,
              let move = ColumnOrder.moveOffsets(all: columns.map(\.id), shown: Self.shownColumnIDs(columns, among: visible),
                                                 moving: columnID, to: index) else { return false }
        moveColumns(boardID: boardID, from: [move.from], to: move.to)
        return true
    }

    /// Whether `moveColumn` with this offset would move the column.
    func canMoveColumn(boardID: UUID, columnID: UUID, by offset: Int, among visible: Set<UUID>? = nil) -> Bool {
        guard let columns = board(boardID)?.columns else { return false }
        let shown = Self.shownColumnIDs(columns, among: visible)
        guard offset != 0, let from = shown.firstIndex(of: columnID) else { return false }
        return shown.indices.contains(from + offset)
    }

    private static func shownColumnIDs(_ columns: [BoardColumn], among visible: Set<UUID>?) -> [UUID] {
        columns.filter { visible?.contains($0.id) ?? !$0.hidden }.map(\.id)
    }

    /// Reorder a board's columns by index into `Board.columns` (hidden ones included).
    func moveColumns(boardID: UUID, from source: IndexSet, to destination: Int) {
        guard let bi = live.boards.firstIndex(where: { $0.id == boardID }) else { return }
        var columns = live.boards[bi].columns
        columns.move(fromOffsets: source, toOffset: destination)
        guard columns != live.boards[bi].columns else { return }
        live.boards[bi].columns = columns
        save()
    }

    // MARK: Cards

    /// Add a card. On a Linear board it becomes an issue on the next sync, unless `localOnly` (then it never syncs;
    /// `localOnly` is ignored on personal boards, where nothing syncs anyway).
    @discardableResult
    func addCard(title: String, boardID: UUID, columnID: UUID, notes: String = "", priority: Priority = .none,
                 localOnly: Bool = false) -> Card? {
        guard let board = board(boardID) else { return nil }
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let nextOrder = bottomSortOrder(in: boardID, column: columnID)
        var card = Card(boardID: boardID, columnID: columnID, title: trimmed, notes: notes,
                        priority: priority, sortOrder: nextOrder)
        if board.isLinear && localOnly { card.localOnly = true }
        card.dirty = Self.syncs(card, board)
        appendCardDirect(card)
        touched(board, syncing: card.dirty)
        return card
    }

    /// The card is kept in step with Linear: it's on a Linear board and not local-only.
    nonisolated static func syncs(_ card: Card, _ board: Board?) -> Bool {
        board?.isLinear == true && !card.isLocalOnly
    }

    /// "Create Linear Ticket": turn a local-only card on a Linear board into a synced one (one way). The next sync
    /// creates its issue. Returns false if the card isn't local-only on a Linear board.
    @discardableResult
    func createLinearTicket(for cardID: UUID) -> Bool {
        guard let i = live.cards.firstIndex(where: { $0.id == cardID }), live.cards[i].isLocalOnly,
              live.cards[i].linear == nil, !live.cards[i].pendingArchive,
              let b = board(live.cards[i].boardID), b.isLinear else { return false }
        live.cards[i].localOnly = nil
        live.cards[i].dirty = true
        live.cards[i].updatedAt = .now
        touched(b)
        return true
    }

    /// "Link Linear Ticket…": attach an existing Linear issue to a card that has none (`Card.canLinkLinearIssue`).
    /// Nothing is pushed to Linear in any case.
    ///
    /// - On a Linear board (typically a local-only card from a session started with "Create Linear ticket" off):
    ///   the card syncs with the issue from then on. See `LinearImport.linked` for what it takes from the issue; it's
    ///   left not dirty. Refuses, rather than merging, when another card on any board already syncs the issue (sync
    ///   matches cards by issue across boards).
    /// - On a personal board, with `moveTo` nil: the issue is attached as a reference, like an imported copy
    ///   (`LinearImport.referenced`); nothing syncs. Refuses only when another card on the same board already
    ///   refers to the issue; copies on other boards don't block.
    /// - With `moveTo` a Linear board (from a personal board): the card moves there (keeping its agent, see `moved`)
    ///   and links as on a Linear board. A personal copy of the issue elsewhere doesn't block; a synced one does.
    func linkLinearIssue(cardID: UUID, issue: LinearIssueDetail, useTicketTitle: Bool, moveTo targetID: UUID? = nil) throws {
        guard let i = live.cards.firstIndex(where: { $0.id == cardID }), !live.cards[i].pendingArchive else {
            throw LinearError(message: "That card no longer exists.")
        }
        guard let current = board(live.cards[i].boardID) else { throw LinearError(message: "That board no longer exists.") }
        var board = current
        if let targetID, targetID != current.id {
            guard let target = self.board(targetID) else { throw LinearError(message: "That board no longer exists.") }
            guard target.isLinear else {
                throw LinearError(message: "\"\(target.name)\" isn't a Linear board, so the card can't sync there.")
            }
            board = target
        }
        if live.cards.contains(where: { $0.id != cardID && $0.pendingArchive && $0.linear?.issueID == issue.id }) {
            throw LinearError(message: "\(issue.identifier) was just deleted here and is still being archived in Linear. "
                              + "Try again after the next sync.")
        }
        guard board.isLinear else {
            let referenced = try LinearImport.referenced(live.cards[i], to: issue, useTicketTitle: useTicketTitle)
            if let other = live.cards.first(where: { $0.id != cardID && $0.boardID == board.id && !$0.pendingArchive
                                                     && $0.linearIssue?.issueID == issue.id }) {
                throw LinearError(message: "\(issue.identifier) is already on this board (card \"\(other.title)\").")
            }
            live.cards[i] = referenced
            save()
            return
        }
        let moving = board.id == current.id ? live.cards[i]
            : try Self.moved(live.cards[i], from: current, to: board, cards: live.cards)
        let linked = try LinearImport.linked(moving, to: issue, board: board, useTicketTitle: useTicketTitle) {
            column in Self.topSortOrder(live.cards, boardID: board.id, columnID: column, excluding: cardID)
        }
        if let other = live.cards.first(where: { $0.id != cardID && $0.linear?.issueID == issue.id }) {
            if other.boardID == board.id {
                let here = board.id == current.id ? "this board" : "\"\(board.name)\""
                throw LinearError(message: "\(issue.identifier) is already on \(here) (card \"\(other.title)\").")
            }
            let name = self.board(other.boardID)?.name ?? "another board"
            throw LinearError(message: "\(issue.identifier) already syncs on \"\(name)\" (card \"\(other.title)\").")
        }
        live.cards[i] = linked
        save()
    }

    /// The Linear board that would sync `issue`: one of its team, and of its project when the board is limited to
    /// one. A board limited to the issue's project wins over a team-wide one; otherwise the first in `boards` order.
    nonisolated static func syncingBoard(for issue: LinearIssueDetail, in boards: [Board]) -> Board? {
        let matching = boards.filter { b in b.linear.map { LinearImport.scopeProblem(issue, $0) == nil } ?? false }
        return matching.first { $0.linear?.projectID != nil } ?? matching.first
    }

    func syncingBoard(for issue: LinearIssueDetail) -> Board? { Self.syncingBoard(for: issue, in: boards) }

    /// A card (other than `except`) that syncs with the Linear issue `issueID`.
    func cardSyncing(issueID: String, except: UUID? = nil) -> Card? {
        live.cards.first { $0.id != except && $0.linear?.issueID == issueID }
    }

    /// `card` moved from board `from` to board `to`, into the column with the same role (else To Do, else the first
    /// shown), at its top. Everything else stays: agent, notes, labels, PR labels, auto-move and so on. Its agent
    /// keeps working in the T3 project it was started in: a card that used the old board's project gets that
    /// project as its own. On a Linear board it arrives local-only and not dirty, so the move alone never creates an
    /// issue (linking clears that). Refuses a card that syncs with an issue (sync owns it) or is being deleted.
    nonisolated static func moved(_ card: Card, from: Board, to: Board, cards: [Card]) throws -> Card {
        guard card.boardID == from.id, from.id != to.id else { return card }
        if card.pendingArchive { throw LinearError(message: "That card is being deleted.") }
        if let l = card.linear {
            throw LinearError(message: "This card syncs with \(l.identifier) on \"\(from.name)\", so it can't move to another board.")
        }
        let role = from.columns.first { $0.id == card.columnID }?.role
        let shown = to.columns.filter { !$0.hidden }
        guard let column = (role.flatMap { r in shown.first { $0.role == r } } ?? to.column(for: .todo)
                            ?? shown.first ?? to.columns.first)?.id else {
            throw LinearError(message: "Board \"\(to.name)\" has no columns yet.")
        }
        var c = card
        if c.agent?.effectiveRuntime == .rex {
            if c.rex == nil, let old = from.rex, old.repoPath != to.rex?.repoPath { c.rex = old }
        } else if c.t3 == nil, c.agent != nil, let old = from.t3, old.projectID != to.t3?.projectID {
            c.t3 = old
        }
        c.sortOrder = topSortOrder(cards, boardID: to.id, columnID: column, excluding: card.id)
        c.boardID = to.id
        c.columnID = column
        // Missions belong to a board: the card leaves the old board's mission.
        c.missionID = nil
        c.localOnly = to.isLinear ? true : nil
        c.dirty = false
        c.updatedAt = .now
        return c
    }

    /// "Move to Board": `card` moved from board `from` to board `to` (placement and what stays as in `moved`), and its
    /// Linear side follows:
    /// - To a Linear board, a card with an issue (synced, or only referenced) takes the issue along: it becomes a
    ///   synced card and the next push moves the issue to the board's team and project (`Card.rehome`). A card without
    ///   one gets a new ticket there: the next push creates it, in the board's team and project.
    /// - To a personal board, a synced card keeps its issue as a reference (`importedFrom`) and stops syncing; the
    ///   issue itself stays where it is in Linear.
    /// Refuses a card whose issue another card already syncs, and a card that is being deleted.
    nonisolated static func movedToBoard(_ card: Card, from: Board, to: Board, cards: [Card]) throws -> Card {
        guard card.boardID == from.id, from.id != to.id else { return card }
        let issue = card.linear ?? card.importedFrom
        if let issue, to.isLinear,
           let other = cards.first(where: { $0.id != card.id && $0.linear?.issueID == issue.issueID }) {
            throw LinearError(message: "\(issue.identifier) already syncs on another board (card \"\(other.title)\").")
        }
        var base = card
        base.linear = nil
        var c = try moved(base, from: from, to: to, cards: cards)
        c.parentCardID = nil
        guard to.isLinear else {
            c.importedFrom = issue
            c.rehome = nil
            return c
        }
        c.localOnly = nil
        c.dirty = true
        guard let issue else { return c }
        c.linear = issue
        // The old board's milestone isn't this board's: forget it (the next pull reads what Linear says).
        c.linear?.milestoneID = nil
        c.importedFrom = nil
        // The issue changes team when the boards' teams differ; then the old project can't stay unless the new board has one.
        let teamChanges = from.linear.map { $0.teamID != to.linear?.teamID } ?? false
        c.rehome = CardRehome(fromBoardID: card.rehome?.fromBoardID ?? from.id,
                              fromColumnID: card.rehome?.fromColumnID ?? card.columnID,
                              clearProject: teamChanges && to.linear?.projectID == nil)
        return c
    }

    /// Moves a card to another board (see `movedToBoard`). Throws a user-facing message when it can't.
    func moveCard(_ cardID: UUID, toBoard targetID: UUID) throws {
        guard let i = live.cards.firstIndex(where: { $0.id == cardID }) else {
            throw LinearError(message: "That card no longer exists.")
        }
        guard let from = board(live.cards[i].boardID), let to = board(targetID) else {
            throw LinearError(message: "That board no longer exists.")
        }
        guard from.id != to.id else { return }
        live.cards[i] = try Self.movedToBoard(live.cards[i], from: from, to: to, cards: live.cards)
        touched(to, syncing: live.cards[i].dirty)
    }

    /// Remember the New T3 Session / Import T3 Session "Create Linear ticket" choice for a Linear board.
    func setCreateTicketForSessions(_ on: Bool, for boardID: UUID) {
        guard let i = live.boards.firstIndex(where: { $0.id == boardID }), live.boards[i].isLinear,
              live.boards[i].createsTicketsForSessions != on else { return }
        live.boards[i].createTicketForSessions = on ? nil : false
        save()
    }

    /// Replace a card with an edited copy (from the detail view).
    func updateCard(_ card: Card) {
        guard let i = cardIndex(for: card.id) else { return }
        let old = storage.cards[i]
        var c = card
        // Only addCard and createLinearTicket set this: a stale copy must not make a synced card local again.
        c.localOnly = old.localOnly
        let contentChanged = old.title != c.title || old.notes != c.notes || old.priority != c.priority
            || old.dueDate != c.dueDate || old.columnID != c.columnID
        if old.columnID != c.columnID {
            c.sortOrder = topSortOrder(in: c.boardID, column: c.columnID, excluding: c.id)
        }
        let b = board(c.boardID)
        if contentChanged {
            c.updatedAt = .now
            if Self.syncs(c, b) { c.dirty = true }
        }
        writeCard(at: i) { $0 = c }
        if contentChanged, let b { touched(b, syncing: c.dirty) } else { save() }
    }

    /// Sets a card's title from a one-line field: pasted line breaks become spaces, and an empty title is ignored.
    func renameCard(_ id: UUID, to title: String) {
        guard let title = Self.cleanName(title), var c = card(id), c.title != title else { return }
        c.title = title
        updateCard(c)
    }

    /// Move a card to a column. A card entering a different column goes to its top (the latest arrival first),
    /// unless `dropped`: a drag and drop places it before `beforeCardID` (or at the end), where the user dropped it.
    /// Within the same column it's always placed before `beforeCardID` (or at the end).
    /// `byUser`: the user moved it by hand (drag and drop, "Move to", the card panel's status). Taking a card with
    /// an agent out of Done/Canceled that way turns its auto-move off, so the agent doesn't pull it back to Done.
    /// Auto-moves, Linear pulls and MCP moves leave that alone.
    func moveCard(_ cardID: UUID, toColumn columnID: UUID, before beforeCardID: UUID? = nil,
                  byUser: Bool = false, dropped: Bool = false, by: String? = nil) {
        guard let i = cardIndex(for: cardID) else { return }
        let boardID = storage.cards[i].boardID
        let fromColumn = storage.cards[i].columnID
        let cardBoard = self.board(boardID)
        // Only this card and, when it's placed among them, its new column's cards change: published as such
        // (`writeCards`), not by diffing every card.
        let placing = fromColumn == columnID || dropped
        var indices: Set<Int> = [i]
        var orderedColumnIndices: [Int] = []
        if placing {
            let colIDs = cachedColumnCardIDs(in: boardID, column: columnID)
            orderedColumnIndices.reserveCapacity(colIDs.count)
            for id in colIDs {
                if let j = cardIndexByID[id] {
                    indices.insert(j)
                    if j != i { orderedColumnIndices.append(j) }
                }
            }
        }
        let targetTopOrder = placing ? 0 : topSortOrder(in: boardID, column: columnID, excluding: cardID)
        var syncs = false
        writeCards(at: indices) { cards in
            if !placing {
                cards[i].sortOrder = targetTopOrder
            } else {
                orderedColumnIndices.sort {
                    let a = cards[$0].sortOrder, b = cards[$1].sortOrder
                    return a != b ? a < b : $0 < $1
                }
                let insertAt = beforeCardID.flatMap { bid in orderedColumnIndices.firstIndex { cards[$0].id == bid } }
                    ?? orderedColumnIndices.count
                orderedColumnIndices.insert(i, at: insertAt)
                for (n, idx) in orderedColumnIndices.enumerated() {
                    cards[idx].sortOrder = Double(n)
                }
            }
            guard fromColumn != columnID else { return }
            cards[i].columnID = columnID
            cards[i].updatedAt = .now
            if let b = cardBoard {
                Self.noteMove(&cards[i], from: fromColumn, board: b, by: by ?? (byUser ? "you" : "Clawban"))
            }
            // The move is pushed to Linear, so Linear will agree with the card again.
            cards[i].linear?.pinnedStateID = nil
            if byUser, let b = cardBoard { Self.stopAutoMoveIfReopened(&cards[i], from: fromColumn, board: b) }
            syncs = Self.syncs(cards[i], cardBoard)
            if syncs { cards[i].dirty = true }
        }
        guard fromColumn != columnID else { save(); return }
        if let b = cardBoard { touched(b, syncing: syncs) }
        if !syncs, let b = cardBoard, !b.isLinear, storage.cards[i].linear == nil, let ref = storage.cards[i].importedFrom,
           let column = b.columns.first(where: { $0.id == columnID }) {
            onReferencedIssueMoved?(ref, column.role, column.name)
        }
    }

    /// A sortOrder that puts a card at the top of `columnID` (cards sort ascending).
    nonisolated static func topSortOrder(_ cards: [Card], boardID: UUID, columnID: UUID, excluding: UUID? = nil) -> Double {
        let orders = cards.lazy.filter { $0.boardID == boardID && $0.columnID == columnID && $0.id != excluding }.map(\.sortOrder)
        return (orders.min() ?? 1) - 1
    }

    /// The user took a card with an agent out of Done/Canceled into an open column: stop auto-moving it.
    nonisolated static func stopAutoMoveIfReopened(_ card: inout Card, from oldColumn: UUID, board: Board) {
        guard card.agent != nil, card.movesWithAgent, board.isClosedColumn(oldColumn),
              !board.isClosedColumn(card.columnID) else { return }
        card.autoMove = false
        card.autoMoveOffByMove = true
    }

    /// A card reopened out of Done (its thread was unsettled): auto-move turns off, so only the user puts it back in Done.
    func stopAutoMoveAfterReopen(cardID: UUID) {
        guard let i = cardIndex(for: cardID) else { return }
        writeCard(at: i) { $0.autoMove = false; $0.autoMoveOffByMove = true }
        save()
    }

    /// The card's "Auto-move with agent" toggle. On follows the board again.
    func setAutoMove(_ on: Bool, cardID: UUID) {
        guard let i = live.cards.firstIndex(where: { $0.id == cardID }) else { return }
        live.cards[i].autoMove = on ? nil : false
        live.cards[i].autoMoveOffByMove = nil
        // Turned back on: follow Linear again, catching up with a status change made while pinned.
        if on, let stateID = live.cards[i].linear?.pinnedStateID {
            live.cards[i].linear?.pinnedStateID = nil
            let card = live.cards[i]
            if let col = board(card.boardID)?.columns.first(where: { $0.linearStateID == stateID }), col.id != card.columnID {
                save()
                moveCard(cardID, toColumn: col.id, by: "turning auto-move back on (follows Linear)")
                return
            }
        }
        save()
    }

    /// Toggles `mateHandsOff` atomically behind the centralized per-card automation gate (`CardAutomationGate`).
    /// When turning hands-off ON, clears ONLY this card's pending PR watches and queued nudges/messages (leaving
    /// unrelated watches and cards undisturbed) and appends an audit line to `moves.log`.
    func setHandsOff(_ on: Bool, cardID: UUID) {
        guard let i = cardIndex(for: cardID) else { return }
        let before = storage.cards[i]
        guard before.isHandsOff != on else { return }

        let boardID = before.boardID
        let boardName = board(boardID)?.name ?? "Unknown board"
        let cardPRURLs: Set<String> = Set(
            (before.agent?.pullRequests ?? []).flatMap { pr -> [String] in
                var urls = [pr.url]
                if let canonical = PRWatches.canonicalURL(pr.url, repo: nil, known: []) { urls.append(canonical) }
                return urls
            }
        )

        var clearedWatches = 0
        batch {
            writeCard(at: i) { card in
                card.mateHandsOff = on ? true : nil
                if on {
                    card.agent?.nudge = nil
                }
            }
            if on {
                updatePRWatches(boardID: boardID) { list in
                    let beforeCount = list.count
                    list.removeAll { watch in
                        if let watchCardID = watch.cardID { return watchCardID == cardID }
                        return !cardPRURLs.isEmpty && cardPRURLs.contains(watch.url)
                    }
                    clearedWatches = beforeCount - list.count
                }
            }
        }

        let suppressedQueued = on ? (onHandsOffEnabled?(cardID) ?? 0) : 0
        let updated = card(cardID) ?? before
        CardAutomationGate.logHandsOffChange(
            card: updated,
            boardName: boardName,
            enabled: on,
            clearedWatches: clearedWatches,
            clearedOutboxLines: suppressedQueued
        )
    }

    /// The column Linear has a pinned card in, when that differs from where the card sits.
    func pinnedLinearColumn(_ card: Card) -> BoardColumn? { Self.pinnedLinearColumn(card, board(card.boardID)) }

    nonisolated static func pinnedLinearColumn(_ card: Card, _ board: Board?) -> BoardColumn? {
        guard card.autoMove == false, let stateID = card.linear?.pinnedStateID,
              let col = board?.columns.first(where: { $0.linearStateID == stateID }),
              col.id != card.columnID else { return nil }
        return col
    }

    func moveCard(_ cardID: UUID, toRole role: ColumnRole, by: String? = nil) {
        guard let c = card(cardID), let b = board(c.boardID), let col = b.column(for: role),
              col.id != c.columnID else { return }
        moveCard(cardID, toColumn: col.id, by: by)
    }

    /// Record `card`'s move from `oldColumn` to its current column, on the card and in moves.log.
    nonisolated static func noteMove(_ card: inout Card, from oldColumn: UUID, board: Board, by: String) {
        guard oldColumn != card.columnID else { return }
        func name(_ id: UUID) -> String { board.columns.first { $0.id == id }?.name ?? "?" }
        let move = CardMove(from: name(oldColumn), to: name(card.columnID), by: by)
        card.lastMove = move
        let label = card.linear?.identifier ?? "“\(card.title.prefix(60))”"
        LinearSync.log("\(board.name): \(label) \(move.from) → \(move.to) by \(by)", file: "moves.log")
    }

    func deleteCard(_ id: UUID) {
        guard let i = cardIndex(for: id) else { return }
        // A ticket the user removes from a Due Today board stays off it when new tickets are topped up.
        if let issueID = storage.cards[i].linearIssue?.issueID,
           let bi = boardIndex(for: storage.cards[i].boardID), storage.boards[bi].dueToday != nil {
            var ids = live.boards[bi].dueToday?.dismissedIssueIDs ?? []
            if !ids.contains(issueID) { ids.append(issueID); live.boards[bi].dueToday?.dismissedIssueIDs = ids }
        }
        if storage.cards[i].linear != nil && !storage.cards[i].isLocalOnly {
            // Keep a tombstone until the sync engine archives the issue in Linear.
            writeCard(at: i) { $0.pendingArchive = true }
            onLocalLinearChange?()
        } else {
            live.cards.remove(at: i)
        }
        if selectedCardID == id { selectedCardID = nil }
        save()
    }

    /// Add a fetched Linear issue as a card on `boardID` (in `columnID`, else To Do; on a Linear board, the issue
    /// state's column) and select it. If the issue is already on the board, selects that card instead.
    /// Not marked dirty: the card matches Linear as fetched.
    @discardableResult
    func importLinearIssue(_ issue: LinearIssueDetail, boardID: UUID, columnID: UUID? = nil) throws -> LinearImport.Outcome {
        guard let board = board(boardID) else { throw LinearError(message: "That board no longer exists.") }
        if let existing = live.cards.first(where: { $0.boardID == boardID && !$0.pendingArchive
                                                    && $0.linearIssue?.issueID == issue.id }) {
            selectedCardID = existing.id
            return .existing(existing)
        }
        if live.cards.contains(where: { $0.pendingArchive && $0.linear?.issueID == issue.id }) {
            throw LinearError(message: "\(issue.identifier) was just deleted here and is still being archived in Linear. "
                              + "Try again after the next sync.")
        }
        if board.isLinear, let other = live.cards.first(where: { $0.linear?.issueID == issue.id }) {
            // Sync matches synced cards by issue across boards, so a second synced copy would fight the first.
            let name = self.board(other.boardID)?.name ?? "another board"
            throw LinearError(message: "\(issue.identifier) already syncs on \"\(name)\". Import it onto a personal board instead.")
        }
        let target = columnID ?? board.column(for: .todo)?.id
        let order = target.map { bottomSortOrder(in: boardID, column: $0) } ?? 0
        var card = try LinearImport.card(from: issue, board: board, columnID: columnID, sortOrder: order)
        if card.columnID != target {
            // Landed in another column (the issue state's): put it at the end of that one.
            card.sortOrder = bottomSortOrder(in: boardID, column: card.columnID)
        }
        appendCardDirect(card)
        selectedCardID = card.id
        save()
        return .added(card)
    }

    // MARK: Agent projects

    /// The T3 project a card's agent runs in: the card's own, else the board's.
    nonisolated static func effectiveT3(_ card: Card, _ board: Board?) -> T3Link? { card.t3 ?? board?.t3 }

    func t3(for card: Card) -> T3Link? { Self.effectiveT3(card, board(card.boardID)) }

    /// The Rex workspace a card's agent runs in: the card's own, else the board's.
    nonisolated static func effectiveRex(_ card: Card, _ board: Board?) -> RexWorkspaceLink? { card.rex ?? board?.rex }

    func rex(for card: Card) -> RexWorkspaceLink? { Self.effectiveRex(card, board(card.boardID)) }

    /// The git/workspace root for a card across both T3 and Rex runtimes.
    nonisolated static func effectiveWorkspaceRoot(_ card: Card, _ board: Board?) -> String? {
        let runtime = card.agent?.effectiveRuntime ?? card.effectiveRuntime ?? board?.effectiveRuntime ?? .t3
        switch runtime {
        case .rex:
            return effectiveRex(card, board)?.repoPath ?? effectiveT3(card, board)?.workspaceRoot
        case .t3:
            return effectiveT3(card, board)?.workspaceRoot ?? effectiveRex(card, board)?.repoPath
        }
    }

    func effectiveWorkspaceRoot(for card: Card) -> String? { Self.effectiveWorkspaceRoot(card, board(card.boardID)) }

    /// Whether auto-move with agent progress is enabled for this card's active workspace (T3 or Rex).
    nonisolated static func effectiveAutoMoveCards(_ card: Card, _ board: Board?) -> Bool {
        let runtime = card.agent?.effectiveRuntime ?? card.effectiveRuntime ?? board?.effectiveRuntime ?? .t3
        switch runtime {
        case .rex: return effectiveRex(card, board)?.autoMoveCards ?? false
        case .t3: return effectiveT3(card, board)?.autoMoveCards ?? false
        }
    }

    func effectiveAutoMoveCards(for card: Card) -> Bool { Self.effectiveAutoMoveCards(card, board(card.boardID)) }

    /// Whether clean finish without a PR moves the card to In Review (T3 or Rex).
    nonisolated static func effectiveMovesToReviewOnFinish(_ card: Card, _ board: Board?) -> Bool {
        let runtime = card.agent?.effectiveRuntime ?? card.effectiveRuntime ?? board?.effectiveRuntime ?? .t3
        switch runtime {
        case .rex:
            return effectiveRex(card, board)?.movesToReviewOnFinish == true
                || board?.rex?.movesToReviewOnFinish == true
        case .t3:
            return effectiveT3(card, board)?.movesToReviewOnFinish == true
                || board?.t3?.movesToReviewOnFinish == true
        }
    }

    func effectiveMovesToReviewOnFinish(for card: Card) -> Bool {
        Self.effectiveMovesToReviewOnFinish(card, board(card.boardID))
    }

    /// A quick task's card title: the prompt's first non-empty line, cut to `limit` characters.
    nonisolated static func quickTaskTitle(_ prompt: String, limit: Int = 80) -> String {
        let lines = prompt.split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
        // A pasted block opens with a bare ``` fence: that would show as three dots, so title from the first real line.
        let line = lines.first { $0.contains(where: \.isLetter) || $0.contains(where: \.isNumber) } ?? lines.first ?? ""
        guard line.count > limit else { return line }
        return String(line.prefix(limit - 1)).trimmingCharacters(in: .whitespaces) + "…"
    }

    /// The project a new quick task defaults to: the board's last one, else the board's, else the first.
    nonisolated static func quickTaskProjectID(board: Board, projects: [T3Project]) -> String? {
        let ids = Set(projects.map(\.id))
        return [board.lastTaskProjectID, board.t3?.projectID].compactMap { $0 }.first(where: ids.contains)
            ?? projects.first?.id
    }

    /// Add a one-off agent card for `prompt` to `columnID`, else the board's In Progress column (else its first
    /// To Do column). Its title follows the thread's title in T3.
    /// Doesn't start the agent. Remembers the project as the board's last quick-task project.
    /// On a Linear board the card becomes an issue unless `createLinearIssue` is false (nil: the board's
    /// remembered choice, see `Board.createsTicketsForSessions`); without one it's local-only.
    @discardableResult
    func addQuickTask(prompt: String, boardID: UUID, t3: T3Link, handsOff: Bool, columnID: UUID? = nil,
                      createLinearIssue: Bool? = nil) -> Card? {
        let trimmedNotes = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        let title = Self.quickTaskTitle(prompt).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty, let b = board(boardID),
              let column = b.columns.first(where: { $0.id == columnID })
                ?? b.column(for: .inProgress) ?? b.column(for: .todo) ?? b.columns.first else { return nil }
        let localOnly = !(createLinearIssue ?? b.createsTicketsForSessions)
        var card = Card(boardID: boardID, columnID: column.id, title: title, notes: trimmedNotes,
                        sortOrder: bottomSortOrder(in: boardID, column: column.id))
        if b.isLinear && localOnly { card.localOnly = true }
        card.dirty = Self.syncs(card, b)
        card.t3 = t3
        card.mateHandsOff = handsOff ? true : nil
        card.titleFollowsThread = true
        if trimmedNotes.hasPrefix("/") { card.allowSlashPassthrough = true }
        batch {
            live.cards.append(card)
            if let i = boardIndex(for: boardID) { live.boards[i].lastTaskProjectID = t3.projectID }
        }
        touched(b, syncing: card.dirty)
        return card
    }

    /// Add a one-off Rex agent card for `prompt`. Always sets `allowSlashPassthrough = true` on local creation
    /// so user-typed `/` skills pass through to the launched CLI.
    @discardableResult
    func addQuickTask(prompt: String, boardID: UUID, rex: RexWorkspaceLink, handsOff: Bool, columnID: UUID? = nil,
                      createLinearIssue: Bool? = nil) -> Card? {
        let trimmedNotes = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        let title = Self.quickTaskTitle(prompt).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty, let b = board(boardID),
              let column = b.columns.first(where: { $0.id == columnID })
                ?? b.column(for: .inProgress) ?? b.column(for: .todo) ?? b.columns.first else { return nil }
        let localOnly = !(createLinearIssue ?? b.createsTicketsForSessions)
        var card = Card(boardID: boardID, columnID: column.id, title: title, notes: trimmedNotes,
                        sortOrder: bottomSortOrder(in: boardID, column: column.id))
        if b.isLinear && localOnly { card.localOnly = true }
        card.dirty = Self.syncs(card, b)
        card.rex = rex
        card.mateHandsOff = handsOff ? true : nil
        card.allowSlashPassthrough = true
        batch {
            live.cards.append(card)
            if let i = boardIndex(for: boardID) { live.boards[i].lastTaskProjectID = rex.repoPath }
        }
        touched(b, syncing: card.dirty)
        return card
    }

    /// Imports an active Rex session/pane as a hands-off card. When `boardID` is nil (e.g. 0-board onboarding),
    /// creates or reuses a `"Rex Sessions"` personal board automatically.
    @discardableResult
    func importRexSession(
        sessionID: String,
        windowID: String,
        blockID: String,
        title: String,
        repoPath: String?,
        cli: RexCLIProvider = .claude,
        boardID: UUID? = nil,
        columnID: UUID? = nil,
        createLinearIssue: Bool? = nil
    ) throws -> Card {
        guard RexClient.isValidSessionID(sessionID) else {
            throw RexClient.ClientError.invalidRexID(sessionID)
        }
        guard RexClient.isValidWindowID(windowID) else {
            throw RexClient.ClientError.invalidRexID(windowID)
        }
        guard RexClient.isValidBlockID(blockID) else {
            throw RexClient.ClientError.invalidRexID(blockID)
        }
        let normalizedRepoPath: String?
        if let rawRepo = repoPath?.trimmingCharacters(in: .whitespacesAndNewlines), !rawRepo.isEmpty {
            guard RexClient.isSafeAbsolutePath(rawRepo) else {
                throw T3Error(message: "Repository path must be a valid absolute path.")
            }
            normalizedRepoPath = rawRepo
        } else {
            normalizedRepoPath = nil
        }

        // Deduplicate by (sessionID, blockID) across existing cards and board coordinators.
        if let existing = live.cards.first(where: { $0.agent?.rex?.sessionID == sessionID && $0.agent?.rex?.blockID == blockID }) {
            let bName = board(existing.boardID)?.name ?? "a board"
            throw T3Error(message: "That Rex pane is already on \"\(bName)\" (card \"\(existing.title)\").")
        }
        if let mateBoard = live.boards.first(where: {
            ($0.mate?.rex?.sessionID == sessionID && $0.mate?.rex?.blockID == blockID)
                || ($0.minion?.rex?.sessionID == sessionID && $0.minion?.rex?.blockID == blockID)
        }) {
            throw T3Error(message: "That Rex pane is already the captain/minion of \"\(mateBoard.name)\".")
        }

        let targetBoard: Board
        if let boardID, let existingBoard = board(boardID) {
            targetBoard = existingBoard
        } else if let existingRexBoard = live.boards.first(where: { $0.name == "Rex Sessions" && !$0.isLinear }) {
            targetBoard = existingRexBoard
        } else {
            let created = addBoard(Board(name: "Rex Sessions", symbol: "terminal", columns: Board.personalColumns()))
            targetBoard = created
        }

        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let cardTitle = cleanTitle.isEmpty ? "Rex session \(blockID)" : cleanTitle
        guard let column = targetBoard.columns.first(where: { $0.id == columnID })
                ?? targetBoard.column(for: .inProgress) ?? targetBoard.column(for: .todo) ?? targetBoard.columns.first else {
            throw T3Error(message: "Board \"\(targetBoard.name)\" has no columns yet.")
        }

        let localOnly = !(createLinearIssue ?? targetBoard.createsTicketsForSessions)
        var card = Card(boardID: targetBoard.id, columnID: column.id, title: cardTitle,
                        sortOrder: bottomSortOrder(in: targetBoard.id, column: column.id))
        if targetBoard.isLinear && localOnly { card.localOnly = true }
        card.dirty = Self.syncs(card, targetBoard)
        if let normalizedRepoPath {
            let repoTitle = URL(fileURLWithPath: normalizedRepoPath).lastPathComponent
            card.rex = RexWorkspaceLink(repoPath: normalizedRepoPath, repoTitle: repoTitle)
        }
        let agentID = "cb_\(SecureFileIO.randomHex(byteCount: 16))"
        card.agent = CardAgent(
            threadID: "rex:\(blockID)",
            status: .running,
            worktreePath: normalizedRepoPath,
            runtime: .rex,
            rex: RexAgentRef(
                agentID: agentID,
                sessionID: sessionID,
                windowID: windowID,
                blockID: blockID,
                cli: cli,
                model: nil,
                worktreeKind: .none
            )
        )
        card.mateHandsOff = true
        appendCardDirect(card)
        touched(targetBoard, syncing: card.dirty)
        selectedBoardID = targetBoard.id
        selectedCardID = card.id
        return card
    }

    /// Add a card for a thread the user started in T3 Code and select it: in `columnID`, else the column its state
    /// suggests (see `T3Import.column`). The card is hands-off (the session is the user's) and its title follows the
    /// thread. The thread isn't renamed or messaged. On a Linear board the card is new local work, like a quick task,
    /// and becomes an issue on the next sync unless `createLinearIssue` is false (nil: the board's remembered
    /// choice); then it's local-only. Throws if the thread is a board's captain or already on a card.
    @discardableResult
    func importT3Thread(_ thread: T3ThreadSummary, t3: T3Link, boardID: UUID, columnID: UUID? = nil,
                        createLinearIssue: Bool? = nil, handsOff: Bool = true) throws -> Card {
        guard let b = board(boardID) else { throw T3Error(message: "That board no longer exists.") }
        switch T3Import.claims(live)[T3Import.key(thread.id)] {
        case .mate(_, let name):
            throw T3Error(message: "That thread is the captain of \"\(name)\", so it can't be a card.")
        case .card(let cardID, _, let name):
            let title = card(cardID)?.title ?? "a card"
            throw T3Error(message: "That thread is already on \"\(name)\" (card \"\(title)\").")
        case nil: break
        }
        let title = T3Import.cardTitle(thread).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty, let column = T3Import.column(for: thread, board: b, columnID: columnID) else {
            throw T3Error(message: "Board \"\(b.name)\" has no columns yet.")
        }
        let localOnly = !(createLinearIssue ?? b.createsTicketsForSessions)
        var card = Card(boardID: boardID, columnID: column.id, title: title,
                        notes: T3Import.notes(thread), sortOrder: bottomSortOrder(in: boardID, column: column.id))
        if b.isLinear && localOnly { card.localOnly = true }
        card.dirty = Self.syncs(card, b)
        card.t3 = t3
        card.agent = T3Import.agent(for: thread)
        card.mateHandsOff = handsOff ? true : nil
        card.titleFollowsThread = true
        appendCardDirect(card)
        touched(b, syncing: card.dirty)
        selectedCardID = card.id
        return card
    }

    func setAgent(_ agent: CardAgent?, for cardID: UUID) {
        guard let i = cardIndex(for: cardID) else { return }
        writeCard(at: i) { card in
            if let old = card.agent, old.threadID != agent?.threadID, agent != nil {
                card.pastThreadIDs = ThreadSwitch.remember(old.threadID, in: card.pastThreadIDs, current: agent?.threadID)
            }
            card.agent = agent
        }
        save()
    }

    /// Save, and on a Linear board push soon (unless the change was to a local-only card: `syncing` false).
    private func touched(_ board: Board, syncing: Bool = true) {
        save()
        if board.isLinear && syncing { onLocalLinearChange?() }
    }

    // MARK: Sync engine access (no dirty marking)

    func syncMutate(_ body: (inout AppData) -> Void) {
        if batchDepth > 0 {
            body(&live)
            save()
            return
        }
        let old = storage
        var copy = storage
        body(&copy)
        let sameCards = old.cards.count == copy.cards.count && (old.cards.isEmpty || old.cards.withUnsafeBufferPointer { a in
            copy.cards.withUnsafeBufferPointer { b in a.baseAddress != nil && a.baseAddress == b.baseAddress }
        })
        let sameBoards = old.boards.count == copy.boards.count && (old.boards.isEmpty || old.boards.withUnsafeBufferPointer { a in
            copy.boards.withUnsafeBufferPointer { b in a.baseAddress != nil && a.baseAddress == b.baseAddress }
        })
        if sameCards && sameBoards && (old.sections ?? []) == (copy.sections ?? []) && old.version == copy.version {
            return
        }
        _$observationRegistrar.willSet(self, keyPath: \.data)
        storage = copy
        _$observationRegistrar.didSet(self, keyPath: \.data)
        publishChanges(from: old)
        save()
    }
}


enum CanvasError: LocalizedError {
    case noBoard, tooLarge, badID
    var errorDescription: String? {
        switch self {
        case .noBoard: "That board no longer exists."
        case .tooLarge: "The canvas HTML is over 2 MB. Make it smaller (no embedded images or fonts)."
        case .badID: "A canvas id is letters, digits and dashes only."
        }
    }
}
