import AppKit
import SwiftUI

/// The Bridge, in place of a board: everything waiting on the user across every open board (`Bridge`), answerable
/// here where a form for it exists, and one click from where it lives otherwise.
///
/// Renders as a 2-pane Linear Inbox when width >= `twoPaneThreshold` (720pt), collapsing cleanly to a single-column
/// triage feed below 720pt.
struct BridgeView: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @AppStorage(BridgeView.groupKey) private var groupByBoard = false
    /// The selected row ID. Auto-defaults to the first item and auto-advances when the selected item resolves.
    @State private var selection: String?
    /// Previous displayed item IDs so resolving the selected item advances cleanly to the next remaining neighbor.
    @State private var lastShownIDs: [String] = []
    @State private var detailHostView: NSView?
    @State private var cmdReturnMonitor: Any?
    @FocusState private var queueFocused: Bool
    @FocusState private var detailFocused: Bool

    static let groupKey = "clawban.bridgeGroupByBoard"
    /// Minimum container width to render the 2-pane Linear Inbox; below this falls back to a single-column feed.
    static let twoPaneThreshold: CGFloat = 720
    private static let singleColumnMaxWidth: CGFloat = 780

    /// Returns true when `width` can host the 2-pane Linear Inbox (`>= 720pt`).
    static func usesTwoPane(width: CGFloat) -> Bool {
        width >= twoPaneThreshold
    }

    /// Displayed item order matching the active grouping toggle (`Priority` vs `Board`).
    static func displayOrder(_ items: [Bridge.Item], groupByBoard: Bool) -> [Bridge.Item] {
        groupByBoard ? Bridge.byBoard(items).flatMap(\.items) : items
    }

    /// Resolves the active selection after any queue update:
    /// - Empty queue -> `nil`.
    /// - Current selection still present -> keep it.
    /// - Current selection resolved/removed -> advance to the next remaining item after its prior position
    ///   (or the nearest preceding remaining item if it was last).
    /// - Initial/no selection -> first item in `currentItems`.
    static func resolvedSelection(current: String?, previousOrder: [String], currentItems: [Bridge.Item]) -> String? {
        guard !currentItems.isEmpty else { return nil }
        let currentIDs = Set(currentItems.map(\.id))
        if let current, currentIDs.contains(current) {
            return current
        }
        if let current, let oldIndex = previousOrder.firstIndex(of: current) {
            if oldIndex + 1 < previousOrder.count {
                for candidate in previousOrder[(oldIndex + 1)...] where currentIDs.contains(candidate) {
                    return candidate
                }
            }
            if oldIndex > 0 {
                for candidate in previousOrder[..<oldIndex].reversed() where currentIDs.contains(candidate) {
                    return candidate
                }
            }
        }
        return currentItems.first?.id
    }

    var body: some View {
        let items = Bridge.items(in: store)
        let shown = Self.displayOrder(items, groupByBoard: groupByBoard)
        let shownIDs = shown.map(\.id)
        let effectiveSelection = selection.flatMap { id in shown.contains(where: { $0.id == id }) ? id : nil } ?? shown.first?.id
        let activeItem = effectiveSelection.flatMap { id in shown.first(where: { $0.id == id }) }

        VStack(spacing: 0) {
            header(items)
            if items.isEmpty {
                emptyState
            } else {
                GeometryReader { geo in
                    if Self.usesTwoPane(width: geo.size.width) {
                        twoPaneContent(
                            items: items,
                            shown: shown,
                            selectedID: effectiveSelection,
                            activeItem: activeItem,
                            totalWidth: geo.size.width
                        )
                    } else {
                        singleColumnContent(items: items, shown: shown, selectedID: effectiveSelection)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.canvas)
        .onChange(of: shownIDs, initial: true) { _, newIDs in
            let next = Self.resolvedSelection(current: selection, previousOrder: lastShownIDs, currentItems: shown)
            selection = next
            lastShownIDs = newIDs
        }
        .onAppear {
            queueFocused = true
            installCommandReturnMonitor()
        }
        .onDisappear {
            removeCommandReturnMonitor()
        }
    }

    // MARK: Header

    private func header(_ items: [Bridge.Item]) -> some View {
        let blocking = items.filter { $0.tier == .blocking }.count
        let review = items.count - blocking
        return WorkspaceHeader {
            HStack(spacing: 7) {
                Image(systemName: BridgeSidebarRow.symbol)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
                Text("The Bridge")
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                if items.isEmpty {
                    Text("·")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                    Text("Nothing needs you")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                } else {
                    if blocking > 0 {
                        Text("·")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                        Text("\(blocking) blocking")
                            .dsFont(.mono, weight: .semibold)
                            .foregroundStyle(Theme.amberText)
                    }
                    if review > 0 {
                        Text("·")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                        Text("\(review) review")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textDim)
                    }
                }
            }
        } trailing: {
            Picker("Order", selection: $groupByBoard) {
                Text("Priority").tag(false)
                Text("Board").tag(true)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .controlSize(.small)
            .fixedSize()
            .help("Priority: what blocks work first, then the longest wait. Board: the same, one board at a time.")
        }
    }

    private var emptyState: some View {
        ContentUnavailableView {
            Label("Nothing needs you", systemImage: "checkmark.circle")
                .dsFont(.title)
        } description: {
            Text("Decisions, questions and finished work from every board show up here.")
                .dsFont(.body)
                .foregroundStyle(Theme.textDim)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    // MARK: 2-Pane Linear Inbox (>= 720pt)

    private func twoPaneContent(
        items: [Bridge.Item],
        shown: [Bridge.Item],
        selectedID: String?,
        activeItem: Bridge.Item?,
        totalWidth: CGFloat
    ) -> some View {
        let queueWidth = min(310, max(280, totalWidth * 0.30))
        return HStack(spacing: 0) {
            queuePane(items: items, shown: shown, selectedID: selectedID)
                .frame(width: queueWidth)
            Rectangle()
                .fill(Theme.hairlineStrong)
                .frame(width: 1)
            detailPane(activeItem)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    /// Left queue list: compact hairline rows grouped by Priority or Board.
    /// `↑`/`↓` and `⏎` handlers are scoped strictly here so they never steal keystrokes from right-pane text fields.
    private func queuePane(items: [Bridge.Item], shown: [Bridge.Item], selectedID: String?) -> some View {
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        if groupByBoard {
                            ForEach(Bridge.byBoard(items)) { group in
                                queueSectionHeader(group.boardName, count: group.items.count)
                                ForEach(group.items) { item in
                                    BridgeQueueRow(
                                        item: item,
                                        showsBoard: false,
                                        isSelected: selectedID == item.id
                                    ) {
                                        selection = item.id
                                        queueFocused = true
                                    }
                                    .id(item.id)
                                }
                            }
                        } else {
                            ForEach(Bridge.Tier.allCases, id: \.self) { tier in
                                let rows = items.filter { $0.tier == tier }
                                if !rows.isEmpty {
                                    queueSectionHeader(tier.title, count: rows.count)
                                    ForEach(rows) { item in
                                        BridgeQueueRow(
                                            item: item,
                                            showsBoard: true,
                                            isSelected: selectedID == item.id
                                        ) {
                                            selection = item.id
                                            queueFocused = true
                                        }
                                        .id(item.id)
                                    }
                                }
                            }
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.top, 6)
                    .padding(.bottom, 16)
                }
                .onChange(of: selectedID) { _, id in
                    guard let id else { return }
                    withAnimation(Theme.snappy) { proxy.scrollTo(id) }
                }
            }
            Rectangle().fill(Theme.hairline).frame(height: 1)
            HStack(spacing: 8) {
                Text("↑↓ select")
                Text("·")
                Text("⏎ focus form")
                Text("·")
                Text("⌘⏎ submit")
                Spacer(minLength: 0)
            }
            .dsFont(.micro)
            .foregroundStyle(Theme.textFaint)
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
        }
        .background(Theme.canvas)
        .focusable()
        .focusEffectDisabled()
        .focused($queueFocused)
        .onKeyPress(.downArrow) { move(shown, forward: true) }
        .onKeyPress(.upArrow) { move(shown, forward: false) }
        .onKeyPress(keys: [.return]) { press in
            guard !isEditingTextInput() else { return .ignored }
            if press.modifiers.contains(.command) {
                if let item = shown.first(where: { $0.id == selectedID }) {
                    submitSelectedItem(item)
                    return .handled
                }
                return .ignored
            }
            focusRightPane()
            return .handled
        }
    }

    private func queueSectionHeader(_ title: String, count: Int) -> some View {
        HStack(spacing: 5) {
            Text(title.uppercased())
                .dsFont(.micro)
                .tracking(0.5)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(1)
            Text("\(count)")
                .dsFont(.micro, tabular: true)
                .foregroundStyle(Theme.textFaint)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 8)
        .padding(.top, 10)
        .padding(.bottom, 3)
    }

    private func detailPane(_ item: Bridge.Item?) -> some View {
        ZStack {
            BridgeRightPaneAnchor(hostView: $detailHostView)
                .frame(width: 0, height: 0)
                .allowsHitTesting(false)
            if let item {
                ScrollView {
                    BridgeDetailPane(item: item)
                        .id(item.id)
                        .padding(.horizontal, 24)
                        .padding(.vertical, 18)
                        .frame(maxWidth: 720, alignment: .leading)
                        .frame(maxWidth: .infinity)
                }
            } else {
                ContentUnavailableView("Select an item", systemImage: "tray")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(Theme.column)
        .focusable()
        .focusEffectDisabled()
        .focused($detailFocused)
    }

    // MARK: Single-Column Fallback (< 720pt)

    private func singleColumnContent(items: [Bridge.Item], shown: [Bridge.Item], selectedID: String?) -> some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if groupByBoard {
                        ForEach(Bridge.byBoard(items)) { group in
                            singleColumnSectionHeader(group.boardName, count: group.items.count)
                            ForEach(group.items) { item in
                                BridgeRow(item: item, showsBoard: false, isSelected: selectedID == item.id)
                                    .id(item.id)
                                    .onTapGesture { selection = item.id }
                            }
                        }
                    } else {
                        ForEach(Bridge.Tier.allCases, id: \.self) { tier in
                            let rows = items.filter { $0.tier == tier }
                            if !rows.isEmpty {
                                singleColumnSectionHeader(tier.title, count: rows.count)
                                ForEach(rows) { item in
                                    BridgeRow(item: item, showsBoard: true, isSelected: selectedID == item.id)
                                        .id(item.id)
                                        .onTapGesture { selection = item.id }
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .padding(.bottom, 24)
                .frame(maxWidth: Self.singleColumnMaxWidth)
                .frame(maxWidth: .infinity)
            }
            .onChange(of: selectedID) { _, id in
                guard let id else { return }
                withAnimation(Theme.snappy) { proxy.scrollTo(id) }
            }
        }
        .background(Theme.canvas)
        .focusable()
        .focusEffectDisabled()
        .focused($queueFocused)
        .onKeyPress(.downArrow) { move(shown, forward: true) }
        .onKeyPress(.upArrow) { move(shown, forward: false) }
        .onKeyPress(.return) {
            guard !isEditingTextInput() else { return .ignored }
            guard let item = shown.first(where: { $0.id == selectedID }) else { return .ignored }
            BridgeRow.open(item, store: store)
            return .handled
        }
    }

    private func singleColumnSectionHeader(_ title: String, count: Int) -> some View {
        HStack(spacing: 6) {
            Text(title.uppercased())
                .dsFont(.micro)
                .tracking(0.5)
                .foregroundStyle(Theme.textFaint)
            Text("\(count)")
                .dsFont(.micro, tabular: true)
                .foregroundStyle(Theme.textFaint)
        }
        .padding(.top, 10)
        .padding(.bottom, 2)
    }

    // MARK: Keyboard Navigation & Form Focus

    private func isEditingTextInput() -> Bool {
        guard let responder = NSApp.keyWindow?.firstResponder else { return false }
        return responder is NSTextView || responder is NSTextField
    }

    private func move(_ shown: [Bridge.Item], forward: Bool) -> KeyPress.Result {
        guard !isEditingTextInput() else { return .ignored }
        guard let next = Bridge.step(from: selection, in: shown, forward: forward) else { return .ignored }
        selection = next
        return .handled
    }

    /// Moves focus into the right pane's first editable text field (if any), else focuses the right pane container.
    private func focusRightPane() {
        if let root = detailHostView?.superview,
           let window = root.window,
           let field = Self.findFirstEditableTextField(in: root) {
            window.makeFirstResponder(field)
            return
        }
        detailFocused = true
    }

    private func installCommandReturnMonitor() {
        removeCommandReturnMonitor()
        cmdReturnMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [self] event in
            let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
            guard mods == .command,
                  (event.keyCode == 36 || event.keyCode == 76),
                  event.window?.isKeyWindow == true,
                  event.window?.attachedSheet == nil
            else { return event }

            // If editing a TextField inside the Bridge detail pane, trigger its SwiftUI `.onSubmit`.
            if let root = detailHostView?.superview,
               let responder = event.window?.firstResponder as? NSView,
               responder.isDescendant(of: root),
               (responder is NSTextView || responder is NSTextField) {
                if responder.tryToPerform(#selector(NSResponder.insertNewline(_:)), with: nil) {
                    return nil
                }
            }

            // Otherwise, if Bridge owns focus, run the active item's primary submit/open action.
            if queueFocused || detailFocused {
                let items = Bridge.items(in: store)
                let shown = Self.displayOrder(items, groupByBoard: groupByBoard)
                if let item = shown.first(where: { $0.id == selection }) ?? shown.first {
                    submitSelectedItem(item)
                    return nil
                }
            }
            return event
        }
    }

    private func removeCommandReturnMonitor() {
        if let monitor = cmdReturnMonitor {
            NSEvent.removeMonitor(monitor)
            cmdReturnMonitor = nil
        }
    }

    private func submitSelectedItem(_ item: Bridge.Item) {
        switch item.kind {
        case .card(let cardID, _, _, _):
            BridgeRow.openCard(cardID, store: store)
        case .missionContinue(let ask):
            if let message = store.continueMission(ask.mission.id, boardID: item.boardID, startingCardIDs: agents.startingCardIDs) {
                let store = store, boardID = item.boardID, missionID = ask.mission.id
                Task { @MainActor in
                    await MissionMates.send(message, missionID: missionID, boardID: boardID, store: store, fallback: { text in
                        guard let mate = await MainActor.run(body: { store.board(boardID)?.mate }) else { return }
                        try? await MissionMates.defaultSender(mate, text, false)
                    })
                }
            }
        case .agentRequest, .missionQuestion, .inbox:
            focusRightPane()
        }
    }

    private static func findFirstEditableTextField(in root: NSView) -> NSTextField? {
        if let tf = root as? NSTextField, tf.isEditable, tf.isEnabled, !tf.isHiddenOrHasHiddenAncestor {
            return tf
        }
        for sub in root.subviews {
            if let found = findFirstEditableTextField(in: sub) {
                return found
            }
        }
        return nil
    }
}

/// Captures a reference to the right detail pane's enclosing `NSView` so `⏎` can focus the active form field directly.
private struct BridgeRightPaneAnchor: NSViewRepresentable {
    @Binding var hostView: NSView?

    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async { hostView = view }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        if hostView !== nsView {
            DispatchQueue.main.async { hostView = nsView }
        }
    }
}

// MARK: Left Queue Row (2-Pane Inbox)

private struct BridgeQueueRow: View {
    var item: Bridge.Item
    var showsBoard: Bool
    var isSelected: Bool
    var select: () -> Void
    @State private var hovering = false

    private var statusColor: Color {
        switch item.kind {
        case .card(_, _, let need, _):
            need.failed ? Theme.red : Theme.amber
        case .agentRequest, .missionQuestion, .missionContinue, .inbox:
            Theme.amber
        }
    }

    private var titleText: String {
        switch item.kind {
        case .agentRequest(let w): w.cardTitle
        case .missionQuestion(let ask): ask.question.question
        case .missionContinue(let ask): ask.mission.title
        case .inbox(let inbox): inbox.displaySummary
        case .card(_, let title, _, _): title
        }
    }

    private var subtitleText: String {
        let kindText: String = switch item.kind {
        case .agentRequest(let w): w.kind?.headline ?? "Agent waiting"
        case .missionQuestion(let ask): "D\(ask.mission.nextDecisionNumber) · \(ask.mission.title)"
        case .missionContinue(let ask):
            ask.isMultiStage ? "Continue Wave \(ask.wave)" : "Continue \(Mission.stageTag(ask.stageIndex))"
        case .inbox(let inbox): inbox.kind.label
        case .card(_, _, let need, _): need.headline
        }
        if showsBoard {
            return "\(item.boardName) · \(kindText)"
        }
        return kindText
    }

    var body: some View {
        Button(action: select) {
            HStack(alignment: .top, spacing: 8) {
                StatusDot(color: statusColor, size: 7)
                    .padding(.top, 5)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(titleText)
                            .dsFont(.body, weight: isSelected ? .semibold : .medium)
                            .foregroundStyle(Theme.text)
                            .lineLimit(1)
                        Spacer(minLength: 4)
                        if let since = item.since {
                            Text(InboxActions.duration(Date.now.timeIntervalSince(since)))
                                .dsFont(.micro, tabular: true)
                                .foregroundStyle(Theme.textFaint)
                                .fixedSize()
                        }
                    }
                    Text(subtitleText)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                        .lineLimit(1)
                }
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 7)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: DS.Radius.md)
                    .fill(isSelected ? Theme.selectionFill : (hovering ? Theme.cardHover.opacity(0.65) : .clear))
            )
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.md)
                    .strokeBorder(isSelected ? Theme.selectionBorder : .clear, lineWidth: 1)
            )
            .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

// MARK: Right Detail Pane (2-Pane Inbox)

private struct BridgeDetailPane: View {
    var item: Bridge.Item
    @Environment(AppStore.self) private var store

    /// `.card`, `.missionQuestion`, and `.missionContinue` each provide their own single navigation/open action inside
    /// the card body, so the top breadcrumb omits a duplicate open link for those kinds.
    private var showsHeaderOpenAction: Bool {
        switch item.kind {
        case .agentRequest, .inbox: true
        case .card, .missionQuestion, .missionContinue: false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            breadcrumb
            detailBody
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var breadcrumb: some View {
        HStack(spacing: 8) {
            if let board = store.board(item.boardID) {
                Button { BridgeRow.showBoard(item.boardID, store: store) } label: {
                    HStack(spacing: 5) {
                        BoardIconView(board: board, size: 12)
                        Text(item.boardName).lineLimit(1)
                    }
                    .dsFont(.meta, weight: .medium)
                    .foregroundStyle(Theme.textDim)
                }
                .buttonStyle(.plain)
                .help("Show the board")
            }
            Text(item.tier == .blocking ? "Blocking" : "Review")
                .dsFont(.micro)
                .foregroundStyle(item.tier == .blocking ? Theme.amberText : Theme.textDim)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(
                    (item.tier == .blocking ? Theme.amber : Theme.ink).opacity(Theme.isDark ? 0.12 : 0.10),
                    in: RoundedRectangle(cornerRadius: DS.Radius.sm)
                )
            if let since = item.since {
                Text("waiting \(InboxActions.duration(Date.now.timeIntervalSince(since)))")
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textFaint)
            }
            Spacer(minLength: 4)
            if showsHeaderOpenAction {
                Button { BridgeRow.open(item, store: store) } label: {
                    HStack(spacing: 4) {
                        Text(BridgeRow.openLabel(item))
                        Image(systemName: "arrow.right")
                            .dsFont(.micro)
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary))
                .help("Go to where this lives. Back (⌘[) or ⇧⌘B returns to the Bridge.")
            }
        }
    }

    @ViewBuilder
    private var detailBody: some View {
        switch item.kind {
        case .agentRequest(let waiting):
            WaitingAgentRow(agent: waiting, maxHeight: 480)
        case .missionQuestion(let ask):
            if let board = store.board(item.boardID) {
                let missionID = ask.mission.id
                DecisionCard(
                    board: board,
                    mission: ask.mission,
                    question: ask.question,
                    queueBadge: ask.waiting > 1 ? "1 of \(ask.waiting)" : nil,
                    openMission: { Navigator.open(.mission(missionID), store: store) },
                    send: BridgeRow.missionSend(missionID, boardID: item.boardID, store: store)
                )
            }
        case .missionContinue(let ask):
            if let board = store.board(item.boardID) {
                let missionID = ask.mission.id
                ContinueAskCard(
                    board: board,
                    ask: ask,
                    openMission: { Navigator.open(.mission(missionID), store: store) },
                    send: BridgeRow.missionSend(missionID, boardID: item.boardID, store: store)
                )
            }
        case .inbox(let inboxItem):
            let boardID = item.boardID
            InboxRow(item: inboxItem, boardID: boardID, onDiscussed: {
                Navigator.open(.mate(boardID), store: store)
            })
        case .card(let cardID, let title, let need, let detail):
            BridgeCardDetail(cardID: cardID, title: title, need: need, detail: detail, item: item)
        }
    }
}

/// One thing waiting on the user in the single-column (<720pt) fallback: where it comes from, how long it has waited,
/// and the form that answers it, or a rich card summary when there's nothing to answer inline.
struct BridgeRow: View {
    var item: Bridge.Item
    /// False when the rows are already grouped under their board.
    var showsBoard: Bool
    var isSelected: Bool
    @Environment(AppStore.self) private var store

    /// Omit the header open link when the row's body already renders its own primary/open button.
    private var showsHeaderOpenAction: Bool {
        switch item.kind {
        case .agentRequest, .inbox: true
        case .card, .missionQuestion, .missionContinue: false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            origin
            content
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(
            RoundedRectangle(cornerRadius: DS.Radius.lg)
                .fill(isSelected ? Theme.selectionFill : .clear)
        )
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.lg)
                .strokeBorder(isSelected ? Theme.selectionBorder : .clear, lineWidth: 1)
        )
    }

    /// Board, how long it has waited, and the way down to where it lives.
    private var origin: some View {
        HStack(spacing: 6) {
            if showsBoard, let board = store.board(item.boardID) {
                Button { Self.showBoard(item.boardID, store: store) } label: {
                    HStack(spacing: 4) {
                        BoardIconView(board: board, size: 11)
                        Text(item.boardName).lineLimit(1)
                    }
                    .dsFont(.meta, weight: .medium)
                    .foregroundStyle(Theme.textDim)
                }
                .buttonStyle(.plain)
                .help("Show the board")
            }
            if let since = item.since {
                Text(InboxActions.duration(Date.now.timeIntervalSince(since)))
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textFaint)
                    .help("How long it has waited")
            }
            Spacer(minLength: 4)
            if showsHeaderOpenAction {
                Button { Self.open(item, store: store) } label: {
                    HStack(spacing: 3) {
                        Text(Self.openLabel(item))
                        Image(systemName: "arrow.right").dsFont(.micro)
                    }
                    .dsFont(.meta, weight: .medium)
                    .foregroundStyle(Theme.textDim)
                }
                .buttonStyle(.plain)
                .help("Go to where this lives. Back (⌘[) or ⇧⌘B returns to the Bridge.")
            }
        }
    }

    @ViewBuilder
    private var content: some View {
        switch item.kind {
        case .agentRequest(let waiting):
            WaitingAgentRow(agent: waiting, maxHeight: 420)
        case .missionQuestion(let ask):
            if let board = store.board(item.boardID) {
                let missionID = ask.mission.id
                DecisionCard(
                    board: board,
                    mission: ask.mission,
                    question: ask.question,
                    queueBadge: ask.waiting > 1 ? "1 of \(ask.waiting)" : nil,
                    openMission: { Navigator.open(.mission(missionID), store: store) },
                    send: Self.missionSend(missionID, boardID: item.boardID, store: store)
                )
            }
        case .missionContinue(let ask):
            if let board = store.board(item.boardID) {
                let missionID = ask.mission.id
                ContinueAskCard(
                    board: board,
                    ask: ask,
                    openMission: { Navigator.open(.mission(missionID), store: store) },
                    send: Self.missionSend(missionID, boardID: item.boardID, store: store)
                )
            }
        case .inbox(let inboxItem):
            let boardID = item.boardID
            InboxRow(item: inboxItem, boardID: boardID, onDiscussed: {
                Navigator.open(.mate(boardID), store: store)
            })
        case .card(let cardID, let title, let need, let detail):
            BridgeCardDetail(cardID: cardID, title: title, need: need, detail: detail, item: item)
        }
    }

    /// What a mission's card sends goes to the mission's own mate, else to the board's captain.
    static func missionSend(_ missionID: UUID, boardID: UUID, store: AppStore) -> (String) -> Void {
        { text in
            Task { @MainActor in
                await MissionMates.send(text, missionID: missionID, boardID: boardID, store: store, fallback: { message in
                    guard let mate = await MainActor.run(body: { store.board(boardID)?.mate }) else { return }
                    try? await MissionMates.defaultSender(mate, message, false)
                })
            }
        }
    }

    // MARK: Going down a layer

    static func openLabel(_ item: Bridge.Item) -> String {
        switch item.kind {
        case .agentRequest, .card: "Open Chat"
        case .missionQuestion, .missionContinue: "Open mission"
        case .inbox: "Open inbox"
        }
    }

    /// Shows the item where it lives: the agent's chat (else its card), the mission's chat, or the board's inbox.
    @MainActor
    static func open(_ item: Bridge.Item, store: AppStore) {
        switch item.kind {
        case .agentRequest(let waiting): openCard(waiting.cardID, store: store)
        case .card(let cardID, _, _, _): openCard(cardID, store: store)
        case .missionQuestion(let ask): Navigator.open(.mission(ask.mission.id), store: store)
        case .missionContinue(let ask): Navigator.open(.mission(ask.mission.id), store: store)
        case .inbox: Navigator.open(.inbox(item.boardID), store: store)
        }
    }

    @MainActor
    static func openCard(_ cardID: UUID, store: AppStore) {
        guard let card = store.card(cardID) else { return }
        if !store.openAgentChat(cardID: cardID) {
            store.selectedBoardID = card.boardID
            store.selectedCardID = cardID
        }
    }

    @MainActor
    static func showBoard(_ boardID: UUID, store: AppStore) {
        guard store.board(boardID) != nil else { return }
        store.selectedBoardID = boardID
    }
}

