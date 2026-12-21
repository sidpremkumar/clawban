import SwiftUI

/// A card whose agent is blocked on the user: an approval, a question or a secret. Shown at the top of the inbox.
struct WaitingAgent: Equatable, Identifiable {
    var id: UUID { cardID }
    var cardID: UUID
    var cardTitle: String
    var threadID: String
    var link: String?
    var kind: T3RequestKind?
    var title: String
    var since: Date?
    var runtime: AgentRuntimeKind = .t3
    var rex: RexAgentRef? = nil

    /// The board's cards whose agents wait on a request for the user, longest waiting first.
    static func on(_ cards: [Card]) -> [WaitingAgent] {
        cards.compactMap { c -> WaitingAgent? in
            guard let a = c.agent, a.needsInput, !a.isSettled else { return nil }
            let runtime = a.effectiveRuntime
            if runtime == .rex {
                let title = a.waitingRequest ?? "Waiting for your input in Rex"
                return WaitingAgent(cardID: c.id, cardTitle: MateNotifications.cardLabel(c), threadID: a.threadID,
                                    link: a.link, kind: a.waitingKind, title: title, since: a.updatedAt,
                                    runtime: .rex, rex: a.rex)
            }
            guard let title = a.waitingRequest else { return nil }
            return WaitingAgent(cardID: c.id, cardTitle: MateNotifications.cardLabel(c), threadID: a.threadID,
                                link: a.link, kind: a.waitingKind, title: title, since: a.updatedAt,
                                runtime: .t3, rex: nil)
        }
        .sorted { ($0.since ?? .distantPast) < ($1.since ?? .distantPast) }
    }
}

/// The board inbox in the captain panel: a slim bar above the composer that opens into the agents waiting on the user
/// (each answerable right there) and the open items the minion brought, each with its options, a reply field,
/// Dismiss and "Discuss with captain".
/// It takes plain values (not the board), so a chat poll that redraws the conversation doesn't redraw the tray.
struct InboxTray: View, Equatable {
    var boardID: UUID
    var open: [InboxItem]
    var resolved: [InboxItem]
    /// Agents on the board blocked on the user's approval, answer or secret.
    var waiting: [WaitingAgent] = []
    /// True on boards with captain triage: items wait for the captain to finish reviewing them before counting or showing here.
    var awaitingMateReview: Bool = false
    /// The most the expanded list may take.
    var maxHeight: CGFloat

    @Environment(AppStore.self) private var store
    @Environment(\.uiTextScale) private var textScale
    @State private var expanded = false
    @State private var showResolved = false
    @State private var contentHeight: CGFloat = 0

    static let collapsedBarBaseHeight: CGFloat = 28

    static func collapsedBarHeight(scale: Double = 1) -> CGFloat {
        UIZoom.scaled(collapsedBarBaseHeight, by: scale)
    }

    static func hasBlockingItems(_ items: [InboxItem], waitingCount: Int, awaitingMateReview: Bool = false) -> Bool {
        waitingCount > 0 || split(items, awaitingMateReview: awaitingMateReview).needYou > 0
    }

    nonisolated static func == (a: InboxTray, b: InboxTray) -> Bool {
        a.boardID == b.boardID && a.open == b.open && a.resolved == b.resolved && a.maxHeight == b.maxHeight
            && a.waiting == b.waiting && a.awaitingMateReview == b.awaitingMateReview
    }

    // MARK: Pure logic

    /// Open items ready for the compact tray (excluding items still awaiting captain review when captain triage is active).
    static func visible(_ items: [InboxItem], awaitingMateReview: Bool = false) -> [InboxItem] {
        items.filter { $0.isOpen && (!awaitingMateReview || $0.isHeld || $0.isReviewedByMate) }
    }

    /// Open items, newest first.
    static func sorted(_ items: [InboxItem]) -> [InboxItem] {
        items.filter(\.isOpen).sorted {
            if $0.isHeld != $1.isHeld { return !$0.isHeld }   // the captain's items last
            return $0.createdAt > $1.createdAt
        }
    }

