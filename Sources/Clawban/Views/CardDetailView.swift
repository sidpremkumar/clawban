import SwiftUI

/// The card popover: fixed 380pt width (expanding to 480pt only for expanded PR lists or inline request forms),
/// 11pt mono breadcrumb header, 14pt title, ONE context-smart filled primary CTA, quiet secondary row, and
/// aligned tabular mono metadata and PR rows.
struct CardDetailView: View {
    /// The single primary CTA for a card in `CardDetailView`. At most one filled primary button renders at a time.
    enum PrimaryCTA: Equatable, Sendable {
        case resetLoop
        case inlineRequest
        case answerInRex
        case restartInRex
        case openChat
        case openExternal(AgentRuntimeKind)
        case startAgent(AgentRuntimeKind)
        case none
    }

    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(LinearSync.self) private var linear
    var cardID: UUID
    @State private var extraInstructions = ""
    /// nil: the board's choice.
    @State private var useWorktree: Bool?
    @State private var useTicketPrompt = true
    @State private var fetchingTicket = false
    @State private var ticketError: String?
    @State private var replyExpanded = false
    @State private var settleError: String?
    @State private var settlingAction = false
    @State private var showingDuePicker = false
    @State private var showingNotes = false
    @State private var showingStartOptions = false
    @State private var rexRepoError: String?
    @State private var localRepos: [LocalRepo] = []
    @State private var startRuntimeOverride: AgentRuntimeKind? = nil
    @State private var prListExpanded = false
    @State private var showingBlockedRequest = false
    @State private var t3Providers: [T3Provider] = []
    @State private var t3ModelSelection: T3ThreadModelSelection?
    @State private var defaultT3ModelSelection: T3ThreadModelSelection?

    static let width: CGFloat = 380
    static let expandedWidth: CGFloat = 480

    /// Resolves the single context-smart primary CTA so `CardDetailView` never renders competing filled primary buttons.
    /// Priority: loop blocker -> inline T3 request (form owns CTA) -> Rex waiting -> Rex failed/missing restart ->
    /// Open chat -> Open in T3/Rex -> Start agent.
    static func primaryCTA(
        for card: Card,
        on board: Board,
        runtimeOverride: AgentRuntimeKind? = nil
    ) -> PrimaryCTA {
        guard let a = card.agent else {
            let runtime = resolvedStartRuntime(for: card, on: board, override: runtimeOverride)
            return .startAgent(runtime)
        }
        let isRex = a.effectiveRuntime == .rex
        let rexPaneGone = isRex && (a.status == .missing || a.isSettled)

        if a.loopState?.showsBadge == true {
            return .resetLoop
        }
        if !isRex && a.needsInput && a.waitingRequest != nil {
            return .inlineRequest
        }
        if isRex && a.needsInput {
            return .answerInRex
        }
        if isRex && (a.status == .failed || a.status == .missing) && (card.rex ?? board.rex) != nil {
            return .restartInRex
        }
        if a.canChat {
            return .openChat
        }
        if !rexPaneGone {
            return .openExternal(a.effectiveRuntime)
        }
        return .none
    }

    static func resolvedStartRuntime(
        for card: Card,
        on board: Board,
        override: AgentRuntimeKind? = nil
    ) -> AgentRuntimeKind {
        if card.rex != nil { return .rex }
        if card.t3 != nil { return .t3 }
        if let override, !board.hasAgentWorkspace { return override }
        return RuntimeRegistry.interactiveRuntime(for: board)
    }

    /// True when the card has a live T3 inline request waiting to be answered.
    static func hasPendingInlineRequest(_ card: Card) -> Bool {
        guard let a = card.agent else { return false }
        return a.effectiveRuntime != .rex && a.needsInput && a.waitingRequest != nil
    }

    /// True when `ThreadRequestsView` is rendered on screen: directly when `.inlineRequest` owns the primary CTA,
    /// or when explicitly disclosed under a higher-priority loop blocker.
    static func showsInlineRequestForm(
        for card: Card,
        cta: PrimaryCTA,
        disclosedUnderBlocker: Bool
    ) -> Bool {
        guard hasPendingInlineRequest(card) else { return false }
        return cta == .inlineRequest || disclosedUnderBlocker
    }

    /// Expands to `480pt` ONLY when the PR list is expanded or an inline request form is visible and needs space.
    static func resolvedWidth(prListExpanded: Bool, prCount: Int, hasInlineRequest: Bool) -> CGFloat {
        let wantsWidePRs = prListExpanded && prCount > CardPRListLogic.compactLimit
        return (wantsWidePRs || hasInlineRequest) ? expandedWidth : width
    }