/// Rich detail summary for `.card` Bridge items (which have no inline answer form): card title, board/status
/// breadcrumb, failure or `yourTurn` detail, agent's `lastMessage`, PR badges, and ONE primary CTA.
private struct BridgeCardDetail: View {
    var cardID: UUID
    var title: String
    var need: NeedsYou
    var detail: String
    var item: Bridge.Item
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents

    var body: some View {
        let card = store.card(cardID)
        let board = store.board(item.boardID)
        let column = card.flatMap { c in board?.columns.first(where: { $0.id == c.columnID }) }
        let agent = card?.agent
        let canOpenChat = agent?.canChat == true
        let statusTint: Color = need.failed ? Theme.red : Theme.amber
        let statusTextTint: Color = need.failed ? Theme.redText : Theme.amberText
        let lastMessage = agent?.lastMessage?.trimmingCharacters(in: .whitespacesAndNewlines)
        let failureText = agent?.failure?.trimmingCharacters(in: .whitespacesAndNewlines)
        let prs = agent?.pullRequests ?? []

        VStack(alignment: .leading, spacing: 12) {
            // Title + Linear identifier + status breadcrumb
            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    if let ident = card?.linearIssue?.identifier {
                        MonoBadge(text: ident)
                    }
                    Text(card?.title ?? title)
                        .dsFont(.title)
                        .foregroundStyle(Theme.text)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 4)
                }

