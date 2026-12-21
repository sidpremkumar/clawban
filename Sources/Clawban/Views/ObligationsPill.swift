import SwiftUI

/// The obligations health pill in the captain panel's and the Shipping Yard's header: shows only while the board's
/// coordinators are owed something (`CoordinatorObligations`): events that never reached a thread, inbox items the
/// captain hasn't triaged. Click it for the list, with Retry outbox and Re-send
/// inbox digest. It only shows; it never posts a notification.
struct ObligationsPill: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var boardID: UUID
    @State private var showing = false

    var body: some View {
        // `AgentMonitor` publishes the list (on each poll, and when a dead letter appears or goes); nothing is
        // worked out here.
        let open = agents.obligationsByBoard[boardID] ?? []
        return Group {
            if !open.isEmpty || showing {
                let tint = open.contains(where: \.isDeadLetter) ? Theme.red : Theme.amber
                Button { showing.toggle() } label: {
                    HStack(spacing: 4) {
                        Image(systemName: open.isEmpty ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                            .uiFont(size: 9, weight: .semibold)
                        Text(open.isEmpty ? "all clear" : CoordinatorObligations.summary(open))
                            .uiFont(size: 10.5, weight: .semibold).lineLimit(1)
                    }
                    .foregroundStyle(open.isEmpty ? Theme.green : tint)
                    .padding(.horizontal, 7).padding(.vertical, 2.5)
                    .background((open.isEmpty ? Theme.green : tint).opacity(0.16), in: Capsule())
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
        .onChange(of: store.board(boardID)?.inbox, initial: true) { agents.refreshObligations() }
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
                .uiFont(size: 12.5, weight: .semibold).foregroundStyle(Theme.text)
            if obligations.isEmpty {
                Text("Every event reached its thread and the captain has triaged the inbox.")
                    .uiFont(size: 11.5).foregroundStyle(Theme.textDim)
            }
            ForEach(obligations) { o in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: symbol(o)).uiFont(size: 11)
                        .foregroundStyle(o.isDeadLetter ? Theme.red : Theme.amber)
                        .frame(width: 14)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(o.title).uiFont(size: 12).foregroundStyle(Theme.text)
                            .fixedSize(horizontal: false, vertical: true)
                        Text(o.detail).uiFont(size: 11).foregroundStyle(Theme.textDim)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .accessibilityElement(children: .combine)
            }
            if let error {
                Text(error).uiFont(size: 11).foregroundStyle(Theme.red).fixedSize(horizontal: false, vertical: true)
            }
            if hasDeadLetters || hasUntriaged {
                HStack(spacing: 8) {
                    if hasDeadLetters {
                        Button("Retry outbox") {
                            error = nil
                            agents.retryDeadLetters(boardID: boardID)
                        }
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
                        .disabled(resending)
                        .help("Send the captain the items it hasn't triaged again. You are still only notified once it has reviewed them.")
                    }
                }
                .controlSize(.small)
            }
        }
        .padding(14)
        .frame(width: 380, alignment: .leading)
    }

    private func symbol(_ o: CoordinatorObligations.Obligation) -> String {
        switch o.kind {
        case .deadLetter: return "paperplane.circle.fill"
        case .untriagedInbox: return "tray.full.fill"
        }
    }
}
