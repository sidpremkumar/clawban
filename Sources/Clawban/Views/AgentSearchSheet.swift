import SwiftUI

/// ⌘K: find an agent by card title, Linear id, board name, PR number or PR URL. Return opens its T3 thread,
/// ⌘Return shows the card on its board, Escape closes.
struct AgentSearchSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var query: String
    @State private var highlighted: UUID?
    @State private var visibleLimit = Self.windowStep
    @FocusState private var fieldFocused: Bool

    private static let windowStep = 60

    /// `initialQuery` is a pasted link, filled in so the results show right away.
    init(initialQuery: String = "") { _query = State(initialValue: initialQuery) }

    private var results: [Card] { store.searchAgents(query) }

    /// The row Return acts on: the highlighted one if it's still shown, else the first.
    private func current(in results: [Card]) -> Card? {
        results.first { $0.id == highlighted } ?? results.first
    }

    var body: some View {
        let results = results
        let current = current(in: results)
        SheetChrome(
            title: "Find an Agent",
            systemImage: "magnifyingglass",
            subtitle: "Jump to any card with an agent, on any board.",
            cancelTitle: "Close",
            cancelShortcut: .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: "Open Chat",
            primaryDisabled: current == nil,
            onPrimary: { if let current { openThread(current) } }
        ) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .dsFont(.body)
                        .foregroundStyle(Theme.textDim)
                    TextField("Find an agent by title, Linear id, board, PR number or PR URL", text: $query)
                        .textFieldStyle(.plain)
                        .dsFont(.body)
                        .focused($fieldFocused)
                        .onSubmit { if let current { openThread(current) } }
                        .onKeyPress(.downArrow) { move(1, in: results); return .handled }
                        .onKeyPress(.upArrow) { move(-1, in: results); return .handled }
                    if !query.isEmpty {
                        Button { query = "" } label: {
                            Image(systemName: "xmark.circle.fill")
                                .dsFont(.meta)
                                .foregroundStyle(Theme.textFaint)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .panelField(focused: fieldFocused)

                list(results, current: current)
            }
            .padding(16)
        } footerLeading: {
            HStack(spacing: 8) {
                Text("↩ open · ⌘↩ board · esc close")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textFaint)
                    .lineLimit(1)
                Button("Show on Board") { if let current { showOnBoard(current) } }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(current == nil)
                AgentOpenIconButton(runtime: current?.agent?.effectiveRuntime ?? .t3) {
                    guard let current else { return }
                    let store = store
                    Task { @MainActor in _ = await AgentOpener.open(card: current, store: store) }
                    dismiss()
                }
                .disabled(current == nil)
            }
        }
        .frame(width: 620, height: 500)
        .onAppear { fieldFocused = true }
        .onChange(of: query) {
            highlighted = nil
            visibleLimit = Self.windowStep
        }
    }

    @ViewBuilder
    private func list(_ results: [Card], current: Card?) -> some View {
        let shown = results.count > visibleLimit ? Array(results.prefix(visibleLimit)) : results
        let hiddenCount = results.count - shown.count
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    if results.isEmpty {
                        Text(store.cardsWithAgents.isEmpty ? "No cards have an agent yet." : "No matching agents.")
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .padding(.vertical, 8)
                    }
                    ForEach(shown) { card in
                        row(card, highlighted: card.id == current?.id).id(card.id)
                    }
                    if hiddenCount > 0 {
                        let nextBatch = min(Self.windowStep, hiddenCount)
                        Button {
                            visibleLimit = min(results.count, visibleLimit + Self.windowStep)
                        } label: {
                            Label("Show \(nextBatch) more (\(hiddenCount) hidden)", systemImage: "chevron.down")
                                .dsFont(.meta, weight: .medium)
                                .foregroundStyle(Theme.textDim)
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 6)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .frame(maxHeight: .infinity)
            .onChange(of: highlighted) { _, id in
                if let id { proxy.scrollTo(id) }
            }
        }
    }

    private func row(_ card: Card, highlighted: Bool) -> some View {
        let yourTurn = store.awaitsUser(card)
        let prs = card.agent?.pullRequests ?? []
        return HStack(spacing: 8) {
            Image(systemName: card.agent?.symbol(awaitingUser: yourTurn) ?? "gearshape")
                .dsFont(.body)
                .foregroundStyle(card.agent?.tint(awaitingUser: yourTurn) ?? Theme.textDim)
                .frame(width: 18)
            VStack(alignment: .leading, spacing: 2) {
                Text(card.title)
                    .dsFont(.body, weight: highlighted ? .medium : .regular)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    if let board = store.board(card.boardID) { Text(board.name) }
                    if let agent = card.agent { Text("· " + agent.displayState(awaitingUser: yourTurn)) }
                }
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(1)
            }
            Spacer(minLength: 4)
            if let id = card.linearIssue?.identifier { MonoBadge(text: id) }
            ForEach(prs.prefix(3), id: \.url) { pr in
                MonoBadge(
                    text: PRLogic.numberLabel(pr.number),
                    tint: pr.state == "merged" ? Theme.purple : pr.state == "open" ? Theme.green : nil
                )
            }
            if prs.count > 3 { MonoBadge(text: "+\(prs.count - 3)") }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
        .background(highlighted ? Theme.selectionFill : .clear, in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.md)
                .strokeBorder(highlighted ? Theme.selectionBorder : .clear, lineWidth: 1)
        )
        .contentShape(Rectangle())
        .gesture(TapGesture(count: 2).onEnded { openThread(card) }
            .exclusively(before: TapGesture().onEnded { self.highlighted = card.id }))
        .help(card.agent.map(AgentOpener.canOpen(agent:)) != true
              ? "Double-click or press Return to show it on the board"
              : "Double-click or press Return to open in \(card.agent?.effectiveRuntime == .rex ? "Rex" : "T3 Code") · ⌘Return shows it on the board")
    }

    private func move(_ by: Int, in results: [Card]) {
        guard !results.isEmpty else { return }
        let i = results.firstIndex { $0.id == current(in: results)?.id } ?? 0
        let next = min(max(i + by, 0), results.count - 1)
        if next >= visibleLimit { visibleLimit = next + 1 }
        highlighted = results[next].id
    }

    /// Like the sidebar: the agent's chat in the captain panel, else in T3 or Rex, else the card.
    private func openThread(_ card: Card) {
        if store.openAgentChat(cardID: card.id) {
            dismiss()
        } else if let agent = card.agent, AgentOpener.canOpen(agent: agent) {
            let store = store
            Task { @MainActor in _ = await AgentOpener.open(card: card, store: store) }
            dismiss()
        } else {
            showOnBoard(card)
        }
    }

    private func showOnBoard(_ card: Card) {
        store.selectedBoardID = card.boardID
        store.selectedCardID = card.id
        dismiss()
    }
}