                HStack(spacing: 6) {
                    if let column {
                        StatusDot(color: Theme.accent(for: column), size: 7)
                        Text(column.name)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                    }
                    if let agent, let board, let card {
                        Text("·")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                        Text(agent.displayState(awaitingUser: board.awaitsUser(card)))
                            .dsFont(.meta, weight: .semibold)
                            .foregroundStyle(statusTextTint)
                    }
                    if let loop = agent?.loopState, loop.showsBadge {
                        Text(loop.badgeLabel)
                            .dsFont(.micro)
                            .foregroundStyle(loop.isPaused ? Theme.redText : Theme.amberText)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(
                                (loop.isPaused ? Theme.red : Theme.amber).opacity(Theme.isDark ? 0.14 : 0.11),
                                in: RoundedRectangle(cornerRadius: DS.Radius.sm)
                            )
                    }
                }
            }

            // Failure or Your Turn detail callout
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Image(systemName: need.failed ? "exclamationmark.triangle.fill" : "person.fill.checkmark")
                        .dsFont(.meta, weight: .semibold)
                        .foregroundStyle(statusTextTint)
                    Text(need.headline)
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(statusTextTint)
                }
                let primaryDetail: String? = {
                    if let failureText, !failureText.isEmpty { return failureText }
                    if let needDetail = need.detail, !needDetail.isEmpty { return needDetail }
                    return nil
                }()
                if let primaryDetail {
                    Text(primaryDetail)
                        .dsFont(need.failed ? .mono : .body)
                        .foregroundStyle(need.failed ? Theme.redText : Theme.text)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if !detail.isEmpty, detail != primaryDetail, detail != need.detail {
                    Text(detail)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: DS.Radius.md)
                    .fill(statusTint.opacity(Theme.isDark ? 0.09 : 0.07))
            )
            .overlay(
                RoundedRectangle(cornerRadius: DS.Radius.md)
                    .strokeBorder(statusTint.opacity(0.32), lineWidth: 1)
            )

            // Agent's last message
            if let lastMessage, !lastMessage.isEmpty {
                VStack(alignment: .leading, spacing: 5) {
                    Text("LAST AGENT MESSAGE")
                        .dsFont(.micro)
                        .tracking(0.5)
                        .foregroundStyle(Theme.textFaint)
                    Text(lastMessage)
                        .dsFont(.body)
                        .foregroundStyle(Theme.textDim)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
            }

            // Pull request badges
            if !prs.isEmpty {
                VStack(alignment: .leading, spacing: 5) {
                    Text("PULL REQUESTS")
                        .dsFont(.micro)
                        .tracking(0.5)
                        .foregroundStyle(Theme.textFaint)
                    FlowLayout(spacing: 6) {
                        ForEach(prs, id: \.url) { pr in
                            prBadge(pr)
                        }
                    }
                }
            }

            // Action bar: strictly ONE primary CTA ("Open Chat" when agent chat exists, else "Open Card")
            HStack(spacing: 8) {
                if canOpenChat {
                    Button("Open Chat") {
                        BridgeRow.openCard(cardID, store: store)
                    }
                    .buttonStyle(ActionButtonStyle(tier: .primary))

                    Button("Open Card") {
                        store.selectedBoardID = item.boardID
                        store.selectedCardID = cardID
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                } else {
                    Button("Open Card") {
                        store.selectedBoardID = item.boardID
                        store.selectedCardID = cardID
                    }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
                }

                if item.tier == .review, !need.failed {
                    Button("Dismiss") {
                        store.setTurnDismissed(true, cardID: cardID)
                    }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .help("Hide \u{201C}Your Turn\u{201D} for this card until its agent runs again or needs input")
                }
                Spacer(minLength: 0)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
    }

    private func prBadge(_ pr: PullRequestRef) -> some View {
        let details = agents.prs.details(pr.url)
        let state = PRLogic.state(pr, details)
        let (symbol, color): (String, Color) = switch state {
        case .open: ("arrow.triangle.pull", Theme.green)
        case .draft: ("arrow.triangle.pull", Theme.textDim)
        case .merged: ("arrow.triangle.merge", Theme.purple)
        case .closed: ("xmark.circle", Theme.redText)
        case .unknown: ("arrow.triangle.pull", Theme.textDim)
        }
        return Button { PRActions.open(pr.url) } label: {
            HStack(spacing: 5) {
                Image(systemName: symbol)
                    .dsFont(.micro)
                    .foregroundStyle(color)
                Text(verbatim: PRLogic.numberLabel(pr.number))
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(Theme.text)
                if let prTitle = details?.title, !prTitle.isEmpty {
                    Text(prTitle)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                        .lineLimit(1)
                }
                Image(systemName: "arrow.up.right")
                    .dsFont(.micro)
                    .foregroundStyle(Theme.textFaint)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.sm))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .pointerStyle(.link)
        .help("Open PR \(PRLogic.numberLabel(pr.number))\n\(pr.url)")
        .contextMenu { PRRowContextMenu(ref: pr) }
    }
}

/// The Bridge's row at the top of the sidebar, with how many things wait across every board.
struct BridgeSidebarRow: View {
    @Environment(AppStore.self) private var store
    @State private var hovering = false

    static let symbol = "steeringwheel"

    var body: some View {
        let count = Bridge.items(in: store).count
        let isSelected = store.showingBridge
        Button { store.showingBridge = true } label: {
            HStack(spacing: 7) {
                Image(systemName: Self.symbol)
                    .dsFont(.body)
                    .foregroundStyle(isSelected ? Theme.sidebarText : Theme.sidebarMuted)
                    .frame(width: 16)
                Text("The Bridge")
                    .dsFont(.body, weight: isSelected ? .semibold : .regular)
                    .foregroundStyle(Theme.sidebarText)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if count > 0 {
                    Text("\(count)")
                        .dsFont(.micro, weight: .bold, tabular: true)
                        .foregroundStyle(Theme.onColor(Theme.amber))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1.5)
                        .background(Theme.amber, in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                isSelected ? Theme.sidebarRowSelected : (hovering ? Theme.sidebarRowHover : .clear),
                in: RoundedRectangle(cornerRadius: DS.Radius.md)
            )
            .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(count > 0 ? "\(count) waiting for you across every board (⇧⌘B)"
                        : "Everything waiting for you, from every board (⇧⌘B)")
        .accessibilityLabel(count > 0 ? "The Bridge, \(count) waiting" : "The Bridge")
    }
}
