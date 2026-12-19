import SwiftUI

/// Navigation down the right edge. It lives in the column some screens (the iPhone Duo's open screen) reserve for
/// the status bar: below the clock that column is otherwise empty. RootView only shows it when that column exists.
/// Home: Missions, Inbox, Board, Boards, Settings. Deeper in: Back, then that screen's actions.
struct SideRail: View {
    @Environment(AppStore.self) private var store
    private static let statusHeight: CGFloat = 170

    var body: some View {
        VStack(spacing: 6) {
            // The system draws the clock and Wi-Fi at the top of this column (to about 155pt down).
            Color.clear.frame(height: Self.statusHeight)
            Spacer(minLength: 0)
            if !store.path.isEmpty {
                RailButton(icon: "chevron.left", label: "Back") { store.back() }
                Divider().overlay(Theme.border).padding(.vertical, 6).padding(.horizontal, 14)
            }
            if let card = store.openCard {
                if let mission = store.mission(forCard: card.id) {
                    RailButton(icon: "scope", label: "Mission") { store.open(mission) }
                }
                if let pr = card.pr {
                    RailButton(icon: "arrow.triangle.pull", label: "PR #\(pr.number)",
                               tint: pr.checksPass ? Theme.dim : Theme.red) {}
                }
                RailButton(icon: "terminal", label: card.runtime) {}
                if card.column == .review {
                    RailButton(icon: "checkmark.circle", label: "Approve", tint: Theme.green) { store.approve(card.id) }
                }
            } else if store.openMission != nil {
                RailButton(icon: "doc.richtext", label: "Canvas") { store.showCanvas = true }
                RailButton(icon: "rectangle.split.3x1", label: "Board") { store.go(.board) }
            } else if store.path.isEmpty {
                RailButton(icon: "scope", label: "Missions", selected: store.screen == .missions) { store.go(.missions) }
                RailButton(icon: "tray", label: "Inbox", selected: store.screen == .inbox,
                           badge: store.inbox.count) { store.go(.inbox) }
                RailButton(icon: "rectangle.split.3x1", label: "Board", selected: store.screen == .board) {
                    store.go(.board)
                }
                RailButton(icon: "square.stack", label: "Boards") { store.showSwitcher = true }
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
