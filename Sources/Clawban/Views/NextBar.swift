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

/// The 3 responsive layout tiers used by `NextBar`'s `ViewThatFits(in: .horizontal)`.
enum NextBarTier: CaseIterable, Equatable, Sendable {
    /// Full strip: Primary blocker CTA + width-capped title + headline + N more + inbox + mission filter + mono counters + repo/branch + Linear sync + canvases.
    case full
    /// Medium strip: drops repo/branch, normal Linear sync timestamp, headline, and canvas chips. Keeps Linear sync failure.
    case compact
    /// Narrow strip: drops card title and mission filter. Keeps Primary CTA + N more + mono counters + Linear sync failure.
    case narrow

    var showsTitle: Bool { self != .narrow }
    var showsHeadline: Bool { self == .full }
    var showsRepoAndNormalSync: Bool { self == .full }
    var showsMissionFilter: Bool { self != .narrow }
    /// `"Linear sync failed"` MUST survive every tier.
    var showsLinearSyncError: Bool { true }
}

/// The 32pt zoom-scaled telemetry strip over the board. Answers "what do I do next?" with ONE filled primary blocker CTA,
/// followed by responsive tabular mono counters and sync status across 3 horizontal `ViewThatFits` tiers.
struct NextBar: View {
    @Environment(AppStore.self) private var store
    @Environment(LinearSync.self) private var linear
    @Environment(AgentMonitor.self) private var agents
    @Environment(ThemeStore.self) private var themes
    @Environment(\.uiTextScale) private var textScale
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
        let firstBlocker: (Card, NeedsYou)? = waiting.first.flatMap { id in
            guard let card = store.card(id), let need = NeedsYou.of(card, on: board) else { return nil }
            return (card, need)
        }
        let remainingWaiting = waiting.count > 1 ? Array(waiting.dropFirst()) : []

        return ViewThatFits(in: .horizontal) {
            stripRow(
                tier: .full,
                blocker: firstBlocker,
                remainingWaiting: remainingWaiting,
                inbox: inbox,
                running: running,
                open: summary.openCount
            )
            stripRow(
                tier: .compact,
                blocker: firstBlocker,
                remainingWaiting: remainingWaiting,
                inbox: inbox,
                running: running,
                open: summary.openCount
            )
            stripRow(
                tier: .narrow,
                blocker: firstBlocker,
                remainingWaiting: remainingWaiting,
                inbox: inbox,
                running: running,
                open: summary.openCount
            )
        }
        .padding(.horizontal, 14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .frame(height: DS.BarHeight.telemetryStrip(scale: textScale))
        .background(Theme.canvas)
        .contentShape(Rectangle())
        .overlay(alignment: .bottom) {
            ZStack {
                Rectangle().fill(Theme.hairline).frame(height: 1)
                if linear.isSyncing && board.isLinear {
                    LoadingBar(color: Theme.ink.opacity(0.35))
                }
            }
        }
        .animation(Theme.springy, value: waiting)
        .modifier(MateStatusPolling(mateLink: board.mate, workspaceRoot: board.rex?.repoPath))
    }

    @ViewBuilder
    private func stripRow(
        tier: NextBarTier,
        blocker: (Card, NeedsYou)?,
        remainingWaiting: [UUID],
        inbox: Int,
        running: Int,
        open: Int
    ) -> some View {
        HStack(spacing: tier == .narrow ? 8 : 10) {
            if let (card, need) = blocker {
                primaryBlocker(card, need, tier: tier)
                if !remainingWaiting.isEmpty {
                    more(remainingWaiting)
                }
            }
            if inbox > 0 {
                Button(tier == .narrow ? "\(inbox) inbox" : "\(inbox) in the inbox") {
                    withAnimation(Theme.springy) { store.openMatePanel(for: board.id, tab: .inbox) }
                }
                .buttonStyle(.plain)
                .dsFont(.meta, weight: .medium)
                .foregroundStyle(Theme.text)
                .fixedSize()
                .help("Decisions and actions the minion brought you. Opens the captain panel's Inbox tab.")
            }
            if blocker == nil && inbox == 0 {
                Text("Nothing needs you")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .fixedSize()
            }
            if tier.showsMissionFilter {
                MissionFilterChip(board: board, onSelectCard: onSelectCard)
                    .fixedSize()
            }

            Spacer(minLength: tier == .narrow ? 6 : 10)

            telemetry(tier: tier, running: running, open: open)
        }
        .lineLimit(1)
    }

