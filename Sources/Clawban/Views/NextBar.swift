import SwiftUI

/// What a card that waits on the user wants, in one sentence. Nil when the card doesn't wait on them.
/// The card and the bar over the board both say it with these words.
struct NeedsYou: Equatable {
    /// "Needs a secret from you", "Agent finished, your turn".
    var headline: String
    /// What exactly, when the agent said: the request's title or the failure.
    var detail: String?
    var failed = false

    static func of(_ card: Card, on board: Board) -> NeedsYou? {
        guard let a = card.agent else { return nil }
        if board.hasLoopPausedAgent(card), let loop = a.loopState {
            return NeedsYou(headline: loop.badgeLabel, detail: loop.summary, failed: true)
        }
        if board.hasFailedAgent(card) {
            let why = T3Failures.summary(a.failure)
            return NeedsYou(headline: "Agent failed", detail: why == "Agent failed" ? nil : why, failed: true)
        }
        if a.needsInput {
            return NeedsYou(headline: a.waitingKind?.headline ?? "Waiting for you", detail: a.waitingRequest)
        }
        if board.awaitsUser(card) { return NeedsYou(headline: "Agent finished, your turn") }
        return nil
    }
}

/// The strip over the board. It answers "what do I do next?" first: the card that waits on the user, what it wants,
/// and how many more there are. Everything else about the board follows in gray.
struct NextBar: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(ThemeStore.self) private var themes
    var board: Board
    /// Reveals (if hidden by Show Done / filter / Shipping Yard) and selects a card clicked in a count popover.
    var onSelectCard: ((Card) -> Void)? = nil
    /// Shows a card that waits on the user: reveals it, scrolls the board to it and pulses it. Falls back to selecting.
    var onJumpToCard: ((Card) -> Void)? = nil

    var body: some View {
        let summary = store.summary(for: board.id)
        let activeIDs = summary.activeIDs
        let boardCardIDs = summary.cardIDs
        var extraStarting = 0
        for id in agents.startingCardIDs where boardCardIDs.contains(id) && !activeIDs.contains(id) {
            extraStarting += 1
        }
        let running = activeIDs.count + extraStarting
        let waiting = summary.needingUserIDs
        let inbox = board.inboxNeedsUserCount

        return ScrollView(.horizontal) {
            HStack(spacing: 14) {
                if let id = waiting.first, let card = store.card(id), let need = NeedsYou.of(card, on: board) {
                    next(card, need)
                    if waiting.count > 1 { more(Array(waiting.dropFirst())) }
                }
                if inbox > 0 {
                    Button("\(inbox) in the inbox") {
                        withAnimation(Theme.springy) { store.openMatePanel(for: board.id, tab: .inbox) }
                    }
                    .buttonStyle(.plain)
                    .fontWeight(.medium)
                    .foregroundStyle(Theme.text)
                    .help("Decisions and actions the minion brought you. Opens the captain panel's Inbox tab.")
                }
                if waiting.isEmpty && inbox == 0 {
                    Text("Nothing needs you").foregroundStyle(Theme.text)
                }
                MissionFilterChip(board: board, onSelectCard: onSelectCard)
                context(running: running, open: summary.openCount)
            }
            // Every item keeps its natural width on one line; when the window is too narrow the
            // bar scrolls sideways instead of wrapping or truncating.
            .lineLimit(1)
            .fixedSize()
            .uiFont(size: 12.5)
            .padding(.horizontal, 16)
            .frame(height: 40)
        }
        .scrollIndicators(.never)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .background(Theme.canvas)
        .contentShape(Rectangle())
        .overlay(alignment: .bottom) {
            ZStack {
                Rectangle().fill(Theme.toolbarBorder).frame(height: 1)
                if linear.isSyncing && board.isLinear { LoadingBar(color: Theme.accent) }
            }
        }
        .animation(Theme.springy, value: waiting)
        .modifier(MateStatusPolling(mateLink: board.mate, workspaceRoot: board.rex?.repoPath))
    }

    private func next(_ card: Card, _ need: NeedsYou) -> some View {
        HStack(spacing: 10) {
            Button { jump(to: card) } label: {
                Text(card.agent?.waitingRequest != nil && !need.failed ? "Answer" : "Show")
            }
            .buttonStyle(CardButtonStyle(tint: need.failed ? Theme.red : Theme.amber, prominent: true))
            .help("Open this card")
            Text(card.title.count > 60 ? card.title.prefix(59) + "…" : card.title)
                .fontWeight(.semibold).foregroundStyle(Theme.text)
            Text(need.headline).foregroundStyle(Theme.textDim)
        }
        .help(need.detail ?? need.headline)
    }

    private func jump(to card: Card) {
        if let onJumpToCard { onJumpToCard(card) } else { store.selectedCardID = card.id }
    }

    private func more(_ ids: [UUID]) -> some View {
        Menu {
            ForEach(ids, id: \.self) { id in
                if let card = store.card(id), let need = NeedsYou.of(card, on: board) {
                    Button("\(card.title): \(need.headline)") { jump(to: card) }
                }
            }
        } label: {
            Text("\(ids.count) more")
        }
        .menuStyle(.borderlessButton)
        .tint(Theme.textDim)
        .fixedSize()
        .help("The other cards that wait on you")
    }

    /// The quiet part: counts, the repo and Linear, plain gray. Only a failed sync gets a color.
    @ViewBuilder
    private func context(running: Int, open: Int) -> some View {
        Group {
            NextBarCounts(board: board, running: running, open: open, onSelectCard: onSelectCard)
            if let t = board.t3 {
                Text("\(t.projectTitle) (\(t.baseBranch))")
                    .help(t.autoMoveCards ? "Cards move on their own as their agents work" : "Cards stay where you put them")
            } else if let r = board.rex {
                Text("\(r.repoTitle) (\(r.baseBranch))")
                    .help(r.autoMoveCards ? "Cards move on their own as their agents work" : "Cards stay where you put them")
            }
            if let l = board.linear {
                if l.lastSyncError != nil {
                    Text("Linear sync failed").foregroundStyle(Theme.red).help(l.lastSyncError ?? "")
                } else if let at = l.lastSyncedAt {
                    TimelineView(.periodic(from: at, by: 15)) { _ in
                        Text("Linear synced \(at.formatted(.relative(presentation: .named)))")
                    }
                    .help(l.projectName ?? l.teamName)
                } else {
                    Text(l.projectName ?? l.teamName)
                }
            }
            BoardCanvasChips(board: board)
        }
        .uiFont(size: 12)
        .foregroundStyle(Theme.textFaint)
    }
}

