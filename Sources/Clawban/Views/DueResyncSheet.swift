import SwiftUI

/// "Resync" on a Due Today board: the tickets due that day that aren't on the board, including ones the user
/// deleted from it, to pick from and add.
struct DueResyncSheet: View {
    @Environment(DueTodayAutomation.self) private var due
    @Environment(\.dismiss) private var dismiss
    var boardID: UUID
    @State private var missing: [DueToday.Missing] = []
    @State private var picked: Set<String> = []
    @State private var loading = true
    @State private var error: String?

    var body: some View {
        SheetChrome(
            title: "Resync Due Tickets",
            systemImage: "arrow.triangle.2.circlepath",
            subtitle: "Tickets due on this board's day that aren't on it. New ones show up on their own every "
                + "few minutes; ones you deleted stay off until you add them back here.",
            cancelTitle: "Cancel",
            cancelShortcut: .cancelAction,
            onCancel: { dismiss() },
            primaryTitle: picked.isEmpty ? "Add" : "Add \(picked.count)",
            primaryDisabled: picked.isEmpty,
            primaryShortcut: .defaultAction,
            onPrimary: {
                let chosen = missing.filter { picked.contains($0.id) }.map(\.issue)
                due.add(chosen, to: boardID)
                dismiss()
            }
        ) {
            VStack(alignment: .leading, spacing: 10) {
                content
                if let error {
                    Label(error, systemImage: "exclamationmark.triangle.fill")
                        .dsFont(.meta)
                        .foregroundStyle(Theme.amberText)
                }
            }
            .padding(16)
        }
        .frame(width: 480, height: 380)
        .task { await load() }
    }

    @ViewBuilder
    private var content: some View {
        if loading {
            HStack(spacing: 8) {
                Spinner(color: Theme.textDim, size: 11)
                Text("Checking Linear…").dsFont(.body).foregroundStyle(Theme.textDim)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if missing.isEmpty && error == nil {
            Label("Up to date. Every ticket due is on this board.", systemImage: "checkmark.circle.fill")
                .dsFont(.body)
                .foregroundStyle(Theme.green)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(missing) { item in
                        Toggle(isOn: Binding(get: { picked.contains(item.id) },
                                             set: { on in if on { picked.insert(item.id) } else { picked.remove(item.id) } })) {
                            HStack(spacing: 6) {
                                MonoBadge(text: item.issue.identifier)
                                Text(item.issue.title)
                                    .dsFont(.body)
                                    .foregroundStyle(Theme.text)
                                    .lineLimit(1)
                                Spacer(minLength: 4)
                                if item.wasRemoved { Chip(text: "removed", symbol: "trash") }
                            }
                        }
                        .toggleStyle(.checkbox)
                        .padding(.vertical, 3)
                    }
                }
                .padding(10)
            }
            .frame(maxHeight: .infinity)
            .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
        }
    }

    private func load() async {
        loading = true
        defer { loading = false }
        do {
            missing = try await due.missingTickets(boardID: boardID)
            // New tickets start ticked; ones the user deleted need an explicit yes.
            picked = Set(missing.filter { !$0.wasRemoved }.map(\.id))
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }
}
