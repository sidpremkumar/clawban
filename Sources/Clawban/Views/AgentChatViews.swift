import SwiftUI

extension CardAgent {
    /// Whether Clawban can show the agent's chat in the captain panel: it has a thread (or a live Rex pane) to read.
    var canChat: Bool {
        guard status != .missing, !threadID.isEmpty else { return false }
        return effectiveRuntime == .t3 || (rex != nil && !isSettled)
    }

    /// The agent's thread as the chat views take one.
    var chatLink: MateLink { MateLink(threadID: threadID, link: link, startedAt: startedAt, runtime: runtime, rex: rex) }
}

extension AppStore {
    /// Shows the card's agent chat in its board's captain panel (or Shipping Yard), without leaving for T3 or Rex. Returns
    /// false when there is no chat to show.
    @discardableResult
    func openAgentChat(cardID: UUID) -> Bool {
        guard let card = card(cardID), let agent = card.agent, agent.canChat, let board = board(card.boardID) else { return false }
        if agent.hasUnreadFinish() { markFinishRead(cardID: cardID) }
        selectedBoardID = board.id
        selectedCardID = nil
        updateMatePanel(for: board.id) {
            $0.agentCardID = cardID
            if board.mate == nil || !$0.fullView { $0.isOpen = true }
        }
        return true
    }

    /// The card whose agent chat the board's panel shows; nil (the captain) once the agent or the card is gone.
    func agentChatCard(for boardID: UUID) -> Card? {
        guard let id = matePanel(for: boardID).agentCardID, let card = card(id), card.boardID == boardID,
              !card.pendingArchive, card.agent?.canChat == true else { return nil }
        return card
    }

    /// The board's agents that are at work or waiting on the user, grouped as in the sidebar.
    func agentChats(for boardID: UUID) -> [AgentGroupEntry] {
        let ids = summary(for: boardID).cardIDs
        return agentGroups.compactMap { entry in
            let mine = entry.ids.filter(ids.contains)
            return mine.isEmpty ? nil : AgentGroupEntry(group: entry.group, ids: mine)
        }
    }
}

/// The name of the chat on show; click it to switch between the captain and the board's agents.
struct ChatSwitcher: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var title: String

    var body: some View {
        let groups = store.agentChats(for: board.id)
        if groups.isEmpty {
            label(chevron: false)
        } else {
            Menu {
                if board.mate != nil {
                    Button("Captain", systemImage: "sailboat") { store.updateMatePanel(for: board.id) { $0.agentCardID = nil } }
                }
                ForEach(groups, id: \.group) { entry in
                    Section(entry.group.title) {
                        ForEach(entry.ids, id: \.self) { id in
                            if let card = store.card(id) {
                                Button(MateNotifications.oneLine(card.title, limit: 60)) { store.openAgentChat(cardID: id) }
                                    .disabled(card.agent?.canChat != true)
                            }
                        }
                    }
                }
            } label: {
                label(chevron: true)
            }
            .menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .help("Switch to the captain or an agent's chat")
        }
    }

    private func label(chevron: Bool) -> some View {
        HStack(spacing: 4) {
            Text(title).uiFont(size: 13, weight: .semibold).foregroundStyle(Theme.text).lineLimit(1)
            if chevron { Image(systemName: "chevron.down").uiFont(size: 8, weight: .bold).foregroundStyle(Theme.textFaint) }
        }
        .contentShape(Rectangle())
    }
}

