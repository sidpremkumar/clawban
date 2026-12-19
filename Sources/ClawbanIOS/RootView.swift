import SwiftUI

/// Lays out the app from the full screen width, live.
///
/// - Screens that reserve a column on the right for the status bar (the iPhone Duo's open screen) get the
///   SideRail in that column: below the clock it's otherwise empty, so navigation goes there.
/// - The main area shows the top of the navigation path (a mission, a card, the board chat), else the current
///   Screen: Missions (home), Inbox or Board. Missions splits at the middle with the board's canvas beside it when
///   the main area is 600pt or wider (landscape); below that it's one column.
///
/// The layout ignores the horizontal safe area and places the rail itself; otherwise the reserved column is a
/// ~140pt empty strip down the whole screen.
struct RootView: View {
    @Environment(AppStore.self) private var store
    private static let splitWidth: CGFloat = 600
    private static let gutter: CGFloat = 20
    /// A trailing inset at least this wide is a status-bar column (not a landscape notch), so it gets the rail.
    private static let railMinWidth: CGFloat = 64

    var body: some View {
        @Bindable var store = store
        // The outer reader respects the safe area, so it can report the insets; inside one that ignores the safe
        // area they read as zero.
        GeometryReader { outer in
            let insets = outer.safeAreaInsets
            let rail = insets.trailing >= Self.railMinWidth ? insets.trailing : 0
            GeometryReader { geo in
                HStack(spacing: 0) {
                    main(width: geo.size.width - rail - insets.leading)
                        .padding(.leading, insets.leading)
                        .padding(.trailing, rail == 0 ? insets.trailing : 0)
                    if rail > 0 { SideRail().frame(width: rail) }
                }
                .frame(width: geo.size.width, height: geo.size.height)
                .environment(\.hasSideRail, rail > 0)
            }
            .ignoresSafeArea(.container, edges: .horizontal)
        }
        .background(Theme.background)
        .sheet(isPresented: $store.showSwitcher) { BoardSwitcherSheet() }
        .sheet(isPresented: $store.showSettings) { SettingsSheet() }
        .fullScreenCover(isPresented: $store.showCanvas) { CanvasFullScreen() }
    }

    @ViewBuilder
    private func main(width: CGFloat) -> some View {
        switch store.top {
        case .card(let id):
            if let card = store.card(id) {
                CardDetailView(item: card).id(id).transition(.move(edge: .trailing))
            }
        case .mission(let id):
            if let mission = store.mission(id) {
                MissionView(mission: mission).id(id).transition(.move(edge: .trailing))
            }
        case .boardChat:
            BoardChatView().transition(.move(edge: .trailing))
        case nil:
            switch store.screen {
            case .board: BoardView()
            case .inbox: InboxView()
            case .missions:
                if width >= Self.splitWidth {
                    let pane = (width - Self.gutter) / 2
                    HStack(spacing: 0) {
                        MissionsView().frame(width: pane)
                        Theme.bar.frame(width: Self.gutter)
                        CanvasPane().frame(width: pane)
                    }
                } else {
                    MissionsView()
                }
            }
        }
    }
}
