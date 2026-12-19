import SwiftUI

/// Navigation down the right edge. It lives in the column some screens (the iPhone Duo's open screen) reserve for
/// the status bar: below the clock that column is otherwise empty. RootView only shows it when that column exists.
/// Home: Yard, Board, Canvas, Settings. On a card: Back and the card's actions.
struct SideRail: View {
    @Environment(AppStore.self) private var store
    private static let statusHeight: CGFloat = 170

    var body: some View {
        VStack(spacing: 6) {
            // The system draws the clock and Wi-Fi at the top of this column (to about 155pt down).
            Color.clear.frame(height: Self.statusHeight)
            Spacer(minLength: 0)
            if let card = store.openCard {
                RailButton(icon: "chevron.left", label: "Back") { store.closeCard() }
                Divider().overlay(Theme.border).padding(.vertical, 6).padding(.horizontal, 14)
                if let pr = card.pr {
                    RailButton(icon: "arrow.triangle.pull", label: "PR #\(pr.number)",
                               tint: pr.checksPass ? Theme.dim : Theme.red) {}
                }
                RailButton(icon: "terminal", label: card.runtime) {}
                if card.column == .review {
                    RailButton(icon: "checkmark.circle", label: "Approve", tint: Theme.green) { store.approve(card.id) }
                }
                RailButton(icon: "doc.richtext", label: "Canvas") { store.showCanvas = true }
            } else {
                RailButton(icon: "shippingbox", label: "Yard", selected: store.screen == .yard,
                           badge: store.board.waitingCount) {
                    withAnimation(.snappy) { store.screen = .yard }
                }
                RailButton(icon: "rectangle.split.3x1", label: "Board", selected: store.screen == .board) {
                    withAnimation(.snappy) { store.screen = .board }
                }
                RailButton(icon: "square.stack", label: "Boards") { store.showSwitcher = true }
                RailButton(icon: "doc.richtext", label: "Canvas") { store.showCanvas = true }
                RailButton(icon: "gearshape", label: "Settings") { store.showSettings = true }
            }
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.bar)
        .overlay(alignment: .leading) { Rectangle().fill(Theme.border).frame(width: 0.5) }
    }
}

private struct RailButton: View {
    let icon: String
    let label: String
    var selected = false
    var tint: Color = Theme.dim
    var badge = 0
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 5) {
                Image(systemName: icon).font(.system(size: 19, weight: .medium))
                    .overlay(alignment: .topTrailing) {
                        if badge > 0 {
                            Text("\(badge)").font(.system(size: 10, weight: .bold)).foregroundStyle(.black)
                                .padding(.horizontal, 5).padding(.vertical, 1)
                                .background(Theme.needsYou, in: Capsule())
                                .offset(x: 12, y: -8)
                        }
                    }
                Text(label).font(.system(size: 11, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7)
            }
            .foregroundStyle(selected ? Theme.text : tint)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 10)
            .background(selected ? Theme.cardSelected : .clear, in: RoundedRectangle(cornerRadius: 12))
            .padding(.horizontal, 10)
        }
        .accessibilityLabel(label)
    }
}