/// A card's agent chat in the captain panel: the same transcript, request forms and composer as the captain's.
struct AgentChatPane: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    var card: Card
    var agent: CardAgent
    /// Closes the panel; nil in the Shipping Yard, which has its own way out.
    var close: (() -> Void)?

    private var workspaceRoot: String? { agent.worktreePath ?? board.rex?.repoPath }

    var body: some View {
        let chat = MateChat.forAgent(agent.threadID, runtime: agent.effectiveRuntime, rex: agent.rex,
                                     workspaceRoot: workspaceRoot, rexRuntime: agents.rexRuntime)
        VStack(spacing: 0) {
            header
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if let loop = agent.loopState, loop.showsBadge {
                let tint = loop.isPaused ? Theme.red : Theme.amber
                HStack(spacing: 8) {
                    Label(loop.badgeLabel, systemImage: loop.kind.symbol)
                        .uiFont(size: 11, weight: .semibold)
                        .foregroundStyle(tint)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(tint.opacity(0.15), in: Capsule())
                    if let summary = loop.summary, !summary.isEmpty {
                        Text(summary)
                            .uiFont(size: 11.5)
                            .foregroundStyle(Theme.textDim)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    Button("Reset Loop & Resume") {
                        CardLoopGuard.reset(cardID: card.id, in: store, reason: "Reset from Agent Chat")
                    }
                    .buttonStyle(CardButtonStyle(tint: tint, prominent: true))
                    .accessibilityLabel("Reset Loop & Resume")
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .background(tint.opacity(0.08))
                Rectangle().fill(tint.opacity(0.25)).frame(height: 1)
            }
            MateConversation(board: board, chat: chat, who: "agent", agentCard: card)
                .id(agent.threadID)
                .frame(maxWidth: ShippingYardView.readableWidth)
                .frame(maxWidth: .infinity)
        }
        .modifier(MateThreadPolling(boardID: board.id, mateLink: agent.chatLink, workspaceRoot: workspaceRoot, updateMateLink: false))
        // It finished while the user is looking at it.
        .onChange(of: agent.lastFinishedAt) {
            if agent.hasUnreadFinish() { store.markFinishRead(cardID: card.id) }
        }
    }

    private var header: some View {
        HStack(spacing: 8) {
            if board.mate != nil {
                Button { store.updateMatePanel(for: board.id) { $0.agentCardID = nil } } label: {
                    Image(systemName: "chevron.left").uiFont(size: 11, weight: .bold).foregroundStyle(Theme.textDim)
                        .frame(width: 16, height: 20).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Back to the captain")
                .accessibilityLabel("Back to the captain")
            }
            ChatSwitcher(board: board, title: card.title)
            Spacer(minLength: 4)
            if !agent.pullRequests.isEmpty {
                AgentChatPRButton(card: card, pullRequests: agent.pullRequests)
            }
            AgentPill(agent: agent, awaitingUser: board.awaitsUser(card)).fixedSize()
            if close != nil {   // the Shipping Yard covers the board
                Button { store.selectedCardID = card.id } label: { Image(systemName: "rectangle.on.rectangle") }
                    .buttonStyle(CompactIconButtonStyle())
                    .help("Show the card")
                    .accessibilityLabel("Show the card")
            }
            AgentOpenIconButton(runtime: agent.effectiveRuntime) {
                let store = store
                Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
            }
            .disabled(!AgentOpener.canOpen(agent: agent))
            if let close {
                Button(action: close) {
                    Image(systemName: "xmark").uiFont(size: 10, weight: .bold).foregroundStyle(Theme.textDim)
                }
                .buttonStyle(.plain)
                .help("Close")
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
    }
}

/// Opens a card's agent chat in the panel, next to the icon that opens it in T3 or Rex.
struct AgentChatIconButton: View {
    @Environment(AppStore.self) private var store
    var cardID: UUID

    var body: some View {
        Button { withAnimation(Theme.springy) { _ = store.openAgentChat(cardID: cardID) } } label: {
            Image(systemName: "bubble.left").uiFont(size: 11.5, weight: .medium)
        }
        .buttonStyle(CompactIconButtonStyle())
        .help("Open the agent's chat here")
        .accessibilityLabel("Open the agent's chat")
    }
}

/// Compact linkable PR button in `AgentChatPane`'s header: opens a single PR directly, or opens `CardPRPopover` for several.
private struct AgentChatPRButton: View {
    @Environment(AgentMonitor.self) private var agents
    var card: Card
    var pullRequests: [PullRequestRef]
    @State private var showing = false
    @State private var hovering = false

    var body: some View {
        let prs = CardPRListLogic.deduplicated(pullRequests)
        let single = prs.count == 1 ? prs[0] : nil
        let singleDetails = single.flatMap { agents.prs.box($0.url).details }
        let agg = PRLogic.aggregate(prs.map { ($0, agents.prs.box($0.url).details) })

        Button {
            if let single {
                PRActions.open(single.url)
            } else {
                showing.toggle()
            }
        } label: {
            HStack(spacing: 4) {
                if let single {
                    PRStateIcon(state: PRLogic.state(single, singleDetails), size: 9.5)
                    Text(verbatim: PRLogic.numberLabel(single.number))
                        .uiFont(size: 10.5, weight: .semibold, design: .monospaced)
                    Image(systemName: "arrow.up.right")
                        .uiFont(size: 8.5, weight: .semibold)
                } else {
                    PRAggregateIcon(aggregate: agg, size: 9.5)
                    Text(verbatim: "\(prs.count) PRs")
                        .uiFont(size: 10.5, weight: .semibold)
                    Image(systemName: "chevron.down")
                        .uiFont(size: 8, weight: .semibold)
                }
            }
            .foregroundStyle(hovering ? Theme.accent : Theme.textDim)
            .padding(.horizontal, 6)
            .padding(.vertical, 2.5)
            .background(Theme.ink.opacity(hovering ? 0.09 : 0.05), in: RoundedRectangle(cornerRadius: 5))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(Theme.hairline, lineWidth: 0.5))
            .fixedSize()
        }
        .buttonStyle(.plain)
        .pointerStyle(.link)
        .onHover { hovering = $0 }
        .help(single.map { "Open PR \(PRLogic.numberLabel($0.number))\n\($0.url)" } ?? "Browse all \(prs.count) pull requests")
        .popover(isPresented: $showing, arrowEdge: .bottom) {
            CardPRPopover(card: card).environment(agents)
        }
        .contextMenu {
            if let single {
                PRRowContextMenu(ref: single)
            } else {
                Button("Browse \(prs.count) Pull Requests…") { showing = true }
            }
        }
    }
}
