import SwiftUI

/// The obligations health pill in the captain panel's, Shipping Yard's, and Mission Workbench's headers: shows only
/// while the board's coordinators are owed something (`CoordinatorObligations`): events that never reached a thread,
/// inbox items the captain hasn't triaged. Click it for the list, with Retry outbox and Re-send inbox digest.
/// It only shows; it never posts a notification.
struct ObligationsPill: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var boardID: UUID
    /// Disable when a parent view (such as `MatePanel`) already owns the inbox obligation refresh trigger.
    var autoRefresh: Bool = true
    @State private var showing = false

    var body: some View {
        // `AgentMonitor` publishes the list (on each poll, and when a dead letter appears or goes); nothing is
        // worked out here.
        let open = agents.obligationsByBoard[boardID] ?? []
        return Group {
            if !open.isEmpty || showing {
                let isCritical = open.contains(where: \.isDeadLetter)
                let fillTint: Color = open.isEmpty ? Theme.green : (isCritical ? Theme.red : Theme.amber)
                let textTint: Color = open.isEmpty ? Theme.green : (isCritical ? Theme.redText : Theme.amberText)
                Button { showing.toggle() } label: {
                    HStack(spacing: 4) {
                        Image(systemName: open.isEmpty ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                            .dsFont(.micro)
                        Text(open.isEmpty ? "all clear" : CoordinatorObligations.summary(open))
                            .uiFont(size: DS.TypeRole.micro.pointSize, weight: DS.TypeRole.micro.defaultWeight, design: .monospaced) { $0.monospacedDigit() }
                            .lineLimit(1)
                    }
                    .foregroundStyle(textTint)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2.5)
                    .background(
                        fillTint.opacity(Theme.isDark ? 0.12 : 0.10),
                        in: RoundedRectangle(cornerRadius: DS.Radius.sm)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: DS.Radius.sm)
                            .strokeBorder(fillTint.opacity(0.35), lineWidth: 0.75)
                    )
                    .fixedSize()
                }
                .buttonStyle(.plain)
                .pointerStyle(.link)
                .help("What this board's captain, minion and mates are still owed. Click for the list.")
                .accessibilityLabel(open.isEmpty ? "Obligations: all clear" : "Open obligations: \(CoordinatorObligations.summary(open))")
                .accessibilityIdentifier("obligations-pill")
                .popover(isPresented: $showing, arrowEdge: .bottom) {
                    ObligationsPopover(boardID: boardID, obligations: open)
                        .environment(store).environment(agents)
                }
            }
        }
        // The user answering or dismissing an item shows at once, without waiting for the next poll.
        .onChange(of: store.board(boardID)?.inbox, initial: true) {
            if autoRefresh { agents.refreshObligations() }
        }
    }
}

/// The pill's popover: each open obligation in a row, and the actions that clear them.
private struct ObligationsPopover: View {
    @Environment(AgentMonitor.self) private var agents
    var boardID: UUID
    var obligations: [CoordinatorObligations.Obligation]
    @State private var resending = false
    @State private var error: String?

    private var hasDeadLetters: Bool { obligations.contains { $0.action == .retryOutbox } }
    private var hasUntriaged: Bool { obligations.contains { $0.action == .resendDigest } }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(obligations.isEmpty ? "Nothing is owed" : "Open obligations")
                .dsFont(.body, weight: .semibold)
                .foregroundStyle(Theme.text)
            if obligations.isEmpty {
                Text("Every event reached its thread and the captain has triaged the inbox.")
                    .dsFont(.meta)
                    .foregroundStyle(Theme.textDim)
            }
            ForEach(obligations) { o in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: symbol(o))
                        .dsFont(.meta)
                        .foregroundStyle(o.isDeadLetter ? Theme.redText : Theme.amberText)
                        .frame(width: 14)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(o.title)
                            .dsFont(.body, weight: .medium)
                            .foregroundStyle(Theme.text)
                            .fixedSize(horizontal: false, vertical: true)
                        Text(o.detail)
                            .dsFont(.meta)
                            .foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .accessibilityElement(children: .combine)
            }
            if let error {
                Text(error)
                    .dsFont(.meta)
                    .foregroundStyle(Theme.redText)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if hasDeadLetters || hasUntriaged {
                HStack(spacing: 8) {
                    if hasDeadLetters {
                        Button("Retry outbox") {
                            error = nil
                            agents.retryDeadLetters(boardID: boardID)
                        }
                        .buttonStyle(ActionButtonStyle(tier: .primary))
                        .help("Send the undelivered events again, with a fresh set of attempts")
                    }
                    if hasUntriaged {
                        Button(resending ? "Sending…" : "Re-send inbox digest") {
                            error = nil
                            resending = true
                            Task {
                                error = await agents.resendInboxDigest(boardID: boardID)
                                resending = false
                            }
                        }
                        .buttonStyle(ActionButtonStyle(tier: hasDeadLetters ? .secondary : .primary))
                        .disabled(resending)
                        .help("Send the captain the items it hasn't triaged again. You are still only notified once it has reviewed them.")
                    }
                }
            }
        }
        .padding(14)
        .frame(width: 380, alignment: .leading)
        .background(Theme.card)
    }

    private func symbol(_ o: CoordinatorObligations.Obligation) -> String {
        switch o.kind {
        case .deadLetter: return "paperplane.circle.fill"
        case .untriagedInbox: return "tray.full.fill"
        }
    }
}
