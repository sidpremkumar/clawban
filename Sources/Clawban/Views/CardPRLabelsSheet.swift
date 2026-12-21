import SwiftUI

/// Which card "PR Labels…" is for.
struct PRLabelsTarget: Identifiable {
    let id = UUID()
    var cardID: UUID
}

/// "PR Labels…": the GitHub labels this card's agent PRs get, replacing the board's. Starts from the card's
/// current labels; "Use board labels" goes back to following the board. Saving labels the card's open PRs that
/// haven't been labelled yet; PRs labelled before keep their labels (nothing is removed on GitHub).
struct CardPRLabelsSheet: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.dismiss) private var dismiss
    var cardID: UUID
    /// The override being edited; nil uses the board's.
    @State private var draft: [String]?
    @State private var loaded = false

    private var card: Card? { store.card(cardID) }
    private var board: Board? { card.flatMap { store.board($0.boardID) } }
    /// Where the sheet starts: the override, else legacy extras folded in with the board's (else nil).
    private var initial: [String]? {
        guard let card, let board else { return nil }
        if let o = card.prLabelOverride { return o }
        return card.prLabels?.isEmpty == false ? card.agentPRLabels(on: board) : nil
    }

    var body: some View {
        SheetChrome(
            title: "PR Labels",
            systemImage: "tag",
            subtitle: card.map { "GitHub labels to add to pull requests opened for “\($0.title)”." }
                ?? "GitHub labels to add to this card's pull requests.",
            cancelTitle: "Cancel",
            cancelShortcut: .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: "Save",
            primaryDisabled: card == nil || draft == initial,
            primaryShortcut: .defaultAction,
            onPrimary: save
        ) {
            VStack(alignment: .leading, spacing: 12) {
                if let card, let board, loaded {
                    PRLabelsField(boardLabels: board.agentPRLabels,
                                  repoRoot: AppStore.effectiveWorkspaceRoot(card, board),
                                  initial: draft) { draft = $0 }
                }
            }
            .padding(16)
        } footerLeading: {
            Text("Unlabelled open PRs get these on save; previously labelled PRs keep theirs.")
                .dsFont(.meta)
                .foregroundStyle(Theme.textFaint)
                .lineLimit(2)
        }
        .frame(width: 500, height: 270)
        .onAppear {
            draft = initial
            loaded = true
        }
    }

    private func save() {
        store.setPRLabelOverride(draft, cardID: cardID)
        agents.labeler.labelUnlabelled(cardID: cardID)
        dismiss()
    }
}
