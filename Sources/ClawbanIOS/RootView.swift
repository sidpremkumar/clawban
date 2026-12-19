import SwiftUI

/// Picks the layout from the full screen width, live. At 600pt or more (the iPhone Duo's open screen, or a phone
/// in landscape) it splits at the middle with a 20pt gutter; below that it's the single-column Home.
///
/// The layout ignores the horizontal safe area: the Duo's open screen reserves a column on the right for the status
/// bar, and respecting it left a ~140pt empty strip down the whole screen (and kept the width under 600, so no split).
/// Only the rows at the top, which sit beside that status column, are inset (`leadingInset`/`trailingInset`).
struct RootView: View {
    @Environment(AppStore.self) private var store
    private static let splitWidth: CGFloat = 600
    private static let gutter: CGFloat = 20

    var body: some View {
        @Bindable var store = store
        // The outer reader respects the safe area, so it can report the insets; inside one that ignores the safe
        // area they read as zero.
        GeometryReader { outer in
            let insets = outer.safeAreaInsets
            GeometryReader { geo in
                Group {
                    if geo.size.width >= Self.splitWidth {
                        let pane = (geo.size.width - Self.gutter) / 2
                        HStack(spacing: 0) {
                            HomeView(showsCanvasCard: false, leadingInset: insets.leading).frame(width: pane)
                            Theme.bar.frame(width: Self.gutter)
                            CanvasPane(trailingInset: insets.trailing).frame(width: pane)
                        }
                    } else {
                        HomeView(leadingInset: insets.leading, trailingInset: insets.trailing)
                    }
                }
                .frame(width: geo.size.width, height: geo.size.height)
            }
            .ignoresSafeArea(.container, edges: .horizontal)
        }
        .background(Theme.background)
        .sheet(isPresented: $store.showSwitcher) { BoardSwitcherSheet() }
        .sheet(isPresented: $store.showSettings) { SettingsSheet() }
        .sheet(item: $store.selectedItem) { CardDetailSheet(item: $0) }
        .fullScreenCover(isPresented: $store.showCanvas) { CanvasFullScreen() }
    }
}