/// Clickable "1 working, 3 open" (or "3 open") counts in `NextBar`. Each count opens `BoardCardRefsPopover`
/// anchored right under it, pre-filtered to those cards, without reading `store.cards` while closed.
private struct NextBarCounts: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(ThemeStore.self) private var themes
    var board: Board
    var running: Int
    var open: Int
    var onSelectCard: ((Card) -> Void)? = nil
    @State private var activePopover: BoardCardRefFilter?

    var body: some View {
        HStack(spacing: 0) {
            if running > 0 {
                countButton(
                    "\(running) working",
                    filter: .working,
                    help: running == 1 ? "Show the working card" : "Show the \(running) working cards"
                )
                Text(", ").foregroundStyle(Theme.textFaint)
            }
            countButton(
                "\(open) open",
                filter: .open,
                help: open == 0 ? "Show cards on this board"
                    : open == 1 ? "Show the open card" : "Show the \(open) open cards"
            )
        }
        .onChange(of: board.id) { activePopover = nil }
        .onChange(of: running) { _, now in
            if now == 0, activePopover == .working { activePopover = nil }
        }
    }

    private func countButton(_ text: String, filter: BoardCardRefFilter, help: String) -> some View {
        CountRefButton(text: text, help: help, isActive: activePopover == filter) {
            activePopover = activePopover == filter ? nil : filter
        }
        .popover(
            isPresented: Binding(
                get: { activePopover == filter },
                set: { if !$0, activePopover == filter { activePopover = nil } }
            ),
            arrowEdge: .bottom
        ) {
            BoardCardRefsPopover(board: board, initialFilter: filter, onSelectCard: onSelectCard) {
                activePopover = nil
            }
            .environment(store)
            .environment(agents)
            .environment(themes)
        }
    }
}
