import AppKit
import SwiftUI

// MARK: Logic

/// Filter tabs in the board counts reference popover.
enum BoardCardRefFilter: String, CaseIterable, Identifiable {
    case working = "Working"
    case open = "Open"
    case done = "Done"

    var id: String { rawValue }
}

/// One column's cards inside `BoardCardRefsPopover`, or a flat ungrouped section.
struct BoardCardRefGroup: Identifiable, Equatable {
    /// Column id, or nil for flat lists / cards whose column is missing.
    var column: BoardColumn?
    var cards: [Card]

    var id: String { column?.id.uuidString ?? "flat" }
}

/// Pure filtering, ordering, grouping and reference helpers for `BoardCardRefsPopover`.
enum BoardCardRefsLogic {
    /// Cards matching `filter` (optionally scoped to one mission), in board column order then sortOrder.
    static func cards(
        for filter: BoardCardRefFilter,
        in cards: [Card],
        board: Board,
        startingCardIDs: Set<UUID> = [],
        missionID: UUID? = nil
    ) -> [Card] {
        let scoped = Missions.filter(cards: cards, missionID: missionID)
        var doneColumnIDs = Set<UUID>()
        var closedColumnIDs = Set<UUID>()
        for col in board.columns {
            if col.role == .done { doneColumnIDs.insert(col.id); closedColumnIDs.insert(col.id) }
            else if col.role == .canceled { closedColumnIDs.insert(col.id) }
        }
        let filtered: [Card] = switch filter {
        case .working:
            scoped.filter { isWorking($0, startingCardIDs: startingCardIDs) }
        case .open:
            scoped.filter { !closedColumnIDs.contains($0.columnID) }
        case .done:
            scoped.filter { doneColumnIDs.contains($0.columnID) }
        }
        return sorted(filtered, on: board)
    }

    /// Counts per filter tab, matching `NextBar` ("N working", "M open") and `MissionFilterChip` ("K done").
    static func counts(
        in cards: [Card],
        board: Board,
        startingCardIDs: Set<UUID> = [],
        missionID: UUID? = nil
    ) -> [BoardCardRefFilter: Int] {
        let scoped = Missions.filter(cards: cards, missionID: missionID)
        var doneColumnIDs = Set<UUID>()
        var closedColumnIDs = Set<UUID>()
        for col in board.columns {
            if col.role == .done { doneColumnIDs.insert(col.id); closedColumnIDs.insert(col.id) }
            else if col.role == .canceled { closedColumnIDs.insert(col.id) }
        }
        var working = 0, open = 0, done = 0
        for card in scoped {
            if isWorking(card, startingCardIDs: startingCardIDs) { working += 1 }
            if !closedColumnIDs.contains(card.columnID) { open += 1 }
            if doneColumnIDs.contains(card.columnID) { done += 1 }
        }
        return [.working: working, .open: open, .done: done]
    }

    /// Working cards show as a single flat list (usually a handful); Open and Done group by column in board order.
    static func groups(
        for filter: BoardCardRefFilter,
        in cards: [Card],
        board: Board,
        startingCardIDs: Set<UUID> = [],
        missionID: UUID? = nil
    ) -> [BoardCardRefGroup] {
        let matching = Self.cards(for: filter, in: cards, board: board, startingCardIDs: startingCardIDs, missionID: missionID)
        guard !matching.isEmpty else { return [] }
        if filter == .working {
            return [BoardCardRefGroup(column: nil, cards: matching)]
        }
        var byColumn: [UUID: [Card]] = [:]
        var orphaned: [Card] = []
        let knownColumns = Set(board.columns.map(\.id))
        for card in matching {
            if knownColumns.contains(card.columnID) {
                byColumn[card.columnID, default: []].append(card)
            } else {
                orphaned.append(card)
            }
        }
        var result: [BoardCardRefGroup] = board.columns.compactMap { col in
            guard let list = byColumn[col.id], !list.isEmpty else { return nil }
            return BoardCardRefGroup(column: col, cards: list)
        }
        if !orphaned.isEmpty {
            result.append(BoardCardRefGroup(column: nil, cards: orphaned))
        }
        return result
    }