    /// How many open items need the user, and how many are FYIs.
    static func split(_ items: [InboxItem], awaitingMateReview: Bool = false) -> (needYou: Int, fyi: Int) {
        let open = items.filter { $0.isOpen && !$0.isHeld && (!awaitingMateReview || $0.isReviewedByMate) }
        let need = open.filter { $0.kind.needsUser }.count
        return (need, open.count - need)
    }

    /// The collapsed bar's text: "2 need you · 1 fyi"; nil with nothing open that has passed captain triage.
    static func countsText(_ items: [InboxItem], awaitingMateReview: Bool = false) -> String? {
        let (need, fyi) = split(items, awaitingMateReview: awaitingMateReview)
        var parts: [String] = []
        if need > 0 { parts.append("\(need) need you") }
        if fyi > 0 { parts.append("\(fyi) fyi") }
        let held = items.filter(\.isHeld).count
        if held > 0 { parts.append("\(held) with captain") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// The bar's text with waiting agents first: "1 agent waiting · 2 need you".
    static func barText(_ items: [InboxItem], waiting: Int, awaitingMateReview: Bool = false) -> String? {
        let agents = waiting == 0 ? nil : waiting == 1 ? "1 agent waiting" : "\(waiting) agents waiting"
        let rest = countsText(items, awaitingMateReview: awaitingMateReview)
        return [agents, rest].compactMap { $0 }.joined(separator: " · ").nilIfEmpty
    }

    /// The tray shows on the captain's chat when the board has a minion, any items, or an agent waiting on the user.
    static func isVisible(hasMinion: Bool, itemCount: Int, waitingCount: Int = 0) -> Bool {
        hasMinion || itemCount > 0 || waitingCount > 0
    }

    /// The most recent resolved items, newest first.
    static func recentResolved(_ items: [InboxItem], limit: Int = 10) -> [InboxItem] {
        Array(items.filter { !$0.isOpen }
            .sorted { ($0.resolvedAt ?? .distantPast) > ($1.resolvedAt ?? .distantPast) }.prefix(limit))
    }

    // MARK: View

    private var sortedOpen: [InboxItem] { Self.sorted(Self.visible(open, awaitingMateReview: awaitingMateReview)) }

    var body: some View {
        let text = Self.barText(open, waiting: waiting.count, awaitingMateReview: awaitingMateReview)
        let hasResolved = !resolved.isEmpty
        let recent = expanded && hasResolved ? Self.recentResolved(resolved) : []
        VStack(spacing: 0) {
            if text != nil || (hasResolved && expanded) {
                Rectangle().fill(Theme.hairline).frame(height: 1)
            }
            if let text {
                bar(text)
            } else if hasResolved {
                Button { expanded.toggle() } label: {
                    HStack(spacing: 5) {
                        Image(systemName: expanded ? "chevron.down" : "chevron.right").dsFont(.micro)
                        Text(expanded ? "Hide resolved" : "Show resolved")
                        Spacer(minLength: 0)
                    }
                    .dsFont(.meta).foregroundStyle(Theme.textFaint)
                    .padding(.horizontal, 12)
                    .frame(minHeight: Self.collapsedBarHeight(scale: textScale))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            if expanded {
                ScrollView {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(waiting) { w in
                            WaitingAgentRow(agent: w, maxHeight: max(maxHeight * 0.8, 160)).id("waiting-\(w.cardID)")
                        }
                        ForEach(sortedOpen) { item in
                            InboxRow(item: item, boardID: boardID, onDiscussed: { expanded = false })
                                .opacity(item.isHeld ? 0.6 : 1)
                                .id(item.id)
                        }
                        if !recent.isEmpty { resolvedSection(recent) }
                    }
                    .padding(.horizontal, 10).padding(.vertical, 6)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
                }
                .frame(height: min(max(contentHeight, 1), max(maxHeight, 80)))
            }
        }
        .background(Theme.column)
        .onChange(of: store.inboxExpandRequest, initial: true) { _, request in
            guard request == boardID else { return }
            withAnimation(Theme.snappy) { expanded = true }
            store.inboxExpandRequest = nil
        }
    }

    private func bar(_ text: String) -> some View {
        let blocking = Self.hasBlockingItems(open, waitingCount: waiting.count, awaitingMateReview: awaitingMateReview)
        return Button { withAnimation(Theme.snappy) { expanded.toggle() } } label: {
            HStack(spacing: 6) {
                Image(systemName: waiting.isEmpty ? "bell.fill" : "hand.raised.fill")
                    .dsFont(.micro)
                    .foregroundStyle(blocking ? Theme.amberText : Theme.textDim)
                Text(text)
                    .dsFont(.meta, weight: blocking ? .semibold : .medium, tabular: true)
                    .foregroundStyle(blocking ? Theme.text : Theme.textDim)
                Spacer(minLength: 0)
                Image(systemName: expanded ? "chevron.down" : "chevron.up")
                    .dsFont(.micro).foregroundStyle(blocking ? Theme.amberText : Theme.textDim)
            }
            .padding(.horizontal, 12)
            .frame(minHeight: Self.collapsedBarHeight(scale: textScale))
            .background(blocking ? Theme.amber.opacity(Theme.isDark ? 0.10 : 0.08) : Color.clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(expanded ? "Hide the inbox" : "Show what the minion brought")
    }

    private func resolvedSection(_ recent: [InboxItem]) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Button { withAnimation(Theme.snappy) { showResolved.toggle() } } label: {
                HStack(spacing: 5) {
                    Image(systemName: showResolved ? "chevron.down" : "chevron.right").dsFont(.micro)
                    Text(showResolved ? "Hide resolved" : "Show resolved")
                    Spacer(minLength: 0)
                }
                .dsFont(.meta).foregroundStyle(Theme.textFaint).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if showResolved {
                ForEach(recent) { item in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Image(systemName: "checkmark").dsFont(.micro).foregroundStyle(Theme.green)
                        Text(item.displaySummary).lineLimit(1).foregroundStyle(Theme.textDim)
                        Text(item.resolution ?? "").lineLimit(1).foregroundStyle(Theme.textFaint)
                        Spacer(minLength: 0)
                    }
                    .dsFont(.meta)
                }
            }
        }
        .padding(.top, 2)
    }
}

/// One open item. Its own state (reply text, in-flight, error) stays local.
struct InboxRow: View {
    var item: InboxItem
    var boardID: UUID
    var pendingMateReview: Bool = false
    var onDiscussed: () -> Void
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @State private var showMessage = false
    @State private var reply = ""
    @State private var busy = false
    @FocusState private var replyFocused: Bool

    private var send: InboxActions.Send {
        let store = store
        let boardID = boardID
        let agents = agents
        return { threadID, message in
            let currentBoard = await MainActor.run { store.board(boardID) }
            let rexRuntime = await MainActor.run { agents.rexRuntime }
            if let target = [currentBoard?.mate, currentBoard?.minion].compactMap({ $0 }).first(where: { $0.threadID == threadID }),
               target.effectiveRuntime == .rex {
                guard let rexRuntime else { throw RexClient.ClientError.rexUnavailable }
                try await rexRuntime.sendToCoordinator(target, message: message, automated: false)
                return
            }
            if threadID.hasPrefix("rex:") {
                throw RexClient.ClientError.rexUnavailable
            }
            try await T3Client.send(threadID: threadID, message: message)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            header
            if let html = item.html, !html.isEmpty { InboxHTMLCard(html: html, key: item.id) }
            if showMessage { message }
            if !item.choices.isEmpty { options }
            replyField
            FlowLayout(spacing: 6) {
                Button("Dismiss") { run { try await InboxActions.dismiss(item, boardID: boardID, store: store, send: send) } }
                    .fixedSize()
                Button("Discuss with captain") {
                    run {
                        try await InboxActions.discuss(item, boardID: boardID, store: store, send: send)
                        onDiscussed()
                    }
                }
                .fixedSize()
                if let card = linkedAgentCard, card.agent?.canChat == true {
                    Button { store.openAgentChat(cardID: card.id) } label: { Label("Open agent chat", systemImage: "bubble.left") }
                        .fixedSize()
                        .help("Show the card's agent chat here")
                }
                if let board = store.board(boardID), let minion = board.minion,
                   AgentOpener.canOpen(mate: minion, fallbackLink: Self.minionLink(board)) {
                    Button {
                        let fallback = Self.minionLink(board)
                        Task { @MainActor in _ = await AgentOpener.open(mate: minion, fallbackLink: fallback, store: store) }
                    } label: { AgentOpenLabel(runtime: minion.effectiveRuntime, text: "Open minion") }
                    .fixedSize()
                    .help(minion.effectiveRuntime == .rex ? "Open the minion's pane in Rex" : "Open the minion's thread in T3 Code")
                }
                if busy { ProgressView().controlSize(.mini) }
            }
            .buttonStyle(ActionButtonStyle(tier: .secondary))
            .disabled(busy)
        }
        .padding(10)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
    }

    /// The minion's stored link, else its thread id on the captain's link (same T3 environment).
    static func minionLink(_ board: Board?) -> String? {
        guard let minion = board?.minion else { return nil }
        if let link = minion.link { return link }
        guard let mate = board?.mate?.link, let slash = mate.lastIndex(of: "/") else { return nil }
        let id = minion.threadID.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? minion.threadID
        return String(mate[...slash]) + id
    }

    private var linkedAgentCard: Card? {
        item.linkedCardID.flatMap { store.card($0) }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: item.kind.symbol).dsFont(.meta)
                    .foregroundStyle(item.kind.needsUser && !pendingMateReview ? Theme.amberText : Theme.textDim)
                    .help(item.kind.label)
                Text(item.displaySummary).dsFont(.body, weight: .medium).foregroundStyle(Theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 4)
                Text(InboxActions.age(of: item, now: .now)).dsFont(.mono).foregroundStyle(Theme.textFaint)
            }
            HStack(spacing: 8) {
                if let id = item.linkedCardID, let card = store.card(id) { cardChip(card) }
                if hasMessage {
                    Button { withAnimation(Theme.snappy) { showMessage.toggle() } } label: {
                        HStack(spacing: 3) {
                            Image(systemName: showMessage ? "chevron.down" : "chevron.right").dsFont(.micro)
                            Text(showMessage ? "Hide message" : "Full message")
                        }
                        .dsFont(.meta).foregroundStyle(Theme.textDim)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private var hasMessage: Bool {
        // A drawn page says it all; the plain text stays reachable but isn't offered next to it.
        if item.html?.isEmpty == false { return false }
        let d = item.detail.trimmingCharacters(in: .whitespacesAndNewlines)
        return !d.isEmpty && d != item.summary && d != item.displaySummary
    }

    private func cardChip(_ card: Card) -> some View {
        Button {
            let url = DeepLink.card(card.id).url
            if !Navigator.mentionIfCommandHeld(url) { _ = Navigator.handle(url) }
        } label: {
            Label(InboxActions.label(card), systemImage: "rectangle.on.rectangle")
                .dsFont(.mono).lineLimit(1)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(Theme.cyan.opacity(0.12), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.cyan.opacity(0.30), lineWidth: 0.5))
                .foregroundStyle(Theme.cyan)
        }
        .buttonStyle(.plain)
        .help("Show the card")
    }

    private var message: some View {
        MarkdownMessageText(text: item.detail)
            .tint(Theme.cyan)
            .environment(\.openURL, OpenURLAction { ChatLinks.open($0) })
            .opacity(0.92)
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.canvas, in: RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
    }

    private var options: some View {
        FlowLayout(spacing: 6) {
            ForEach(Array(item.choices.enumerated()), id: \.offset) { i, option in
                let picked = item.pick == i
                Button {
                    run { try await InboxActions.answer(item, with: option.label, boardID: boardID, store: store, send: send) }
                } label: {
                    HStack(spacing: 4) {
                        Text(option.label)
                        if picked { Text("← pick").dsFont(.micro).foregroundStyle(Theme.accent) }
                    }
                    .dsFont(.meta, weight: picked ? .semibold : .medium)
                    .padding(.horizontal, 8).padding(.vertical, 4)
                    .background(picked ? Theme.accent.opacity(Theme.isDark ? 0.16 : 0.12) : Theme.cardHover,
                                in: RoundedRectangle(cornerRadius: DS.Radius.md))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.md)
                        .strokeBorder(picked ? Theme.accent.opacity(0.55) : Theme.hairlineStrong, lineWidth: 1))
                    .foregroundStyle(Theme.text)
                }
                .buttonStyle(.plain)
                .disabled(busy)
                .help(option.detail ?? option.label)
            }
        }
    }

    private var replyField: some View {
        HStack(spacing: 6) {
            TextField("Reply to the minion", text: $reply)
                .dsFont(.body)
                .focused($replyFocused)
                .panelField(focused: replyFocused, verticalPadding: 5)
                .onSubmit(sendReply)
                .disabled(busy)
            Button("Send", action: sendReply)
                .buttonStyle(ActionButtonStyle(tier: .primary))
                .disabled(busy || reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
    }

    private func sendReply() {
        let text = reply
        guard !busy, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        run { try await InboxActions.answer(item, with: text, boardID: boardID, store: store, send: send) }
    }

    /// Runs an action with this row's buttons off; a failure surfaces as a toast and the item stays open.
    private func run(_ action: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        Task { @MainActor in
            do {
                try await action()
            } catch {
                let message = error.localizedDescription
                let currentBoard = store.board(boardID)
                let failedThreadID = ChatErrorRecovery.parseMissingWorkspace(message).threadID
                let isMinionTarget: Bool = {
                    if let failedThreadID {
                        if currentBoard?.mate?.threadID == failedThreadID { return false }
                        if currentBoard?.minion?.threadID == failedThreadID { return true }
                    }
                    return currentBoard?.minion != nil
                }()
                let role: ChatRecoveryRole = isMinionTarget ? .minion : .captain
                let pres = ChatErrorRecovery.presentation(
                    for: message,
                    role: role,
                    hasPendingDraft: false,
                    canStartFreshSession: currentBoard?.hasAgentWorkspace == true,
                    canSwitchThread: false
                )
                var actions: [ToastAction] = []
                if let primaryTitle = pres.primaryActionTitle, currentBoard?.hasAgentWorkspace == true {
                    let oldThreadID = isMinionTarget ? currentBoard?.minion?.threadID : currentBoard?.mate?.threadID
                    actions.append(ToastAction(
                        title: primaryTitle,
                        systemImage: "arrow.clockwise",
                        tier: .primary,
                        tint: Theme.amber
                    ) {
                        do {
                            let newLink: MateLink
                            if isMinionTarget {
                                newLink = try await MateSession.startMinion(boardID: boardID, store: store, rexRuntime: agents.rexRuntime)
                            } else {
                                newLink = try await MateSession.start(boardID: boardID, store: store, rexRuntime: agents.rexRuntime)
                            }
                            if let oldThreadID, oldThreadID != newLink.threadID {
                                store.rekeyPRWatches(boardID: boardID, from: oldThreadID, to: newLink.threadID)
                                agents.migrateCoordinatorThread(from: oldThreadID, to: newLink.threadID)
                            }
                            store.toasts.show(ToastItem(
                                dedupKey: "chat-recovered:\(boardID.uuidString)",
                                tone: .success,
                                title: role.recoveredSuccessTitle(sentDraft: false),
                                duration: .seconds(3.5)
                            ))
                            return true
                        } catch {
                            store.toasts.show(ToastItem(
                                dedupKey: "inbox-recovery-failed:\(boardID.uuidString)",
                                tone: .error,
                                title: "Couldn't start new \(role.shortName)",
                                detail: error.localizedDescription,
                                rawDetail: error.localizedDescription,
                                duration: .seconds(6)
                            ))
                            return false
                        }
                    })
                }
                store.toasts.show(ToastItem(
                    dedupKey: "inbox-error:\(item.id)",
                    tone: pres.tone,
                    title: pres.title,
                    detail: pres.detail,
                    rawDetail: pres.rawDetail,
                    actions: actions,
                    duration: pres.isPersistent ? nil : .seconds(6)
                ))
            }
            busy = false
        }
    }
}

private extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}

/// An agent waiting on the user, in the inbox: what it waits on, and Answer to open its form in place.
struct WaitingAgentRow: View {
    var agent: WaitingAgent
    var maxHeight: CGFloat
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @State private var answering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: agent.kind?.symbol ?? "hand.raised.fill")
                    .dsFont(.meta, weight: .semibold).foregroundStyle(Theme.amberText)
                VStack(alignment: .leading, spacing: 2) {
                    Button {
                        // On the Bridge the card may be on another board than the one selected.
                        if let boardID = store.card(agent.cardID)?.boardID, boardID != store.selectedBoardID {
                            store.selectedBoardID = boardID
                        }
                        store.selectedCardID = agent.cardID
                    } label: {
                        Text(agent.cardTitle).dsFont(.body, weight: .semibold).foregroundStyle(Theme.text)
                            .lineLimit(1)
                    }
                    .buttonStyle(.plain)
                    .help("Show the card")
                    Text((agent.kind?.headline ?? "Waiting for you") + " · " + agent.title)
                        .dsFont(.meta).foregroundStyle(Theme.textDim).lineLimit(2)
                }
                Spacer(minLength: 4)
                if agent.runtime == .rex {
                    Button {
                        guard let rex = agent.rex else { return }
                        Task { @MainActor in
                            if let warning = await AgentOpener.openRex(sessionID: rex.sessionID, blockID: rex.blockID), !warning.isEmpty {
                                store.notice = warning
                            }
                        }
                    } label: { AgentOpenLabel(runtime: .rex) }
                    .buttonStyle(ActionButtonStyle(tier: .primary, tint: Theme.amber))
                    .disabled(agent.rex == nil)
                    .accessibilityLabel("Open waiting agent in Rex")
                } else {
                    Button(answering ? "Hide" : "Answer") { withAnimation(Theme.snappy) { answering.toggle() } }
                        .buttonStyle(ActionButtonStyle(tier: answering ? .secondary : .primary, tint: answering ? nil : Theme.amber))
                }
            }
            if answering, agent.runtime == .t3 {
                ThreadRequestsView(threadID: agent.threadID, link: agent.link, maxHeight: maxHeight,
                                   onAnswered: { Task { await agents.refresh(cardID: agent.cardID) } })
            }
        }
        .padding(10)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.lg)
                .fill(Theme.amber.opacity(Theme.isDark ? 0.05 : 0.04))
                .allowsHitTesting(false)
        )
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.amber.opacity(0.35), lineWidth: 1))
    }
}

