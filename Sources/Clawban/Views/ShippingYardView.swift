import AppKit
import SwiftUI

/// The Shipping Yard (docs/missions.md, "Shipping Yard"): the captain takes the window instead of the board. On the left
/// what waits on the person ("Up next"), the board's chat and every open mission (phase, "asks", progress), recently
/// done ones below; on the right the selected one's chat (its own mate's, once it has one) or the Crew message board,
/// through the same `MissionChatArea` the docked panel shows. Per board (`MatePanelState.fullView`); the toolbar's
/// Shipping Yard button or ⌥⌘Y toggles it, Esc or the Board button goes back to the board.
struct ShippingYardView: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    @State private var sidebarVisible = true

    /// How wide the tray and the transcript may get, so lines stay readable in a wide window.
    static let readableWidth: CGFloat = 860

    private var selectedMission: Mission? {
        Missions.boardFilter(store.matePanel(for: board.id).missionID, in: board.allMissions)
    }

    /// The Board chat (not a mission's, not the Captains board) keeps the board's canvas beside it, unless hidden.
    private var isBoardChat: Bool { selectedMission == nil && !store.matePanel(for: board.id).matesOpen }
    private var showsBoardCanvas: Bool { isBoardChat && !store.matePanel(for: board.id).boardCanvasHidden }

    private func close() {
        withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.fullView = false } }
    }

    var body: some View {
        HStack(spacing: 0) {
            if let m = board.mate {
                let chat = MateChat.forAgent(m.threadID, runtime: m.effectiveRuntime, rex: m.rex,
                                             workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
                let matesOpen = store.matePanel(for: board.id).matesOpen
                let agentCard = store.agentChatCard(for: board.id)
                let showsWorkbench = selectedMission != nil && !matesOpen && agentCard == nil

                if sidebarVisible || !showsWorkbench {
                    MateThreadList(board: board, selected: selectedMission?.id, close: close, openMates: openMates) {
                        store.switchMission($0, board: board, chat: chat)
                    }
                    .frame(width: 240)
                    Rectangle().fill(Theme.hairlineStrong).frame(width: 1)
                }

                if let card = agentCard, let agent = card.agent {
                    AgentChatPane(board: board, card: card, agent: agent).background(Theme.column)
                } else if let mission = selectedMission, !matesOpen {
                    MissionWorkbenchView(board: board, boardMate: m, mission: mission,
                                         sidebarVisible: $sidebarVisible, close: close)
                } else {
                    VStack(spacing: 0) {
                        header(mate: m)
                        if showsBoardCanvas {
                            BoardChatWorkbench(board: board, mate: m, openCanvas: openCanvas)
                        } else {
                            MissionChatArea(board: board, mate: m, mission: selectedMission, inFullView: true,
                                            readableWidth: Self.readableWidth, openCanvas: openCanvas)
                        }
                    }
                    .background(Theme.column)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.canvas)
        .modifier(MateThreadPolling(boardID: board.id, mateLink: board.mate, workspaceRoot: board.rex?.repoPath, updateMateLink: true))
    }

    private func header(mate boardMate: MateLink) -> some View {
        let matesOpen = store.matePanel(for: board.id).matesOpen
        let route = MissionMates.chatRoute(for: selectedMission)
        let mate = route.missionMate ?? boardMate
        let chat = MateChat.forAgent(mate.threadID, runtime: mate.effectiveRuntime, rex: mate.rex,
                                     workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
        let targetRole: SessionRecycler.TargetRole = route.missionMate != nil && selectedMission != nil
            ? .missionMate(selectedMission!.id) : .mate
        return WorkspaceHeader {
            HStack(spacing: 8) {
                Text(matesOpen ? "Crew" : selectedMission?.title ?? "Board chat")
                    .dsFont(.title)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                if matesOpen {
                    Text("the message board")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                } else {
                    if route.missionMate != nil {
                        Text("mission mate")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                    }
                    MateStatusChip(chat: chat)
                }
            }
        } trailing: {
            HStack(spacing: 6) {
                ObligationsPill(boardID: board.id)
                if !matesOpen {
                    ContextPressurePill(boardID: board.id, targetRole: targetRole, mateLink: mate, chat: chat)
                }
                if isBoardChat {
                    Button {
                        withAnimation(Theme.snappy) {
                            store.updateMatePanel(for: board.id) { $0.boardCanvasHidden.toggle() }
                        }
                    } label: {
                        Image(systemName: "rectangle.lefthalf.inset.filled")
                            .dsFont(.meta, weight: .semibold)
                    }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .foregroundStyle(showsBoardCanvas ? Theme.text : Theme.textDim)
                    .background(
                        RoundedRectangle(cornerRadius: DS.Radius.sm)
                            .fill(showsBoardCanvas ? Theme.selectionFill : .clear)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: DS.Radius.sm)
                            .strokeBorder(showsBoardCanvas ? Theme.selectionBorder : .clear, lineWidth: 1)
                    )
                    .help(showsBoardCanvas ? "Hide the board's canvas" : "Show the board's canvas beside the chat")
                    .accessibilityLabel(showsBoardCanvas ? "Hide the board canvas" : "Show the board canvas")
                }
                AgentOpenIconButton(runtime: mate.effectiveRuntime) {
                    let fallback = chat.snapshot?.link
                    Task { @MainActor in _ = await AgentOpener.open(mate: mate, fallbackLink: fallback, store: store) }
                }
                .disabled(!AgentOpener.canOpen(mate: mate, fallbackLink: chat.snapshot?.link))
                Button(action: close) {
                    Image(systemName: "arrow.down.right.and.arrow.up.left")
                        .dsFont(.meta, weight: .semibold)
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Back to the board (Esc)")
                .accessibilityLabel("Back to the board")
            }
        }
    }

    private func openMates() {
        withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.matesOpen = true; $0.agentCardID = nil } }
    }

    /// The canvas lives in the docked panel's Canvas tab: go back to the board with it open.
    private func openCanvas() {
        withAnimation(Theme.snappy) {
            store.updateMatePanel(for: board.id) { $0.fullView = false; $0.isOpen = true; $0.tab = .canvas }
        }
    }
}

/// The Shipping Yard's left column: what's up next, the board's chat, each open mission (waiting on you first), recently
/// done ones. Its own view, since it reads every card of the board for progress; the chat beside it doesn't re-evaluate
/// for that.
private struct MateThreadList: View {
    @Environment(AppStore.self) private var store
    @Environment(\.uiTextScale) private var textScale
    var board: Board
    var selected: UUID?
    var close: () -> Void
    var openMates: () -> Void
    var select: (UUID?) -> Void
    /// Sections the person flipped from their default (folded ones opened, open ones folded), by title.
    @State private var toggled: Set<String> = []

    var body: some View {
        let cards = store.cards(in: board.id)
        let open = ShippingYard.orderedMissions(board: board, cards: cards)
        let steps = ShippingYard.nextSteps(board: board, cards: cards)
        let done = board.allMissions.filter { $0.phase == .done }.sorted { $0.updatedAt > $1.updatedAt }.prefix(5)
        let agentCard = store.agentChatCard(for: board.id)?.id
        let matesOpen = store.matePanel(for: board.id).matesOpen && agentCard == nil
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 7) {
                Image(systemName: ShippingYard.symbol)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
                Text(ShippingYard.title)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                Text("·")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
                Text(board.name)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12)
            .frame(minHeight: DS.BarHeight.workspaceHeader(scale: textScale))
            .background(Theme.toolbar)

            Rectangle().fill(Theme.hairline).frame(height: 1)

            UpNextCard(steps: steps, shipping: open.count, act: act)
                .padding(.horizontal, 10)
                .padding(.top, 10)
                .padding(.bottom, 8)

            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    section("Board")
                    row(title: "Board chat", color: Theme.textFaint, detail: nil, badge: nil,
                        isSelected: selected == nil && agentCard == nil && !matesOpen) {
                        select(nil)
                    }
                    let posts = board.mateMessages?.count ?? 0
                    row(title: "Crew", color: Theme.textFaint, detail: "Message board" + (posts > 0 ? " · \(posts)" : ""),
                        badge: nil, isSelected: matesOpen, action: openMates)
                    section("Missions", count: open.count).padding(.top, 10)
                    if open.isEmpty {
                        Text("No open missions. Ask the captain for one when a job is big.")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                            .padding(.horizontal, 10).padding(.vertical, 4)
                    }
                    ForEach(open) { m in
                        let p = Missions.progress(of: m, cards: cards, board: board)
                        let asks = !m.questions.isEmpty
                        let waiting = YourTurnFocus.waitingCount(for: m, cards: cards, board: board)
                        row(title: m.title, color: asks || m.phase == .approve || waiting > 0 ? Theme.amber : Theme.green,
                            detail: m.shownPhase.label + (p.total > 0 ? " · \(p.done)/\(p.total)" : ""),
                            badge: asks ? "asks" : m.phase == .approve ? "approve" : waiting > 0 ? "\(waiting) waiting" : nil,
                            isSelected: selected == m.id && agentCard == nil && !matesOpen,
                            mention: { Navigator.mention(missionID: m.id, boardID: board.id, store: store) }) { select(m.id) }
                    }
                    ForEach(store.agentChats(for: board.id), id: \.group) { entry in
                        let yourTurn = entry.group == .yourTurn
                        let isOpen = ShippingYard.isSectionOpen(entry.group.title, toggled: toggled,
                                                                holdsSelection: agentCard.map(entry.ids.contains) ?? false)
                        section(entry.group.title, count: entry.ids.count, isOpen: isOpen).padding(.top, 10)
                        let ids = yourTurn ? YourTurnFocus.order(entry.ids, card: { store.card($0) }, board: board) : entry.ids
                        ForEach(isOpen ? ids : [], id: \.self) { id in
                            if let card = store.card(id), let agent = card.agent, agent.canChat {
                                let loop = agent.loopState
                                let loopBadge = (loop?.showsBadge == true) ? loop?.badgeLabel : nil
                                let dotColor = (loop?.isPaused == true) ? Theme.red
                                    : agent.tint(awaitingUser: board.awaitsUser(card))
                                row(title: card.title, color: dotColor,
                                    detail: yourTurn ? YourTurnFocus.detail(for: card, on: board, now: .now)
                                                     : card.linearIssue?.identifier,
                                    badge: loopBadge,
                                    badgeColor: (loop?.isPaused == true) ? Theme.red : Theme.amber,
                                    badgeTextColor: (loop?.isPaused == true) ? Theme.redText : Theme.amberText,
                                    isSelected: agentCard == id,
                                    mention: { Navigator.mention(id, boardID: board.id, store: store) }) {
                                    store.openAgentChat(cardID: id)
                                }
                            }
                        }
                    }
                    if !done.isEmpty {
                        let isOpen = ShippingYard.isSectionOpen("Recently done", toggled: toggled, holdsSelection: false)
                        section("Recently done", count: done.count, isOpen: isOpen).padding(.top, 10)
                        ForEach(isOpen ? Array(done) : []) { m in
                            HStack(spacing: 7) {
                                Image(systemName: "checkmark.circle").dsFont(.micro)
                                Text(m.title).lineLimit(1)
                                Spacer(minLength: 4)
                                Text("done").dsFont(.micro)
                            }
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                            .padding(.horizontal, 10).padding(.vertical, 5)
                            .help(m.goal)
                        }
                    }
                }
                .padding(.horizontal, 6)
                .padding(.bottom, 12)
            }
            Spacer(minLength: 0)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            Button(action: close) {
                HStack(spacing: 6) {
                    Image(systemName: "rectangle.split.3x1")
                    Text("Show board")
                    Text("⎋")
                        .dsFont(.micro, tabular: true)
                        .foregroundStyle(Theme.textFaint)
                }
                .frame(maxWidth: .infinity)
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .keyboardShortcut(.escape, modifiers: [])
            .help("Back to the board (Esc)")
            .padding(10)
        }
        .background(Theme.canvas)
    }

    /// A section header. With `isOpen` given it's an accordion: a chevron and a click that folds or unfolds its rows.
    @ViewBuilder
    private func section(_ title: String, count: Int = 0, isOpen: Bool? = nil) -> some View {
        let header = HStack(spacing: 5) {
            if let isOpen {
                Image(systemName: "chevron.right")
                    .dsFont(.micro, weight: .bold)
                    .foregroundStyle(Theme.textFaint)
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: 9)
            }
            Text(title.uppercased())
                .dsFont(.micro)
                .tracking(0.5)
                .foregroundStyle(Theme.textFaint)
            if count > 0 {
                Text("\(count)")
                    .dsFont(.micro, tabular: true)
                    .foregroundStyle(Theme.textFaint)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(Theme.cardHover))
            }
            if isOpen != nil { Spacer(minLength: 0) }
        }
        .padding(.horizontal, 10).padding(.bottom, 3)
        if let isOpen {
            Button {
                withAnimation(Theme.snappy) {
                    if toggled.contains(title) { toggled.remove(title) } else { toggled.insert(title) }
                }
            } label: { header.contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityLabel("\(title), \(count)")
                .accessibilityValue(isOpen ? "expanded" : "collapsed")
                .help(isOpen ? "Fold \(title)" : "Show \(title)")
        } else {
            header
        }
    }

    /// Opens what a step is about: the mission's chat (where its questions and Approve live) or the card's agent chat.
    private func act(_ step: ShippingYard.Step) {
        switch step {
        case let .answer(id, _, _), let .approve(id, _): select(id)
        case let .card(id, _, _): _ = store.openAgentChat(cardID: id)
        case .inbox: store.openMatePanel(for: board.id, tab: .inbox)
        }
    }

    /// ⌘-click runs `mention` instead of `action`: the chat on the right gets the mission or card, and stays as it is.
    private func row(title: String, color: Color, detail: String?, badge: String?,
                     badgeColor: Color? = nil, badgeTextColor: Color? = nil, isSelected: Bool,
                     mention: (() -> Void)? = nil, action: @escaping () -> Void) -> some View {
        let pillFill = badgeColor ?? Theme.amber
        let pillText = badgeTextColor ?? Theme.amberText
        return Button {
            if let mention, NSEvent.modifierFlags.contains(.command) { mention() } else { action() }
        } label: {
            HStack(spacing: 7) {
                StatusDot(color: color, size: 7)
                VStack(alignment: .leading, spacing: 1) {
                    Text(title)
                        .dsFont(.body, weight: isSelected ? .semibold : .regular)
                        .foregroundStyle(isSelected ? Theme.text : Theme.textDim)
                        .lineLimit(1)
                    if let detail {
                        Text(detail)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textFaint)
                            .lineLimit(1)
                    }
                }
                Spacer(minLength: 4)
                if let badge {
                    Text(badge)
                        .dsFont(.micro)
                        .foregroundStyle(pillText)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1.5)
                        .background(RoundedRectangle(cornerRadius: DS.Radius.sm).fill(pillFill.opacity(Theme.isDark ? 0.14 : 0.11)))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(pillFill.opacity(0.32), lineWidth: 0.75))
                }
            }
            .padding(.horizontal, 9).padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(isSelected ? Theme.selectionFill : Color.clear))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(isSelected ? Theme.selectionBorder : Color.clear, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .modifier(MateMentionHint(active: mention != nil, cornerRadius: DS.Radius.md))
    }
}