    private func primaryBlocker(_ card: Card, _ need: NeedsYou, tier: NextBarTier) -> some View {
        let ctaTint = need.failed ? Theme.red : Theme.amber
        let ctaLabel = card.agent?.waitingRequest != nil && !need.failed ? "Answer" : "Show"
        let titleCap: CGFloat = (tier == .full ? 280 : 200) * CGFloat(textScale)
        return HStack(spacing: 8) {
            Button { jump(to: card) } label: {
                Text(ctaLabel)
            }
            .buttonStyle(ActionButtonStyle(tier: .primary, tint: ctaTint))
            .fixedSize()
            .help("Open \(card.title)")

            if tier.showsTitle {
                Text(card.title)
                    .dsFont(.body, weight: .semibold)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .frame(maxWidth: titleCap, alignment: .leading)
                    .layoutPriority(-1)
            }
            if tier.showsHeadline {
                Text(need.headline)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
                    .fixedSize()
            }
        }
        .help("\(card.title) — \(need.detail ?? need.headline)")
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
                .dsFont(.mono)
        }
        .menuStyle(.borderlessButton)
        .tint(Theme.textDim)
        .fixedSize()
        .help("The other cards that wait on you")
    }

    /// Quiet tabular mono telemetry: counts, repo/branch (full tier only), and Linear sync status.
    /// `"Linear sync failed"` survives every tier.
    @ViewBuilder
    private func telemetry(tier: NextBarTier, running: Int, open: Int) -> some View {
        HStack(spacing: tier == .narrow ? 8 : 10) {
            NextBarCounts(board: board, running: running, open: open, onSelectCard: onSelectCard)
                .fixedSize()

            if tier.showsRepoAndNormalSync {
                if let t = board.t3 {
                    Text("\(t.projectTitle) (\(t.baseBranch))")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .fixedSize()
                        .help(t.autoMoveCards ? "Cards move on their own as their agents work" : "Cards stay where you put them")
                } else if let r = board.rex {
                    Text("\(r.repoTitle) (\(r.baseBranch))")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .fixedSize()
                        .help(r.autoMoveCards ? "Cards move on their own as their agents work" : "Cards stay where you put them")
                }
            }

            if let l = board.linear {
                if let err = l.lastSyncError {
                    Text("Linear sync failed")
                        .dsFont(.mono, weight: .semibold)
                        .foregroundStyle(Theme.redText)
                        .fixedSize()
                        .help(err)
                } else if tier.showsRepoAndNormalSync {
                    if let at = l.lastSyncedAt {
                        TimelineView(.periodic(from: at, by: 15)) { _ in
                            Text("Linear synced \(at.formatted(.relative(presentation: .named)))")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textFaint)
                        }
                        .fixedSize()
                        .help(l.projectName ?? l.teamName)
                    } else {
                        Text(l.projectName ?? l.teamName)
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textFaint)
                            .fixedSize()
                    }
                }
            }

            if tier.showsRepoAndNormalSync {
                BoardCanvasChips(board: board)
                    .fixedSize()
            }
        }
    }
}

/// Clickable "1 working · 3 open" (or "3 open") tabular mono counts in `NextBar`. Each count opens `BoardCardRefsPopover`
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
        HStack(spacing: 2) {
            if running > 0 {
                countButton(
                    "\(running) working",
                    filter: .working,
                    help: running == 1 ? "Show the working card" : "Show the \(running) working cards"
                )
                Text("·")
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textFaint.opacity(0.6))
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