    /// Matches `NextBar`'s "working" definition: active agent status or currently starting.
    static func isWorking(_ card: Card, startingCardIDs: Set<UUID>) -> Bool {
        card.agent?.status.isActive == true || startingCardIDs.contains(card.id)
    }

    /// PR references ordered with open PRs first, then unknown, then merged, then closed.
    static func displayPRs(for card: Card) -> [PullRequestRef] {
        guard let prs = card.agent?.pullRequests, !prs.isEmpty else { return [] }
        return prs.enumerated().sorted { a, b in
            let ra = prRank(a.element.state), rb = prRank(b.element.state)
            return ra != rb ? ra < rb : a.offset < b.offset
        }.map(\.element)
    }

    /// Secondary status text for a card row. Includes the column name in flat lists so its column is still clear.
    static func statusLine(
        for card: Card,
        on board: Board,
        starting: Bool,
        includeColumn: Bool
    ) -> String? {
        var parts: [String] = []
        if includeColumn, let col = board.columns.first(where: { $0.id == card.columnID }) {
            parts.append(col.name)
        }
        if starting && card.agent?.status.isActive != true {
            parts.append("Starting…")
        } else if let need = NeedsYou.of(card, on: board) {
            parts.append(need.headline)
        } else if let agent = card.agent {
            parts.append(agent.displayState(awaitingUser: board.awaitsUser(card)))
        }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// Best clickable reference URL to copy on ⌘C: Linear ticket, else primary PR, else Clawban card link.
    static func copyableReference(for card: Card) -> String {
        if let url = card.linearIssue?.url, !url.isEmpty { return url }
        if let pr = displayPRs(for: card).first, !pr.url.isEmpty { return pr.url }
        return DeepLink.card(card.id).string
    }

    /// Summary line for the popover header, e.g. "1 working · 4 open · 2 done".
    static func summaryLine(counts: [BoardCardRefFilter: Int]) -> String {
        let working = counts[.working] ?? 0
        let open = counts[.open] ?? 0
        let done = counts[.done] ?? 0
        var parts: [String] = []
        if working > 0 { parts.append("\(working) working") }
        parts.append("\(open) open")
        if done > 0 { parts.append("\(done) done") }
        return parts.joined(separator: " · ")
    }

    /// Fits the content up to about 420pt, then scrolls.
    static func listHeight(groups: Int, rows: Int, hasHeaders: Bool) -> CGFloat {
        let headersHeight: CGFloat = hasHeaders ? CGFloat(groups) * 26 : 0
        return min(420, headersHeight + CGFloat(rows) * 40 + 16)
    }

    private static func sorted(_ cards: [Card], on board: Board) -> [Card] {
        let columnRank = Dictionary(uniqueKeysWithValues: board.columns.enumerated().map { ($1.id, $0) })
        return cards.sorted { a, b in
            let ca = columnRank[a.columnID] ?? Int.max
            let cb = columnRank[b.columnID] ?? Int.max
            if ca != cb { return ca < cb }
            if a.sortOrder != b.sortOrder { return a.sortOrder < b.sortOrder }
            return a.id.uuidString < b.id.uuidString
        }
    }

    private static func prRank(_ state: String?) -> Int {
        switch state {
        case "open": 0
        case nil: 1
        case "merged": 2
        default: 3
        }
    }
}

// MARK: Trigger Button

/// Quiet count text in `NextBar` or `MissionFilterChip` that brightens on hover and opens `BoardCardRefsPopover`.
struct CountRefButton: View {
    var text: String
    var help: String
    var isActive: Bool
    var tint: Color = Theme.textFaint
    var hoverTint: Color = Theme.text
    var action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            Text(text)
                .dsFont(.mono)
                .contentTransition(.numericText())
                .foregroundStyle(isActive || hovering ? hoverTint : tint)
                .padding(.horizontal, 4)
                .padding(.vertical, 2)
                .background(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .fill(Theme.ink.opacity(isActive ? 0.10 : (hovering ? 0.06 : 0)))
                )
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(Theme.snappy, value: hovering)
        .help(help)
    }
}

// MARK: Popover

