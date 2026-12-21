import SwiftUI

/// A card's optional top metadata row paired with its full-width title. Hovering the card floats a status menu
/// and a pencil at the top-right corner — aligned with the header row when present so the title stays uncovered.
/// The pencil turns the title into a text field in place; Return or a click elsewhere saves, Esc cancels.
struct CardTitleSection<Header: View>: View {
    @Environment(AppStore.self) private var store
    var card: Card
    var board: Board
    var isDone: Bool
    var hasHeader: Bool
    @ViewBuilder var header: () -> Header

    /// Non-nil while editing: the store to save to. Captured at the start because a canvas that goes hidden swaps
    /// its environment's store for a frozen copy, and the edit must not be saved there.
    @State private var editing: AppStore?

    private var color: Color { isDone ? Theme.textDim : Theme.text }

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            if hasHeader {
                header()
            }
            Group {
                if editing != nil { editor } else { label }
            }
            .dsFont(.body, weight: .semibold)
            .foregroundStyle(color)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .overlay(alignment: .topTrailing) {
            if editing == nil {
                CardHoverControls(card: card, board: board, onEdit: begin)
            }
        }
    }

    private var label: some View {
        Text(card.title)
            .lineLimit(3)
            .fixedSize(horizontal: false, vertical: true)
    }

    private var editor: some View {
        InlineNameField(placeholder: "Card title", name: card.title, lines: 6, onEnd: finish)
            .padding(.vertical, -3)  // The text stays where the title was, so the card doesn't grow or shift.
            .padding(.leading, -5)
    }

    private func begin() {
        store.editingTitleCardID = card.id
        editing = store
    }

    private func finish(_ title: String?) {
        guard let target = editing else { return }
        editing = nil
        if target.editingTitleCardID == card.id { target.editingTitleCardID = nil }
        if let title { target.renameCard(card.id, to: title) }
    }
}

/// A standalone card title without a header row.
struct CardTitle: View {
    var card: Card
    var board: Board
    var isDone: Bool

    var body: some View {
        CardTitleSection(card: card, board: board, isDone: isDone, hasHeader: false) {
            EmptyView()
        }
    }
}

/// Hover-only status switcher and title-edit pencil. Kept in its own leaf view so reading `rowHovered`
/// never re-evaluates the rest of `CardView` while moving the pointer across the board.
private struct CardHoverControls: View {
    @Environment(AppStore.self) private var store
    @Environment(\.rowHovered) private var hovered
    @Environment(\.uiTextScale) private var textScale
    var card: Card
    var board: Board
    var onEdit: () -> Void

    var body: some View {
        if hovered {
            let column = board.columns.first { $0.id == card.columnID }
            HStack(spacing: 0) {
                Button {
                    MenuChoice.popUp(MenuChoice.statuses(card, board) { id in
                        withAnimation(Theme.springy) { store.moveCard(card.id, toColumn: id, byUser: true) }
                    })
                } label: {
                    HStack(spacing: 4) {
                        StatusDot(color: column.map(Theme.accent(for:)) ?? Theme.textFaint, size: 7)
                        MenuChevron()
                    }
                    .padding(.horizontal, 6)
                    .frame(height: UIZoom.scaled(24, by: textScale))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Status: \(column?.name ?? "None")")
                .accessibilityLabel("Change status")
                HeaderIconButton(symbol: "pencil", help: "Edit title", action: onEdit)
                    .accessibilityLabel("Edit title")
            }
            .background(Theme.cardHover, in: RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
            .fixedSize()
            .offset(x: 3, y: -4)
        }
    }
}