/// The inbox tray for a board, with the board's waiting agents. Reads the cards here, so card updates redraw this thin
/// host (and the tray only when what it shows changed), not the whole chat.
struct BoardInboxTray: View {
    var board: Board
    var maxHeight: CGFloat
    @Environment(AppStore.self) private var store

    var body: some View {
        // Every waiting (needsInput) card is in `summary.needingUserIDs`: track only those few cards instead of all C_board.
        let waitingCards = store.summary(for: board.id).needingUserIDs.compactMap { store.card($0) }
        let waiting = WaitingAgent.on(waitingCards)
        if InboxTray.isVisible(hasMinion: board.minion != nil, itemCount: board.inbox?.count ?? 0, waitingCount: waiting.count) {
            InboxTray(boardID: board.id, open: board.openInbox, resolved: board.resolvedInbox, waiting: waiting,
                      awaitingMateReview: board.inboxAwaitsMateReview, maxHeight: maxHeight)
                .equatable()
        }
    }
}

/// The captain panel's Inbox tab: everything waiting on the user, in one page. Agents blocked on an answer come first,
/// then the minion's open items, then the recent resolved ones (folded). Rarely needed, so it stays out of the way
/// until the user asks for it.
struct InboxPage: View {
    var board: Board
    /// Switches the panel back to the captain's chat (after "Discuss with captain").
    var showChat: () -> Void = {}
    @Environment(AppStore.self) private var store
    @State private var showResolved = false
    @State private var page = Page.inbox

