import SwiftUI

/// The Bridge, in place of a board: everything waiting on the user across every open board (`Bridge`), answerable
/// here where a form for it exists, and one click from where it lives otherwise.
struct BridgeView: View {
    @Environment(AppStore.self) private var store
    @AppStorage(BridgeView.groupKey) private var groupByBoard = false
    /// The row the arrow keys are on.
    @State private var selection: String?
    @FocusState private var listFocused: Bool

    static let groupKey = "clawban.bridgeGroupByBoard"
    private static let maxWidth: CGFloat = 780

    var body: some View {
        let items = Bridge.items(in: store)
        VStack(spacing: 0) {
            header(items)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if items.isEmpty {
                ContentUnavailableView {
                    Label("Nothing needs you", systemImage: "checkmark.circle")
                } description: {
                    Text("Decisions, questions and finished work from every board show up here.")
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                list(items)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.canvas)
        .focusable()
        .focusEffectDisabled()
        .focused($listFocused)
        .onKeyPress(.downArrow) { move(items, forward: true) }
        .onKeyPress(.upArrow) { move(items, forward: false) }
        .onKeyPress(.return) {
            guard let item = items.first(where: { $0.id == selection }) else { return .ignored }
            BridgeRow.open(item, store: store)
            return .handled
        }
        .onAppear { listFocused = true }
    }

    private func move(_ items: [Bridge.Item], forward: Bool) -> KeyPress.Result {
        // The rows are in the order they're drawn, which differs when grouped by board.
        let shown = groupByBoard ? Bridge.byBoard(items).flatMap(\.items) : items
        guard let next = Bridge.step(from: selection, in: shown, forward: forward) else { return .ignored }
        selection = next
        return .handled
    }

    private func header(_ items: [Bridge.Item]) -> some View {
        HStack(spacing: 10) {
            Image(systemName: BridgeSidebarRow.symbol).uiFont(size: 15).foregroundStyle(Theme.textDim)
            VStack(alignment: .leading, spacing: 1) {
                Text("The Bridge").uiFont(size: 15, weight: .semibold).foregroundStyle(Theme.text)
                Text(Bridge.countsText(items) ?? "Nothing needs you")
                    .uiFont(size: 11.5).foregroundStyle(Theme.textDim)
            }
            Spacer(minLength: 8)
            Picker("Order", selection: $groupByBoard) {
                Text("By priority").tag(false)
                Text("By board").tag(true)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
            .help("By priority: what blocks work first, then the longest wait. By board: the same, one board at a time.")
        }
        .padding(.horizontal, 20).padding(.vertical, 12)
        .frame(maxWidth: Self.maxWidth)
        .frame(maxWidth: .infinity)
    }

    private func list(_ items: [Bridge.Item]) -> some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 8) {
                    if groupByBoard {
                        ForEach(Bridge.byBoard(items)) { group in
                            sectionHeader(group.boardName, count: group.items.count)
                            ForEach(group.items) { row($0, showsBoard: false) }
                        }
                    } else {
                        ForEach(Bridge.Tier.allCases, id: \.self) { tier in
                            let rows = items.filter { $0.tier == tier }
                            if !rows.isEmpty {
                                sectionHeader(tier.title, count: rows.count)
                                ForEach(rows) { row($0, showsBoard: true) }
                            }
                        }
                    }
                }
                .padding(.horizontal, 20).padding(.top, 6).padding(.bottom, 24)
                .frame(maxWidth: Self.maxWidth)
                .frame(maxWidth: .infinity)
            }
            .onChange(of: selection) { _, id in
                guard let id else { return }
                withAnimation(Theme.snappy) { proxy.scrollTo(id) }
            }
        }
    }

    private func row(_ item: Bridge.Item, showsBoard: Bool) -> some View {
        BridgeRow(item: item, showsBoard: showsBoard, isSelected: selection == item.id)
            .id(item.id)
    }

    private func sectionHeader(_ title: String, count: Int) -> some View {
        Text("\(title) · \(count)")
            .uiFont(size: 11, weight: .semibold).foregroundStyle(Theme.textDim)
            .padding(.top, 12).padding(.bottom, 1)
    }
}