    var body: some View {
        if let card = store.card(cardID), let board = store.board(card.boardID) {
            let cta = Self.primaryCTA(for: card, on: board, runtimeOverride: startRuntimeOverride)
            let prCount = card.agent?.pullRequests.count ?? 0
            let expandedPRs = prListExpanded && prCount > CardPRListLogic.compactLimit
            let hasInlineRequest = Self.showsInlineRequestForm(
                for: card,
                cta: cta,
                disclosedUnderBlocker: showingBlockedRequest
            )
            let targetWidth = Self.resolvedWidth(prListExpanded: prListExpanded, prCount: prCount, hasInlineRequest: hasInlineRequest)

            VStack(alignment: .leading, spacing: 10) {
                header(card, board)
                if let a = card.agent {
                    agentBlock(card, a, board, cta: cta, showingInlineRequest: hasInlineRequest)
                } else {
                    startBlock(card, board)
                }
                metadataSection(card, board)
                if let a = card.agent, !a.pullRequests.isEmpty {
                    PullRequestList(
                        pullRequests: a.pullRequests,
                        style: expandedPRs ? .wide : .compact,
                        isExpanded: expandedPRs,
                        onToggleExpand: { withAnimation(Theme.snappy) { prListExpanded.toggle() } }
                    )
                }
                notesBlock(card)
            }
            .padding(12)
            .frame(width: targetWidth)
            .animation(Theme.snappy, value: targetWidth)
            .onAppear { localRepos = LocalRepoDefaults.load() }
            .onChange(of: cardID) { _, _ in
                t3ModelSelection = nil
                defaultT3ModelSelection = nil
            }
            .task(id: "\(cardID)|\(showingStartOptions)|\(AppStore.effectiveT3(card, board)?.projectID ?? "")") {
                guard showingStartOptions, card.agent == nil else { return }
                if t3Providers.isEmpty && !ClawbanApp.isTesting {
                    if ClawbanApp.isDemo {
                        let loaded = await Task.detached { T3Models.load() }.value
                        t3Providers = loaded.isEmpty ? T3Models.demoProviders : loaded
                    } else if T3Client.isInstalled {
                        t3Providers = await Task.detached { T3Models.load() }.value
                    }
                }
                if let configured = T3Client.configuredModel(for: .agent, board: board) {
                    defaultT3ModelSelection = T3ThreadModelSelection(provider: configured.provider, model: configured.model)
                    return
                }
                if ClawbanApp.isDemo {
                    defaultT3ModelSelection = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5",
                                                                     options: [.init(id: "effort", value: .string("high"))])
                    return
                }
                guard let projectID = AppStore.effectiveT3(card, board)?.projectID,
                      !ClawbanApp.isTesting, T3Client.isInstalled else {
                    defaultT3ModelSelection = nil
                    return
                }
                let resolved = await Task.detached { await T3Client.resolveModelSelection(projectID: projectID) }.value
                guard !Task.isCancelled else { return }
                defaultT3ModelSelection = resolved
            }
        } else {
            Color.clear.frame(width: 1, height: 1)
        }
    }

    private func binding<T>(_ card: Card, _ key: WritableKeyPath<Card, T>) -> Binding<T> {
        Binding(
            get: { store.card(cardID)?[keyPath: key] ?? card[keyPath: key] },
            set: { value in
                guard var c = store.card(cardID) else { return }
                c[keyPath: key] = value
                store.updateCard(c)
            })
    }

    private func close() { store.selectedCardID = nil }

    // MARK: Header (11pt mono breadcrumb + 14pt title)

    private func header(_ card: Card, _ board: Board) -> some View {
        let col = board.columns.first { $0.id == card.columnID }
        return VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .center, spacing: 5) {
                if let l = card.linearIssue {
                    Button { LinearOpener.open(url: l.url, identifier: l.identifier) } label: {
                        HStack(spacing: 3) {
                            Text(verbatim: l.identifier).dsFont(.mono, weight: .semibold)
                            Image(systemName: "arrow.up.right").dsFont(.micro, weight: .semibold)
                        }
                        .foregroundStyle(Theme.textDim)
                    }
                    .buttonStyle(.plain)
                    .pointerStyle(.link)
                    .help(card.linear == nil ? "Open the ticket. Not synced: edits here stay on this board." : "Open \(l.identifier)")
                    breadcrumbSeparator
                }
                if let col {
                    HStack(spacing: 4) {
                        StatusDot(color: Theme.accent(for: col), size: 6)
                        Text(col.name)
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textDim)
                            .lineLimit(1)
                    }
                }
                if card.priority != .none {
                    breadcrumbSeparator
                    Text(card.priority.label)
                        .dsFont(.mono)
                        .foregroundStyle(card.priority.semanticTextColor)
                        .lineLimit(1)
                }
                Spacer(minLength: 4)
                if let a = card.agent {
                    AgentPill(agent: a, awaitingUser: board.awaitsUser(card))
                        .fixedSize()
                }
                Menu {
                    cardMenuItems(card, board)
                } label: {
                    Image(systemName: "ellipsis")
                        .dsFont(.meta, weight: .bold)
                        .foregroundStyle(Theme.textDim)
                        .frame(width: 24, height: 22)
                        .background(Theme.ink.opacity(0.05), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                        .contentShape(Rectangle())
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .help("More: hands-off, settle, detach, PR labels, delete…")
                .accessibilityLabel("Card actions")
            }

            TextField("", text: binding(card, \.title), prompt: Text("Title"), axis: .vertical)
                .labelsHidden()
                .dsFont(.title)
                .foregroundStyle(Theme.text)
                .textFieldStyle(.plain)
                .lineLimit(1...3)
                .accessibilityLabel("Card title")
        }
    }

    private var breadcrumbSeparator: some View {
        Text("·")
            .dsFont(.mono)
            .foregroundStyle(Theme.textFaint.opacity(0.65))
    }

    @ViewBuilder
    private func cardMenuItems(_ card: Card, _ board: Board) -> some View {
        let id = card.id
        if let a = card.agent {
            Button("Refresh status") { Task { await agents.refresh(cardID: id) } }
            if let path = a.worktreePath {
                Button("Reveal worktree") {
                    NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
                }
            }
            if a.effectiveRuntime == .rex {
                if !a.isSettled && !a.status.isActive {
                    Button("Settle pane") {
                        Task { await settleRex(cardID: id, removeWorktree: false, keepForks: false) }
                    }
                    if a.worktreePath != nil, let kind = a.rex?.worktreeKind, kind != .none {
                        Button("Settle pane & remove worktree") {
                            Task { await settleRex(cardID: id, removeWorktree: true, keepForks: false) }
                        }
                    }
                }
            } else if a.isSettled || !a.status.isActive {
                Button(a.isSettled ? "Unsettle thread" : "Settle thread") {
                    Task { settleError = await agents.setSettled(!a.isSettled, cardID: id) }
                }
            }
            if Self.boardAllowsAutoMove(card: card, board: board) {
                Toggle("Auto-move with agent", isOn: Binding(
                    get: { card.movesWithAgent },
                    set: { store.setAutoMove($0, cardID: id) }
                ))
            }
            if a.loopState != nil {
                Button("Reset Loop & Resume") {
                    CardLoopGuard.reset(cardID: id, in: store, reason: "Reset from Card Detail")
                }
            }
            Button(a.effectiveRuntime == .rex ? "Detach pane" : "Detach thread") { agents.detach(cardID: id) }
            Divider()
        }
        Toggle("Hands-off: the captain leaves this card alone", isOn: Binding(
            get: { card.isHandsOff },
            set: { store.setHandsOff($0, cardID: id) }
        ))
        if card.agent != nil || AppStore.effectiveWorkspaceRoot(card, board) != nil {
            Button("PR labels…") {
                close()
                NotificationCenter.default.post(name: .editCardPRLabels, object: id)
            }
        }
        if card.canLinkLinearIssue {
            Button("Link Linear ticket…") {
                close()
                NotificationCenter.default.post(name: .linkLinearIssue, object: id)
            }
        }
        if board.isLinear, card.linearIssue == nil, card.isLocalOnly {
            Button("Create Linear ticket") { store.createLinearTicket(for: id) }
        }
        Divider()
        Button(card.linear != nil ? "Delete card (archives the Linear issue)" : "Delete card", role: .destructive) {
            close()
            store.deleteCard(id)
        }
    }

    static func boardAllowsAutoMove(card: Card, board: Board) -> Bool {
        let target = card.effectiveRuntime ?? board.effectiveRuntime
        if target == .rex {
            return (card.rex ?? board.rex)?.autoMoveCards == true
        }
        return AppStore.effectiveT3(card, board)?.autoMoveCards == true
    }

    static func isForkRefusalError(_ message: String) -> Bool {
        let lower = message.lowercased()
        return lower.contains("keep-forks") || lower.contains("fork")
    }

    private func settleRex(cardID: UUID, removeWorktree: Bool, keepForks: Bool) async {
        settlingAction = true
        defer { settlingAction = false }
        settleError = await agents.setSettled(true, cardID: cardID, removeWorktree: removeWorktree, keepForks: keepForks)
    }

    // MARK: Agent Focus Block (ONE primary CTA + quiet secondary row)

    @ViewBuilder
    private func agentBlock(_ card: Card, _ a: CardAgent, _ board: Board, cta: PrimaryCTA, showingInlineRequest: Bool) -> some View {
        let yourTurn = board.awaitsUser(card)
        let withMate = board.mateHasIt(card)
        let isRex = a.effectiveRuntime == .rex
        let rexPaneGone = isRex && (a.status == .missing || a.isSettled)
        let hasPendingT3Request = Self.hasPendingInlineRequest(card)
        // If the user explicitly discloses a pending request form under a loop blocker, the form owns the single
        // filled primary CTA while open so two filled primary buttons never appear together.
        let resetIsPrimary = cta == .resetLoop && !showingInlineRequest

        // Blocker / Focus section (owns the single primary CTA when blocked or loop-paused).
        if let loop = a.loopState, loop.showsBadge {
            let tint = loop.isPaused ? Theme.red : Theme.amber
            let textTint = loop.isPaused ? Theme.redText : Theme.amberText
            VStack(alignment: .leading, spacing: 7) {
                HStack(spacing: 6) {
                    HStack(spacing: 4) {
                        Image(systemName: loop.kind.symbol).dsFont(.micro, weight: .semibold)
                        Text(loop.badgeLabel).dsFont(.micro, weight: .semibold)
                    }
                    .foregroundStyle(textTint)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(tint.opacity(0.32), lineWidth: 0.75))
                    Spacer(minLength: 4)
                    Text("\(loop.bounceCount) \(loop.bounceCount == 1 ? "bounce" : "bounces")")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textDim)
                }
                if let summary = loop.summary, !summary.isEmpty {
                    Text(summary)
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textDim)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if loop.isPaused {
                    Text("Automated steering and nudges are paused until reset, passing checks, or a human reply.")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Button {
                    CardLoopGuard.reset(cardID: card.id, in: store, reason: "Reset from Card Detail")
                } label: {
                    Label("Reset Loop & Resume", systemImage: "arrow.counterclockwise")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(ActionButtonStyle(tier: resetIsPrimary ? .primary : .secondary,
                                               tint: resetIsPrimary ? tint : textTint))
                .keyboardShortcut(resetIsPrimary ? .defaultAction : .init(.return, modifiers: [.command, .shift]))
                .help("Clear the loop circuit breaker, resolve its linked Inbox item, and resume automated steering")
                .accessibilityLabel("Reset Loop & Resume")
            }
            .padding(10)
            .background(tint.opacity(0.07), in: RoundedRectangle(cornerRadius: DS.Radius.lg))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(tint.opacity(0.32), lineWidth: 1))
        }

        if hasPendingT3Request {
            if cta == .inlineRequest {
                // The approval, question or secret the T3 agent waits on, answerable right here.
                // Its inline form owns the single filled primary CTA and expands the popover to 480pt.
                ThreadRequestsView(threadID: a.threadID, link: a.link, maxHeight: 220, listMaxHeight: 460,
                                   onAnswered: { Task { await agents.refresh(cardID: card.id) } })
            } else {
                // Dual state (e.g. loop-paused + pending T3 request): keep collapsed behind a quiet disclosure so
                // only one primary CTA renders at 380pt, expanding to 480pt if disclosed.
                VStack(alignment: .leading, spacing: 6) {
                    Button {
                        withAnimation(Theme.snappy) { showingBlockedRequest.toggle() }
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "chevron.right")
                                .dsFont(.micro, weight: .bold)
                                .rotationEffect(.degrees(showingBlockedRequest ? 90 : 0))
                            Text(a.waitingRequest.map { "Pending request: \($0)" } ?? "Pending agent request")
                                .dsFont(.meta, weight: .medium)
                                .lineLimit(1)
                                .truncationMode(.tail)
                            Spacer(minLength: 4)
                            Text(showingBlockedRequest ? "Hide" : "Show")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.textFaint)
                        }
                        .foregroundStyle(Theme.amberText)
                        .padding(.horizontal, 9)
                        .padding(.vertical, 6)
                        .background(Theme.amber.opacity(0.06), in: RoundedRectangle(cornerRadius: DS.Radius.md))
                        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.amber.opacity(0.28), lineWidth: 1))
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help("This agent also has a pending request. Expand to answer it directly.")

                    if showingBlockedRequest {
                        ThreadRequestsView(threadID: a.threadID, link: a.link, maxHeight: 220, listMaxHeight: 460,
                                           onAnswered: { Task { await agents.refresh(cardID: card.id) } })
                    }
                }
            }
        }

        if isRex, a.needsInput {
            HStack(spacing: 8) {
                Label(a.waitingRequest ?? "Waiting for your input in Rex", systemImage: "hand.raised.fill")
                    .dsFont(.meta, weight: .medium)
                    .foregroundStyle(Theme.amberText)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 4)
                Button {
                    let store = store
                    Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                    close()
                } label: { AgentOpenLabel(runtime: .rex, text: "Answer in Rex") }
                .buttonStyle(ActionButtonStyle(tier: cta == .answerInRex ? .primary : .secondary,
                                               tint: cta == .answerInRex ? Theme.amber : Theme.amberText))
                .accessibilityLabel("Open waiting agent in Rex")
            }
            .padding(9)
            .background(Theme.amber.opacity(0.07), in: RoundedRectangle(cornerRadius: DS.Radius.lg))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.amber.opacity(0.32), lineWidth: 1))
        }

        if a.status == .failed || (isRex && a.status == .missing) {
            VStack(alignment: .leading, spacing: 6) {
                Label(a.status == .missing ? "Rex pane no longer exists."
                      : (a.failure.map { String($0.prefix(140)) } ?? T3Failures.genericMessage),
                      systemImage: "xmark.octagon.fill")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.redText)
                    .lineLimit(3)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                if isRex {
                    FlowLayout(spacing: 6) {
                        if (card.rex ?? board.rex) != nil {
                            Button("Restart in Rex") {
                                Task { await agents.startAgent(cardID: card.id) }
                            }
                            .buttonStyle(ActionButtonStyle(tier: cta == .restartInRex ? .primary : .secondary,
                                                           tint: cta == .restartInRex ? Theme.amber : Theme.amberText))
                        }
                        if let wt = a.worktreePath, !wt.isEmpty {
                            Button("Open Worktree") {
                                NSWorkspace.shared.open(URL(fileURLWithPath: wt))
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                            .accessibilityLabel("Open Rex worktree in Finder")
                        }
                        Button("Detach pane") { agents.detach(cardID: card.id) }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                    }
                }
            }
        }

        // Navigation / Chat action row: filled primary when no blocker owns CTA; quiet secondary otherwise.
        if a.canChat || !rexPaneGone {
            HStack(spacing: 6) {
                if a.canChat {
                    let isPrimary = cta == .openChat
                    Button {
                        withAnimation(Theme.springy) { _ = store.openAgentChat(cardID: card.id) }
                    } label: {
                        Label("Open chat", systemImage: "bubble.left.fill")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ActionButtonStyle(tier: isPrimary ? .primary : .secondary))
                    .help("Open the agent's chat in the captain panel (Return)")
                    AgentOpenIconButton(runtime: a.effectiveRuntime) {
                        let store = store
                        Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                        close()
                    }
                    .disabled(!AgentOpener.canOpen(agent: a))
                } else if !rexPaneGone {
                    let isPrimary = cta == .openExternal(a.effectiveRuntime)
                    Button {
                        let store = store
                        Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
                        close()
                    } label: {
                        AgentOpenLabel(runtime: a.effectiveRuntime)
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ActionButtonStyle(tier: isPrimary ? .primary : .secondary))
                    .help(isRex ? "Focus this card's pane in Rex (Return)" : "Open this card's thread in T3 Code (Return)")
                }
            }
        }

        if yourTurn {
            Text("Finished without a PR — your turn.")
                .dsFont(.meta)
                .foregroundStyle(Theme.amberText)
                .help(YourTurn.help)
        } else if withMate {
            Text("Finished without a PR — the captain has it and will bring it to you if it needs you.")
                .dsFont(.meta)
                .foregroundStyle(Theme.textDim)
                .help(YourTurn.withMateHelp)
        }

        if let msg = a.lastMessage, !msg.isEmpty {
            Button { replyExpanded.toggle() } label: {
                Text(String(msg.prefix(600)))
                    .dsFont(.body)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(replyExpanded ? 12 : 3)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .buttonStyle(.plain)
            .help("Latest reply — click to \(replyExpanded ? "collapse" : "expand")")
            .accessibilityLabel("Latest agent reply")
            .accessibilityHint("Click to \(replyExpanded ? "collapse" : "expand")")
        }

        if let settleError {
            VStack(alignment: .leading, spacing: 6) {
                Text(settleError)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.redText)
                    .textSelection(.enabled)
                if isRex {
                    let isMultiPane = (a.rex?.paneCount ?? 1) > 1
                    FlowLayout(spacing: 6) {
                        if Self.isForkRefusalError(settleError) {
                            // Destructive fork-cleanup action is demoted to red hairline secondary (never filled primary).
                            Button("Delete with --keep-forks") {
                                Task { await settleRex(cardID: card.id, removeWorktree: true, keepForks: true) }
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary, tint: Theme.redText))
                            .disabled(settlingAction)
                        }
                        if !isMultiPane, a.worktreePath != nil, let kind = a.rex?.worktreeKind, kind != .none {
                            Button("Retry worktree removal") {
                                Task { await settleRex(cardID: card.id, removeWorktree: true, keepForks: false) }
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                            .disabled(settlingAction)
                            Button("Settle pane only") {
                                Task { await settleRex(cardID: card.id, removeWorktree: false, keepForks: false) }
                            }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                            .disabled(settlingAction)
                        }
                        Button("Detach anyway") {
                            agents.detach(cardID: card.id)
                            self.settleError = nil
                        }
                        .buttonStyle(ActionButtonStyle(tier: .secondary))
                        .disabled(settlingAction)
                    }
                }
            }
        }
    }

    // MARK: Start an agent

    @ViewBuilder
    private func startBlock(_ card: Card, _ board: Board) -> some View {
        let canPickRuntime = RuntimeRegistry.rexEnabled() && T3Client.isInstalled
            && !board.hasAgentWorkspace && card.rex == nil && card.t3 == nil
        let runtime = Self.resolvedStartRuntime(for: card, on: board, override: canPickRuntime ? startRuntimeOverride : nil)
        if canPickRuntime {
            Picker("Runtime", selection: Binding(
                get: { runtime },
                set: { startRuntimeOverride = $0 }
            )) {
                Text("Rex").tag(AgentRuntimeKind.rex)
                Text("T3 Code").tag(AgentRuntimeKind.t3)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .controlSize(.small)
            .accessibilityLabel("Agent runtime")
        }
        if runtime == .rex {
            rexStartBlock(card, board)
        } else {
            t3StartBlock(card, board)
        }
    }

    @ViewBuilder
    private func rexStartBlock(_ card: Card, _ board: Board) -> some View {
        let rex = card.rex ?? board.rex
        let ticket = card.linearIssue
        let fromTicket = ticket != nil && useTicketPrompt
        if rex == nil {
            HStack(spacing: 6) {
                Menu {
                    if localRepos.isEmpty {
                        Text("No registered local repositories")
                    } else {
                        ForEach(localRepos) { repo in
                            Button("\(repo.title) — \(T3ProjectPicker.abbreviate(repo.repoPath))") {
                                set(\.rex, RexWorkspaceLink(repoPath: repo.repoPath, repoTitle: repo.title,
                                                            baseBranch: repo.defaultBranch, useClove: repo.isCloveInitialized))
                            }
                        }
                    }
                    Divider()
                    Button("Choose folder…") { pickRexFolderForCard() }
                } label: {
                    HStack(spacing: 6) {
                        RexLogo(size: 13)
                        Text("Choose a Rex repo…").foregroundStyle(Theme.amberText)
                        MenuChevron()
                    }
                    .dsFont(.meta, weight: .medium)
                }
                .menuStyle(.button)
                .buttonStyle(.plain)
                .menuIndicator(.hidden)
                .padding(.horizontal, 8).padding(.vertical, 5)
                .background(Theme.ink.opacity(0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
                .fixedSize()
                .accessibilityLabel("Choose Rex repository for card")
            }
        }
        if let rexRepoError {
            Text(rexRepoError).dsFont(.meta).foregroundStyle(Theme.redText)
        }
        if fetchingTicket || agents.startingCardIDs.contains(card.id) {
            HStack(spacing: 6) {
                Spinner(color: Theme.indigo)
                Text(fetchingTicket ? "Fetching \(ticket?.identifier ?? "the ticket")…" : "Starting Rex pane…")
                    .dsFont(.meta).foregroundStyle(Theme.textDim)
            }
        } else {
            HStack(spacing: 6) {
                Button {
                    if fromTicket, let ticket { startFromTicket(card.id, ticket) } else {
                        let extra = extraInstructions
                        Task { await agents.startAgent(cardID: card.id, extraInstructions: extra, useWorktree: useWorktree) }
                    }
                } label: {
                    Label("Start in Rex", systemImage: "play.fill").frame(maxWidth: .infinity)
                }
                .buttonStyle(ActionButtonStyle(tier: .primary))
                .keyboardShortcut(.defaultAction)
                .disabled(rex == nil || (fromTicket && linear.client == nil))
                .help(rex == nil ? "Pick a local git repository first."
                      : fromTicket && linear.client == nil ? "Connect Linear in Settings to fetch the ticket."
                      : fromTicket ? "Starts a Rex pane with the Linear ticket as the prompt." : "Starts a Rex pane with the card as the prompt.")
                .accessibilityLabel("Start agent in Rex")
                Button { showingStartOptions.toggle() } label: {
                    Image(systemName: "slider.horizontal.3")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Start options")
                .accessibilityLabel("Start options")
            }
        }
        if showingStartOptions {
            TextField("Extra instructions (optional)", text: $extraInstructions, axis: .vertical)
                .lineLimit(1...4)
                .panelField()
            Toggle("New worktree off \(rex?.baseBranch ?? "main")",
                   isOn: Binding(get: { useWorktree ?? rex?.usesWorktrees ?? true }, set: { useWorktree = $0 }))
                .toggleStyle(.checkbox).dsFont(.body)
            if ticket != nil {
                Toggle("Linear ticket as the prompt", isOn: $useTicketPrompt)
                    .toggleStyle(.checkbox).dsFont(.body).disabled(fetchingTicket)
            }
        }
        if let ticketError {
            Label(ticketError, systemImage: "exclamationmark.triangle.fill")
                .dsFont(.meta).foregroundStyle(Theme.amberText)
                .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
        }
    }

    private func pickRexFolderForCard() {
        rexRepoError = nil
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "Choose Repository"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let path = url.path
        Task {
            let cloveRepos = await LocalRepoDefaults.cloveInitializedRepos()
            let res: Result<LocalRepo, Error> = await Task.detached {
                Result { try LocalRepoDefaults.register(folderPath: path, cloveRepos: cloveRepos) }
            }.value
            switch res {
            case .success(let repo):
                localRepos = LocalRepoDefaults.load()
                set(\.rex, RexWorkspaceLink(repoPath: repo.repoPath, repoTitle: repo.title,
                                            baseBranch: repo.defaultBranch, useClove: repo.isCloveInitialized))
            case .failure(let err):
                rexRepoError = err.localizedDescription
            }
        }
    }

    @ViewBuilder
    private func t3StartBlock(_ card: Card, _ board: Board) -> some View {
        let t3 = AppStore.effectiveT3(card, board)
        if t3 == nil && !T3Client.isInstalled {
            Text("T3 Code isn't installed (~/.t3/bin/t3).").dsFont(.meta).foregroundStyle(Theme.textDim)
        } else {
            let ticket = card.linearIssue
            let fromTicket = ticket != nil && useTicketPrompt
            if t3 == nil {
                T3ProjectPicker(selected: t3) { set(\.t3, T3Link.link(for: $0, board: board.t3)) }
            }
            if fetchingTicket || agents.startingCardIDs.contains(card.id) {
                HStack(spacing: 6) {
                    Spinner(color: Theme.indigo)
                    Text(fetchingTicket ? "Fetching \(ticket?.identifier ?? "the ticket")…" : "Starting thread…")
                        .dsFont(.meta).foregroundStyle(Theme.textDim)
                }
            } else {
                HStack(spacing: 6) {
                    Button {
                        if fromTicket, let ticket { startFromTicket(card.id, ticket) } else {
                            let extra = extraInstructions
                            let model = t3ModelSelection?.choice
                            let options = t3ModelSelection?.options ?? []
                            Task {
                                await agents.startAgent(cardID: card.id, extraInstructions: extra,
                                                        useWorktree: useWorktree, model: model, modelOptions: options)
                            }
                        }
                    } label: {
                        Label("Start agent", systemImage: "play.fill").frame(maxWidth: .infinity)
                    }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
                    .keyboardShortcut(.defaultAction)
                    .disabled(t3 == nil || (fromTicket && linear.client == nil))
                    .help(t3 == nil ? "Pick a T3 Code project first."
                          : fromTicket && linear.client == nil ? "Connect Linear in Settings to fetch the ticket."
                          : fromTicket ? "Starts a thread with the Linear ticket as the prompt." : "Starts a thread with the card as the prompt.")
                    Button { showingStartOptions.toggle() } label: {
                        Image(systemName: "slider.horizontal.3")
                    }
                    .buttonStyle(ActionButtonStyle(tier: .icon))
                    .help("Start options")
                }
            }
            if showingStartOptions {
                if !t3Providers.isEmpty || (t3ModelSelection ?? defaultT3ModelSelection) != nil {
                    HStack(spacing: 6) {
                        Text("Model").dsFont(.meta).foregroundStyle(Theme.textDim)
                        T3SessionModelControls(
                            selection: t3ModelSelection ?? defaultT3ModelSelection,
                            defaultSelection: defaultT3ModelSelection,
                            providers: t3Providers,
                            isOverridden: t3ModelSelection != nil,
                            compact: true,
                            onSelect: { t3ModelSelection = $0 },
                            onResetToDefault: { t3ModelSelection = nil }
                        )
                        Spacer(minLength: 0)
                    }
                }
                TextField("Extra instructions (optional)", text: $extraInstructions, axis: .vertical)
                    .lineLimit(1...4)
                    .panelField()
                Toggle("New worktree off \(t3?.baseBranch ?? "main")",
                       isOn: Binding(get: { useWorktree ?? t3?.usesWorktrees ?? true }, set: { useWorktree = $0 }))
                    .toggleStyle(.checkbox).dsFont(.body)
                if ticket != nil {
                    Toggle("Linear ticket as the prompt", isOn: $useTicketPrompt)
                        .toggleStyle(.checkbox).dsFont(.body).disabled(fetchingTicket)
                }
            }
            if let ticketError {
                Label(ticketError, systemImage: "exclamationmark.triangle.fill")
                    .dsFont(.meta).foregroundStyle(Theme.amberText)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
            }
        }
    }

    /// Fetches the ticket (with comments) and starts the agent with it as the prompt. A failed fetch starts nothing.
    private func startFromTicket(_ cardID: UUID, _ ticket: CardLinear) {
        guard let client = linear.client else {
            ticketError = "Connect Linear in Settings to fetch the ticket."
            return
        }
        let extra = extraInstructions
        let worktree = useWorktree
        let model = t3ModelSelection?.choice
        let options = t3ModelSelection?.options ?? []
        fetchingTicket = true
        ticketError = nil
        Task {
            do {
                let issue = try await client.issue(idOrIdentifier: ticket.issueID, comments: true)
                fetchingTicket = false
                await agents.startAgent(cardID: cardID, extraInstructions: extra, useWorktree: worktree,
                                        promptOverride: AgentMonitor.ticketPrompt(issue, extra: extra, board: store.card(cardID).flatMap { store.board($0.boardID) }),
                                        model: model, modelOptions: options)
            } catch {
                fetchingTicket = false
                ticketError = "Couldn't fetch \(ticket.identifier): \(error.localizedDescription)"
            }
        }
    }

    // MARK: Aligned Tabular Metadata Rows

    private func metadataSection(_ card: Card, _ board: Board) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            metaRow("Status") {
                HStack(spacing: 6) {
                    statusPicker(card, board)
                    priorityPicker(card)
                }
            }
            Rectangle().fill(Theme.hairline.opacity(0.6)).frame(height: 0.5)
            metaRow(card.linearIssue != nil ? "Due / Who" : "Due") {
                HStack(spacing: 6) {
                    dueControl(card)
                    if let l = card.linearIssue {
                        Spacer(minLength: 4)
                        assigneeInline(l.assignee)
                    }
                }
            }
            if let a = card.agent {
                Rectangle().fill(Theme.hairline.opacity(0.6)).frame(height: 0.5)
                metaRow("Runtime") {
                    runtimeMetadataValue(a)
                }
            }
        }
        .background(Theme.ink.opacity(Theme.isDark ? 0.03 : 0.025), in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
    }

    private func metaRow<Value: View>(_ label: String, @ViewBuilder value: () -> Value) -> some View {
        HStack(alignment: .center, spacing: 8) {
            Text(label)
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .frame(width: 64, alignment: .leading)
            value()
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
    }

    @ViewBuilder
    private func runtimeMetadataValue(_ a: CardAgent) -> some View {
        let isRex = a.effectiveRuntime == .rex
        let rexPaneGone = isRex && (a.status == .missing || a.isSettled)
        HStack(spacing: 6) {
            if isRex, let rex = a.rex {
                MonoBadge(text: rex.cli.rawValue)
                Text(rex.blockID.count > 12 ? String(rex.blockID.prefix(12)) : rex.blockID)
                    .dsFont(.mono)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
                    .help(rex.blockID)
                if let panes = rex.paneCount, panes > 1 {
                    MonoBadge(text: "\(panes) panes", tint: Theme.amberText)
                        .accessibilityLabel("\(panes) panes in this Rex window")
                }
                Spacer(minLength: 2)
                if !rexPaneGone, let updated = a.updatedAt {
                    TimelineView(.periodic(from: updated, by: 15)) { ctx in
                        let secs = Int(ctx.date.timeIntervalSince(updated))
                        Text(secs < 60 ? "<1m ago" : updated.formatted(.relative(presentation: .named)))
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textFaint)
                            .lineLimit(1)
                    }
                    .help("Live status updated")
                }
            } else {
                Text(isRex ? "Rex" : "T3")
                    .dsFont(.mono, weight: .semibold)
                    .foregroundStyle(Theme.textDim)
                if let branch = a.branch, !branch.isEmpty {
                    Text("·").dsFont(.mono).foregroundStyle(Theme.textFaint.opacity(0.6))
                    Text(branch)
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .help(branch)
                }
                Spacer(minLength: 2)
                if a.status.isActive {
                    TimelineView(.periodic(from: a.startedAt, by: 60)) { ctx in
                        Text(Elapsed.minutes(ctx.date.timeIntervalSince(a.startedAt)))
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textFaint)
                    }
                } else if let updated = a.updatedAt {
                    Text(updated.formatted(.relative(presentation: .named)))
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                        .lineLimit(1)
                }
            }
        }
    }

    private func assigneeInline(_ assignee: CardAssignee?) -> some View {
        HStack(spacing: 4) {
            if let assignee {
                AssigneeAvatar(assignee: assignee, size: 15)
                Text(assignee.isYou ? "\(assignee.name) (you)" : assignee.name)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
                    .lineLimit(1)
                    .truncationMode(.tail)
            } else {
                Image(systemName: "person.crop.circle.dashed")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
                Text("Unassigned")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
            }
        }
        .help(assignee.map { "Assigned to \($0.name) in Linear" } ?? "No one is assigned in Linear")
    }

    // Status, priority and due are themed buttons, not Picker/DatePicker: native controls were slow to build.
    // The menus and the calendar are built on click.

    private func statusPicker(_ card: Card, _ board: Board) -> some View {
        let col = board.columns.first { $0.id == card.columnID }
        return Menu {
            ForEach(board.columns) { c in
                Button {
                    if c.id != card.columnID { store.moveCard(cardID, toColumn: c.id, byUser: true) }
                } label: {
                    if c.id == card.columnID {
                        Label(c.name, systemImage: "checkmark")
                    } else {
                        Text(c.name)
                    }
                }
            }
        } label: {
            HStack(spacing: 5) {
                StatusDot(color: col.map(Theme.accent(for:)) ?? Theme.textFaint, size: 7)
                Text(col?.name ?? "None")
                MenuChevron()
            }
            .dsFont(.meta, weight: .medium)
            .foregroundStyle(Theme.text)
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .padding(.horizontal, 7).padding(.vertical, 3.5)
        .background(Theme.ink.opacity(0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
        .fixedSize()
        .accessibilityLabel("Card column")
        .accessibilityValue(col?.name ?? "None")
    }

    private func priorityPicker(_ card: Card) -> some View {
        Menu {
            ForEach(Priority.allCases) { p in
                Button { set(\.priority, p) } label: {
                    if p == card.priority {
                        Label(p.label, systemImage: "checkmark")
                    } else {
                        Label(p.label, systemImage: p.symbol)
                    }
                }
            }
        } label: {
            HStack(spacing: 5) {
                Image(systemName: card.priority.symbol).foregroundStyle(card.priority.tint)
                Text(card.priority == .none ? "Priority" : card.priority.label)
                MenuChevron()
            }
            .dsFont(.meta, weight: .medium)
            .foregroundStyle(Theme.text)
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .padding(.horizontal, 7).padding(.vertical, 3.5)
        .background(Theme.ink.opacity(0.04), in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
        .fixedSize()
        .accessibilityLabel("Card priority")
        .accessibilityValue(card.priority.label)
    }

    @ViewBuilder
    private func dueControl(_ card: Card) -> some View {
        if let due = card.dueDate {
            let overdue = DueFormat.isOverdue(due)
            HStack(spacing: 4) {
                Button { showingDuePicker = true } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "calendar")
                        Text(DueFormat.text(due)).dsFont(.mono, weight: overdue ? .semibold : .medium)
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .secondary, tint: overdue ? Theme.redText : nil))
                .accessibilityLabel("Due date")
                .accessibilityValue(DueFormat.text(due))
                .popover(isPresented: $showingDuePicker, arrowEdge: .bottom) {
                    DatePicker("Due", selection: Binding(
                        get: { store.card(cardID)?.dueDate ?? .now },
                        set: { set(\.dueDate, $0) }),
                        displayedComponents: .date)
                        .labelsHidden()
                        .datePickerStyle(.graphical)
                        .padding(10)
                }
                Button { setDue(nil) } label: {
                    Image(systemName: "xmark.circle.fill")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.textFaint)
                }
                .buttonStyle(.plain)
                .help("Remove due date")
                .accessibilityLabel("Remove due date")
            }
        } else {
            Button {
                setDue(Calendar.current.date(bySettingHour: 12, minute: 0, second: 0, of: .now))
                showingDuePicker = true
            } label: {
                Label("Set due", systemImage: "calendar")
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .accessibilityLabel("Set due date")
        }
    }

    private func set<T>(_ key: WritableKeyPath<Card, T>, _ value: T) {
        guard var c = store.card(cardID) else { return }
        c[keyPath: key] = value
        store.updateCard(c)
    }

    private func setDue(_ date: Date?) {
        guard var c = store.card(cardID) else { return }
        c.dueDate = date
        store.updateCard(c)
    }

    // MARK: Notes

    /// Collapsed to a line by default; the card's notes are the agent's brief, rarely edited here.
    private func notesBlock(_ card: Card) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Button { withAnimation(Theme.snappy) { showingNotes.toggle() } } label: {
                HStack(spacing: 5) {
                    Image(systemName: "chevron.right").dsFont(.micro, weight: .bold)
                        .rotationEffect(.degrees(showingNotes ? 90 : 0))
                    Text("Notes").dsFont(.meta, weight: .medium)
                    if !showingNotes {
                        Text(card.notes.isEmpty ? "none" : String(card.notes.prefix(200)).replacingOccurrences(of: "\n", with: " "))
                            .dsFont(.meta).lineLimit(1).foregroundStyle(Theme.textFaint)
                    }
                    Spacer(minLength: 0)
                }
                .foregroundStyle(Theme.textDim)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if showingNotes {
                NotesField(text: binding(card, \.notes))
                    .frame(maxHeight: 260)
            }
        }
    }
}

/// Notes show as plain Text until clicked, then swap to an editor. Building an NSTextView and
/// measuring long notes was the priciest part of opening the panel; Text is nearly free, and long
/// notes only typeset their head until "Show all".
struct NotesField: View {
    @Binding var text: String
    @State private var editing = false
    @State private var expanded = false
    @FocusState private var focused: Bool

    private static let previewChars = 1200
    private static let previewLines = 14

    private var isLong: Bool {
        var chars = 0
        var newlines = 0
        for ch in text {
            chars += 1
            if ch == "\n" { newlines += 1 }
            if chars > Self.previewChars || newlines >= Self.previewLines { return true }
        }
        return false
    }

    var body: some View {
        if editing {
            GrowingTextEditor(text: $text, minHeight: 64, focused: $focused)
                .onAppear { DispatchQueue.main.async { focused = true } }
                .onChange(of: focused) { _, isFocused in if !isFocused { editing = false } }
        } else {
            let long = !expanded && isLong
            VStack(alignment: .leading, spacing: 6) {
                Text(text.isEmpty ? "Add notes…" : (long ? String(text.prefix(Self.previewChars)) : text))
                    .dsFont(.body)
                    .foregroundStyle(text.isEmpty ? Theme.textFaint : Theme.text)
                    .lineLimit(long ? Self.previewLines : nil)
                    .padding(.horizontal, 5)
                    .frame(maxWidth: .infinity, minHeight: 64, alignment: .topLeading)
                    .contentShape(Rectangle())
                    .onTapGesture { editing = true }
                    .pointerStyle(.horizontalText)
                    .accessibilityAddTraits(.isButton)
                    .accessibilityHint("Edit notes")
                if long {
                    Button("Show all") { expanded = true }
                        .buttonStyle(.plain)
                        .dsFont(.meta, weight: .medium)
                        .foregroundStyle(Theme.blue)
                        .padding(.leading, 5)
                }
            }
        }
    }
}

/// A TextEditor that grows with its text instead of scrolling inside the panel, so the panel has
/// a single scroll bar. A hidden Text with the same font sets the height.
struct GrowingTextEditor: View {
    @Binding var text: String
    var minHeight: CGFloat = 80
    var focused: FocusState<Bool>.Binding

    var body: some View {
        ZStack(alignment: .topLeading) {
            Text(text.isEmpty ? " " : text + "\n")
                .dsFont(.body)
                .padding(.horizontal, 5)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .hidden()
            TextEditor(text: $text)
                .dsFont(.body)
                .focused(focused)
                .scrollContentBackground(.hidden)
                .scrollDisabled(true)
                .scrollIndicators(.never)
        }
        .frame(minHeight: minHeight, alignment: .topLeading)
    }
}

/// Lays chips out left to right, wrapping onto new lines. Caches subview measurements across sizeThatFits/placeSubviews.
struct FlowLayout: Layout {
    var spacing: CGFloat = 5

    struct Cache {
        var sizes: [CGSize] = []
    }

    func makeCache(subviews: Subviews) -> Cache {
        Cache(sizes: subviews.map { $0.sizeThatFits(.unspecified) })
    }

    func updateCache(_ cache: inout Cache, subviews: Subviews) {
        cache.sizes = subviews.map { $0.sizeThatFits(.unspecified) }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) -> CGSize {
        if cache.sizes.count != subviews.count { updateCache(&cache, subviews: subviews) }
        let rows = arrange(cache.sizes, width: proposal.width ?? .infinity)
        return CGSize(width: rows.width, height: rows.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) {
        if cache.sizes.count != subviews.count { updateCache(&cache, subviews: subviews) }
        let rows = arrange(cache.sizes, width: bounds.width)
        for (i, p) in rows.origins.enumerated() {
            subviews[i].place(at: CGPoint(x: bounds.minX + p.x, y: bounds.minY + p.y), proposal: .unspecified)
        }
    }

    private func arrange(_ sizes: [CGSize], width: CGFloat) -> (origins: [CGPoint], width: CGFloat, height: CGFloat) {
        var origins: [CGPoint] = []
        origins.reserveCapacity(sizes.count)
        var x: CGFloat = 0, y: CGFloat = 0, rowHeight: CGFloat = 0, maxX: CGFloat = 0
        for size in sizes {
            if x > 0 && x + size.width > width {
                x = 0
                y += rowHeight + spacing
                rowHeight = 0
            }
            origins.append(CGPoint(x: x, y: y))
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
            maxX = max(maxX, x - spacing)
        }
        return (origins, maxX, y + rowHeight)
    }
}
