import SwiftUI

/// Picks the layout from the width it's given, live. At 600pt or more (the iPhone Duo's open screen, or a phone
/// in landscape) it splits at the middle with a 20pt gutter; below that it's the single-column Home.
struct RootView: View {
    @Environment(AppStore.self) private var store
    private static let splitWidth: CGFloat = 600
    private static let gutter: CGFloat = 20

    var body: some View {
        @Bindable var store = store
        GeometryReader { geo in
            Group {
                if geo.size.width >= Self.splitWidth {
                    let pane = (geo.size.width - Self.gutter) / 2
                    HStack(spacing: 0) {
                        HomeView(showsCanvasCard: false).frame(width: pane)
                        Theme.bar.frame(width: Self.gutter)
                        CanvasPane().frame(width: pane)
                    }
                } else {
                    HomeView()
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .background(Theme.background)
        .sheet(isPresented: $store.showSwitcher) { BoardSwitcherSheet() }
        .sheet(isPresented: $store.showSettings) { SettingsSheet() }
        .sheet(item: $store.selectedItem) { CardDetailSheet(item: $0) }
        .fullScreenCover(isPresented: $store.showCanvas) { CanvasFullScreen() }
    }
}