/// One thing waiting on the user: where it comes from, how long it has waited, and the form that answers it (the same
/// one its board shows), or a way to go and look when there's nothing to answer here.
struct BridgeRow: View {
    var item: Bridge.Item
    /// False when the rows are already grouped under their board.
    var showsBoard: Bool
    var isSelected: Bool
    @Environment(AppStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            origin
            content
        }
        .padding(.leading, 9)
        .overlay(alignment: .leading) {
            Capsule().fill(isSelected ? Theme.accent : Color.clear).frame(width: 3)
        }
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
                    .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textDim)
                }
                .buttonStyle(.plain)
                .help("Show the board")
            }
            if let since = item.since {
                Text(InboxActions.duration(Date.now.timeIntervalSince(since)))
                    .uiFont(size: 10.5).foregroundStyle(Theme.textFaint).monospacedDigit()
                    .help("How long it has waited")
            }
            Spacer(minLength: 4)
            Button { Self.open(item, store: store) } label: {
                HStack(spacing: 3) {
                    Text(Self.openLabel(item))
                    Image(systemName: "arrow.right").uiFont(size: 8, weight: .semibold)
                }
                .uiFont(size: 10.5, weight: .medium).foregroundStyle(Theme.textDim)
            }
            .buttonStyle(.plain)
            .help("Go to where this lives. Back (⌘[) or ⇧⌘B returns to the Bridge.")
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
                DecisionCard(board: board, mission: ask.mission, question: ask.question,
                             queueBadge: ask.waiting > 1 ? "1 of \(ask.waiting)" : nil,
                             openMission: { Navigator.open(.mission(missionID), store: store) },
                             send: missionSend(missionID))
            }
        case .missionContinue(let ask):
            if let board = store.board(item.boardID) {
                let missionID = ask.mission.id
                ContinueAskCard(board: board, ask: ask,
                                openMission: { Navigator.open(.mission(missionID), store: store) },
                                send: missionSend(missionID))
            }
        case .inbox(let inboxItem):
            let boardID = item.boardID
            InboxRow(item: inboxItem, boardID: boardID, onDiscussed: {
                // The captain has it now: go where the talk is.
                Navigator.open(.mate(boardID), store: store)
            })
        case .card(let cardID, let title, let need, let detail):
            BridgeCardRow(cardID: cardID, title: title, need: need, detail: detail, item: item)
        }
    }

    /// What a mission's card sends goes to the mission's own mate, else to the board's captain.
    private func missionSend(_ missionID: UUID) -> (String) -> Void {
        let store = store, boardID = item.boardID
        return { text in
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
        case .agentRequest, .card: "Open agent"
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

/// A card whose agent handed the work back (or failed): there is nothing to answer here, only somewhere to go.
private struct BridgeCardRow: View {
    var cardID: UUID
    var title: String
    var need: NeedsYou
    var detail: String
    var item: Bridge.Item
    @Environment(AppStore.self) private var store

    var body: some View {
        let tint = need.failed ? Theme.red : Theme.amber
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: need.failed ? "exclamationmark.triangle.fill" : "person.fill.checkmark")
                    .uiFont(size: 10.5).foregroundStyle(tint)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).uiFont(size: 11.5, weight: .semibold).foregroundStyle(Theme.text).lineLimit(2)
                    Text([need.headline, need.detail].compactMap { $0 }.joined(separator: " · "))
                        .uiFont(size: 11).foregroundStyle(Theme.textDim).lineLimit(2)
                    if !detail.isEmpty {
                        Text(detail).uiFont(size: 10.5).foregroundStyle(Theme.textFaint).lineLimit(1)
                    }
                }
                Spacer(minLength: 4)
            }
            HStack(spacing: 8) {
                Button("Open agent") { BridgeRow.openCard(cardID, store: store) }
                    .buttonStyle(CardButtonStyle(tint: tint, prominent: true))
                Button("Show card") {
                    store.selectedBoardID = item.boardID
                    store.selectedCardID = cardID
                }
                .buttonStyle(CardButtonStyle())
                if item.tier == .review, !need.failed {
                    Button("Dismiss") { store.setTurnDismissed(true, cardID: cardID) }
                        .buttonStyle(CardButtonStyle())
                        .help("Hide \u{201C}Your Turn\u{201D} for this card until its agent runs again or needs input")
                }
                Spacer(minLength: 0)
            }
            .uiFont(size: 10)
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(tint.opacity(0.35), lineWidth: 0.75))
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
                    .uiFont(size: 13)
                    .foregroundStyle(isSelected ? Theme.sidebarText : Theme.sidebarMuted)
                    .frame(width: 16)
                Text("The Bridge")
                    .uiFont(size: 13, weight: isSelected ? .semibold : .regular)
                    .foregroundStyle(Theme.sidebarText)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if count > 0 {
                    Text("\(count)")
                        .uiFont(size: 10.5, weight: .bold).foregroundStyle(Theme.onColor(Theme.amber))
                        .padding(.horizontal, 6).padding(.vertical, 1)
                        .background(Theme.amber, in: Capsule())
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(isSelected ? Theme.sidebarRowSelected : (hovering ? Theme.sidebarRowHover : .clear),
                        in: RoundedRectangle(cornerRadius: 7))
            .contentShape(RoundedRectangle(cornerRadius: 7))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(count > 0 ? "\(count) waiting for you across every board (⇧⌘B)"
                        : "Everything waiting for you, from every board (⇧⌘B)")
        .accessibilityLabel(count > 0 ? "The Bridge, \(count) waiting" : "The Bridge")
    }
}