/// The top of the yard's left column: the one thing to do next, as a button that opens it, and how many more wait.
/// With nothing waiting it says so, so an empty yard reads as "all good" rather than "nothing here".
private struct UpNextCard: View {
    var steps: [ShippingYard.Step]
    /// Open missions, for the all-clear line.
    var shipping: Int
    var act: (ShippingYard.Step) -> Void

    var body: some View {
        if let next = steps.first {
            Button { act(next) } label: {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 5) {
                        Text("UP NEXT")
                            .dsFont(.micro, weight: .bold)
                            .tracking(0.6)
                            .foregroundStyle(Theme.amberText)
                        Spacer(minLength: 4)
                        if steps.count > 1 {
                            Text("+\(steps.count - 1) more")
                                .dsFont(.micro, tabular: true)
                                .foregroundStyle(Theme.textFaint)
                        }
                    }
                    HStack(alignment: .top, spacing: 8) {
                        Image(systemName: next.symbol)
                            .dsFont(.body, weight: .semibold)
                            .foregroundStyle(Theme.amberText)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(next.action)
                                .dsFont(.body, weight: .semibold)
                                .foregroundStyle(Theme.text)
                                .lineLimit(1)
                            Text(next.subject)
                                .dsFont(.meta)
                                .foregroundStyle(Theme.textDim)
                                .lineLimit(2)
                        }
                        Spacer(minLength: 0)
                        Image(systemName: "arrow.right")
                            .dsFont(.micro, weight: .semibold)
                            .foregroundStyle(Theme.amberText)
                            .padding(.top, 2)
                    }
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.amber.opacity(Theme.isDark ? 0.09 : 0.08)))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.amber.opacity(0.35), lineWidth: 1))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Open it: \(next.action.lowercased()), \(next.subject)")
            .accessibilityLabel("Up next: \(next.action), \(next.subject)")
        } else {
            HStack(spacing: 8) {
                Image(systemName: "checkmark.circle.fill")
                    .dsFont(.body)
                    .foregroundStyle(Theme.green)
                VStack(alignment: .leading, spacing: 1) {
                    Text("Nothing waits on you")
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(Theme.text)
                    Text(shipping == 0 ? "Ask the captain for a mission to start one"
                         : shipping == 1 ? "1 mission shipping" : "\(shipping) missions shipping")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                }
                Spacer(minLength: 0)
            }
            .padding(10)
            .background(RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.green.opacity(0.08)))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.green.opacity(0.25), lineWidth: 1))
            .accessibilityElement(children: .combine)
        }
    }
}

/// The toolbar's Shipping Yard button: the name, and how many things in the yard wait on the person, so the yard is
/// worth a look from the board. Its own view, since it reads every card of the board.
struct ShippingYardToolbarLabel: View {
    @Environment(AppStore.self) private var store
    var board: Board
    /// The yard is on show: the button is filled, so it keeps the toolbar's own color (amber on the fill is unreadable).
    var isOpen: Bool

    var body: some View {
        let waiting = ShippingYard.nextSteps(board: board, cards: store.cards(in: board.id)).count
        Label {
            Text(waiting > 0 ? "\(ShippingYard.title) · \(waiting)" : ShippingYard.title)
        } icon: {
            Image(systemName: ShippingYard.symbol)
        }
        .labelStyle(.titleAndIcon)
        .foregroundColor(waiting > 0 && !isOpen ? Theme.amberText : nil)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(waiting > 0 ? "\(ShippingYard.title), \(waiting) waiting on you" : ShippingYard.title)
    }
}