/// Reference popover opened by clicking a status count ("1 working", "3 open", "1 done") in the board header.
/// Lists the referenced cards with their Linear ticket, PR and agent links. ↑/↓ select, ↩ jumps to the card, ⌘C copies a link.
struct BoardCardRefsPopover: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(ThemeStore.self) private var themes
    var board: Board
    var missionID: UUID? = nil
    var onSelectCard: ((Card) -> Void)? = nil
    var dismiss: () -> Void
    @State private var filter: BoardCardRefFilter
    @State private var selection: UUID?
    @FocusState private var focused: Bool

    init(
        board: Board,
        initialFilter: BoardCardRefFilter,
        missionID: UUID? = nil,
        onSelectCard: ((Card) -> Void)? = nil,
        dismiss: @escaping () -> Void
    ) {
        self.board = board
        self.missionID = missionID
        self.onSelectCard = onSelectCard
        self.dismiss = dismiss
        _filter = State(initialValue: initialFilter)
    }

    private var missionTitle: String? {
        guard let missionID else { return nil }
        return board.allMissions.first { $0.id == missionID }?.title
    }

    var body: some View {
        let allCards = store.cards(in: board.id)
        let starting = agents.startingCardIDs
        let counts = BoardCardRefsLogic.counts(in: allCards, board: board, startingCardIDs: starting, missionID: missionID)
        let groups = BoardCardRefsLogic.groups(for: filter, in: allCards, board: board, startingCardIDs: starting, missionID: missionID)
        let flat = groups.flatMap(\.cards)
        let showGroupHeaders = filter != .working

        VStack(alignment: .leading, spacing: 0) {
            header(counts: counts)
            filters(counts: counts)
                .padding(.horizontal, 12)
                .padding(.bottom, 8)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if flat.isEmpty {
                Text(emptyMessage)
                    .uiFont(size: 12)
                    .foregroundStyle(Theme.textFaint)
                    .frame(maxWidth: .infinity, minHeight: 84)
            } else {
                ScrollViewReader { proxy in
                    ScrollView(.vertical) {
                        VStack(alignment: .leading, spacing: 2) {
                            ForEach(groups) { group in
                                if showGroupHeaders {
                                    groupHeader(group, first: group.id == groups.first?.id)
                                }
                                ForEach(group.cards) { card in
                                    CardRefRow(
                                        card: card,
                                        board: board,
                                        column: group.column ?? board.columns.first(where: { $0.id == card.columnID }),
                                        isStarting: starting.contains(card.id),
                                        includeColumnInSubtitle: !showGroupHeaders,
                                        selected: card.id == selection,
                                        onSelect: { openCard(card) },
                                        onOpenChat: { openChat(card) },
                                        onOpenAgent: { openAgent(card) }
                                    )
                                    .id(card.id)
                                }
                            }
                        }
                        .padding(8)
                    }
                    .frame(height: BoardCardRefsLogic.listHeight(groups: groups.count, rows: flat.count, hasHeaders: showGroupHeaders))
                    .onChange(of: selection) { _, id in
                        if let id { withAnimation(Theme.snappy) { proxy.scrollTo(id) } }
                    }
                }
            }
            Rectangle().fill(Theme.hairline).frame(height: 1)
            footer
        }
        .frame(width: 480)
        .background(Theme.column)
        .lineLimit(nil)
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onKeyPress(.upArrow) { move(-1, in: flat); return .handled }
        .onKeyPress(.downArrow) { move(1, in: flat); return .handled }
        .onKeyPress(.return) {
            guard let card = flat.first(where: { $0.id == selection }) else { return .ignored }
            openCard(card)
            return .handled
        }
        .onCopyCommand {
            guard let card = flat.first(where: { $0.id == selection }) else { return [] }
            return [NSItemProvider(object: BoardCardRefsLogic.copyableReference(for: card) as NSString)]
        }
        .onAppear {
            focused = true
            if selection == nil { selection = flat.first?.id }
        }
        .onChange(of: filter) { _, newFilter in
            let next = BoardCardRefsLogic.cards(
                for: newFilter,
                in: store.cards(in: board.id),
                board: board,
                startingCardIDs: agents.startingCardIDs,
                missionID: missionID
            )
            selection = next.first?.id
        }
    }

    private var emptyMessage: String {
        switch filter {
        case .working: "No agents working right now."
        case .open: missionID == nil ? "No open cards on this board." : "No open cards in this mission."
        case .done: missionID == nil ? "No done cards yet." : "No done cards in this mission yet."
        }
    }

    private func header(counts: [BoardCardRefFilter: Int]) -> some View {
        HStack(spacing: 8) {
            Image(systemName: missionTitle == nil ? "rectangle.3.group" : "flag")
                .dsFont(.body)
                .foregroundStyle(Theme.textDim)
            Text(missionTitle ?? "Board cards")
                .dsFont(.title)
                .foregroundStyle(Theme.text)
                .lineLimit(1)
            Text(BoardCardRefsLogic.summaryLine(counts: counts))
                .dsFont(.mono)
                .foregroundStyle(Theme.textDim)
                .lineLimit(1)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
        .padding(.top, 11)
        .padding(.bottom, 9)
    }

    private func filters(counts: [BoardCardRefFilter: Int]) -> some View {
        HStack(spacing: 5) {
            ForEach(BoardCardRefFilter.allCases) { f in
                let n = counts[f] ?? 0
                Button { filter = f } label: {
                    Chip(text: "\(f.rawValue) \(n)", tint: filter == f ? tint(f) : nil)
                }
                .buttonStyle(.plain)
            }
        }
    }

    private func tint(_ f: BoardCardRefFilter) -> Color {
        switch f {
        case .working: Theme.working
        case .open: Theme.blue
        case .done: Theme.green
        }
    }

    private func groupHeader(_ group: BoardCardRefGroup, first: Bool) -> some View {
        HStack(spacing: 6) {
            if let col = group.column {
                ColumnBlock(column: col)
                Text(col.name)
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
            } else {
                Text("Other")
                    .dsFont(.meta, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
            }
            Text("\(group.cards.count)")
                .dsFont(.mono)
                .foregroundStyle(Theme.textFaint)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 8)
        .padding(.top, first ? 2 : 9)
        .padding(.bottom, 3)
    }

    private var footer: some View {
        HStack(spacing: 10) {
            Text("Click a card to show it on the board")
                .dsFont(.micro, weight: .medium)
                .foregroundStyle(Theme.textFaint)
            Spacer()
            Text("↑↓ select · ↩ show · ⌘C copy link")
                .dsFont(.mono)
                .foregroundStyle(Theme.textFaint)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
    }

    private func move(_ step: Int, in flat: [Card]) {
        guard !flat.isEmpty else { return }
        let i = flat.firstIndex { $0.id == selection } ?? (step > 0 ? -1 : flat.count)
        selection = flat[min(max(i + step, 0), flat.count - 1)].id
    }

    private func openCard(_ card: Card) {
        dismiss()
        if let onSelectCard {
            onSelectCard(card)
        } else {
            store.selectedCardID = card.id
        }
    }

    private func openChat(_ card: Card) {
        dismiss()
        withAnimation(Theme.springy) { _ = store.openAgentChat(cardID: card.id) }
    }

    private func openAgent(_ card: Card) {
        dismiss()
        let store = store
        Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
    }
}

// MARK: Row

/// One card reference in `BoardCardRefsPopover`: status icon, title, subtitle, Linear/PR reference chips and agent actions.
private struct CardRefRow: View {
    var card: Card
    var board: Board
    var column: BoardColumn?
    var isStarting: Bool
    var includeColumnInSubtitle: Bool
    var selected: Bool
    var onSelect: () -> Void
    var onOpenChat: () -> Void
    var onOpenAgent: () -> Void
    @State private var hovering = false

    var body: some View {
        let isWorking = isStarting || card.agent?.status.isActive == true
        let need = NeedsYou.of(card, on: board)
        let prs = BoardCardRefsLogic.displayPRs(for: card)
        let subtitle = BoardCardRefsLogic.statusLine(
            for: card,
            on: board,
            starting: isStarting,
            includeColumn: includeColumnInSubtitle
        )
        let showActions = hovering || selected || isWorking

        HStack(spacing: 6) {
            Button(action: onSelect) {
                HStack(spacing: 8) {
                    indicator(isWorking: isWorking, need: need)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(card.title)
                            .dsFont(.body, weight: .medium)
                            .foregroundStyle(Theme.text)
                            .lineLimit(1)
                            .truncationMode(.tail)
                        if let subtitle {
                            Text(subtitle)
                                .dsFont(.meta)
                                .foregroundStyle(subtitleColor(isWorking: isWorking, need: need))
                                .lineLimit(1)
                                .truncationMode(.tail)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Show \"\(card.title)\" on the board")

            if let l = card.linearIssue {
                Button { LinearOpener.open(url: l.url, identifier: l.identifier) } label: {
                    Chip(text: l.identifier, mono: true)
                }
                .buttonStyle(.plain)
                .help("Open \(l.identifier) in Linear")
            }

            ForEach(prs.prefix(2), id: \.url) { pr in
                Button { PRActions.open(pr.url) } label: {
                    Chip(
                        text: PRLogic.numberLabel(pr.number),
                        tint: pr.state == "merged" ? Theme.purple : pr.state == "open" ? Theme.green : nil,
                        mono: true
                    )
                }
                .buttonStyle(.plain)
                .help("Open PR \(PRLogic.numberLabel(pr.number))")
            }
            if prs.count > 2 {
                Chip(text: "+\(prs.count - 2)")
            }

            if showActions {
                if card.agent?.canChat == true {
                    Button(action: onOpenChat) {
                        Image(systemName: "bubble.left")
                    }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .help("Open agent chat")
                    .accessibilityLabel("Open agent chat")
                }
                if let agent = card.agent, AgentOpener.canOpen(agent: agent) {
                    AgentOpenIconButton(runtime: agent.effectiveRuntime, action: onOpenAgent)
                }
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5)
        .background(
            selected ? Theme.selectionFill : (hovering ? Theme.ink.opacity(0.05) : .clear),
            in: RoundedRectangle(cornerRadius: DS.Radius.md)
        )
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.md)
                .strokeBorder(selected ? Theme.selectionBorder : .clear, lineWidth: 1)
        )
        .onHover { hovering = $0 }
        .contextMenu {
            Button("Show Card", action: onSelect)
            if card.agent?.canChat == true {
                Button("Open Agent Chat", systemImage: "bubble.left", action: onOpenChat)
            }
            if let agent = card.agent, AgentOpener.canOpen(agent: agent) {
                Button(action: onOpenAgent) { AgentOpenMenuLabel(runtime: agent.effectiveRuntime) }
            }
            if let l = card.linearIssue {
                Divider()
                Button("Open \(l.identifier) in Linear") { LinearOpener.open(url: l.url, identifier: l.identifier) }
            }
            if let pr = prs.first {
                Button("Open PR \(PRLogic.numberLabel(pr.number))") { PRActions.open(pr.url) }
            }
            Divider()
            Button("Copy Reference") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(BoardCardRefsLogic.copyableReference(for: card), forType: .string)
            }
        }
    }

    @ViewBuilder
    private func indicator(isWorking: Bool, need: NeedsYou?) -> some View {
        Group {
            if isWorking {
                Spinner(color: Theme.working, size: 10, lineWidth: 1.5)
            } else if let need {
                Image(systemName: need.failed ? "xmark.octagon.fill" : "exclamationmark.circle.fill")
                    .uiFont(size: 11)
                    .foregroundStyle(need.failed ? Theme.red : Theme.amber)
            } else if let agent = card.agent {
                Image(systemName: agent.symbol(awaitingUser: board.awaitsUser(card)))
                    .uiFont(size: 11)
                    .foregroundStyle(Theme.textDim)
            } else if let column {
                Circle()
                    .fill(Theme.accent(for: column).opacity(0.75))
                    .frame(width: 6, height: 6)
            } else {
                Circle()
                    .fill(Theme.textFaint)
                    .frame(width: 6, height: 6)
            }
        }
        .frame(width: 14, height: 14)
    }

    private func subtitleColor(isWorking: Bool, need: NeedsYou?) -> Color {
        if let need { return need.failed ? Theme.redText : Theme.amberText }
        if isWorking { return Theme.working }
        return Theme.textFaint
    }
}