    /// The page's two views: what waits on the user, and the captains' message board.
    enum Page: String, CaseIterable { case inbox = "Inbox", mates = "Crew" }

    var body: some View {
        VStack(spacing: 0) {
            switcher
            Rectangle().fill(Theme.hairline).frame(height: 1)
            switch page {
            case .inbox: list
            case .mates: MateMessageBoard(board: board)
            }
        }
        .background(Theme.column)
    }

    /// Inbox | Crew, each with its count (items waiting on the user, notes on the message board).
    private var switcher: some View {
        let posts = board.mateMessages?.count ?? 0
        let needs = board.inboxNeedsUserCount + WaitingAgent.on(store.cards(in: board.id)).count
        return HStack(spacing: 4) {
            ForEach(Page.allCases, id: \.self) { p in
                let count = p == .inbox ? needs : posts
                let selected = page == p
                Button { withAnimation(Theme.snappy) { page = p } } label: {
                    HStack(spacing: 5) {
                        Text(p == .inbox ? "Needs you" : "Message board")
                        if count > 0 {
                            Text("\(count)").dsFont(.mono).foregroundStyle(Theme.textFaint)
                        }
                    }
                    .dsFont(.meta, weight: selected ? .semibold : .medium)
                    .foregroundStyle(selected ? Theme.text : Theme.textDim)
                    .padding(.horizontal, 10).padding(.vertical, 4)
                    .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(selected ? Theme.selectionFill : Color.clear))
                    .overlay(RoundedRectangle(cornerRadius: DS.Radius.md)
                        .strokeBorder(selected ? Theme.selectionBorder : .clear, lineWidth: 1))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(p == .inbox ? "Decisions, actions and agents waiting on you"
                                  : "What the mission mates and the board's captain tell each other")
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 10).padding(.vertical, 6)
    }

    @ViewBuilder private var list: some View {
        let waitingCards = store.summary(for: board.id).needingUserIDs.compactMap { store.card($0) }
        let waiting = WaitingAgent.on(waitingCards)
        let reviewedOpen = InboxTray.sorted(board.openInbox.filter { !board.isPendingMateReview($0) })
        let pendingReview = InboxTray.sorted(board.openInbox.filter { board.isPendingMateReview($0) })
        let recent = InboxTray.recentResolved(board.resolvedInbox, limit: 25)
        GeometryReader { geo in
            if waiting.isEmpty && reviewedOpen.isEmpty && pendingReview.isEmpty {
                empty(recent: recent)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 18) {
                        if !waiting.isEmpty {
                            section("Agents waiting", symbol: "hand.raised.fill", count: waiting.count, tint: Theme.amber) {
                                ForEach(waiting) { WaitingAgentRow(agent: $0, maxHeight: max(geo.size.height * 0.7, 200)) }
                            }
                        }
                        if !reviewedOpen.isEmpty {
                            section("From the minion", symbol: "tray.full.fill", count: reviewedOpen.count,
                                    tint: InboxTray.split(reviewedOpen, awaitingMateReview: board.inboxAwaitsMateReview).needYou > 0 ? Theme.amber : Theme.textDim) {
                                ForEach(reviewedOpen) { item in
                                    InboxRow(item: item, boardID: board.id, onDiscussed: showChat)
                                        .opacity(item.isHeld ? 0.6 : 1)
                                }
                            }
                        }
                        if !pendingReview.isEmpty {
                            section("Awaiting captain review", symbol: "clock", count: pendingReview.count, tint: Theme.textDim) {
                                ForEach(pendingReview) { item in
                                    InboxRow(item: item, boardID: board.id, pendingMateReview: true, onDiscussed: showChat)
                                        .opacity(0.65)
                                }
                            }
                        }
                        if !recent.isEmpty { resolved(recent) }
                    }
                    .padding(.horizontal, 14).padding(.vertical, 14)
                    .frame(maxWidth: 720, alignment: .leading)
                    .frame(maxWidth: .infinity)
                }
            }
        }
        .background(Theme.column)
    }

    private func section<Content: View>(_ title: String, symbol: String, count: Int, tint: Color,
                                        @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: symbol).dsFont(.micro).foregroundStyle(tint)
                Text(title.uppercased()).dsFont(.micro).tracking(0.6).foregroundStyle(Theme.textDim)
                MonoBadge(text: "\(count)", tint: tint)
                Spacer(minLength: 0)
            }
            content()
        }
    }

    private func resolved(_ recent: [InboxItem]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Button { withAnimation(Theme.snappy) { showResolved.toggle() } } label: {
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.circle").dsFont(.micro).foregroundStyle(Theme.green)
                    Text("RESOLVED").dsFont(.micro).tracking(0.6).foregroundStyle(Theme.textDim)
                    Text("\(recent.count)").dsFont(.mono).foregroundStyle(Theme.textFaint)
                    Image(systemName: showResolved ? "chevron.down" : "chevron.right")
                        .dsFont(.micro).foregroundStyle(Theme.textFaint)
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if showResolved {
                VStack(spacing: 0) {
                    ForEach(Array(recent.enumerated()), id: \.element.id) { i, item in
                        if i > 0 { Rectangle().fill(Theme.hairline).frame(height: 1) }
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Image(systemName: "checkmark").dsFont(.micro).foregroundStyle(Theme.green)
                            Text(item.displaySummary).lineLimit(1).foregroundStyle(Theme.text.opacity(0.85))
                            Spacer(minLength: 8)
                            Text(item.resolution ?? "").lineLimit(1).foregroundStyle(Theme.textFaint)
                                .frame(maxWidth: 180, alignment: .trailing)
                        }
                        .dsFont(.meta)
                        .padding(.horizontal, 10).padding(.vertical, 7)
                    }
                }
                .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
            }
        }
    }

    private func empty(recent: [InboxItem]) -> some View {
        ScrollView {
            VStack(spacing: 10) {
                Spacer(minLength: 60)
                ZStack {
                    RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.green.opacity(0.12)).frame(width: 48, height: 48)
                    Image(systemName: "tray").uiFont(size: 22).foregroundStyle(Theme.green)
                }
                Text("Inbox zero").dsFont(.title).foregroundStyle(Theme.text)
                Text("Nothing is waiting on you. Decisions and actions the minion brings, and agents blocked on an answer, show up here.")
                    .dsFont(.body).foregroundStyle(Theme.textDim).multilineTextAlignment(.center)
                    .frame(maxWidth: 320)
                if !recent.isEmpty {
                    resolved(recent).frame(maxWidth: 560).padding(.top, 20).padding(.horizontal, 14)
                }
            }
            .frame(maxWidth: .infinity)
        }
    }
}
