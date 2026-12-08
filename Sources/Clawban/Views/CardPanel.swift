import SwiftUI

/// Where the card panel leaves the board. Only the trailing spacer in the board's scroll content
/// reads `inset`, so changing it never re-evaluates BoardView or the columns.
@MainActor
@Observable
final class CardPanelLayout {
    var inset: CGFloat = 0
    /// Global frames reported by BoardView: the board canvas, and the safe frame below the stats bar.
    var canvas: CGRect = .zero
    var safe: CGRect = .zero
    /// The visible board area the panel docks to: never under the stats bar, banners or master panel.
    var area: CGRect {
        let r = canvas.intersection(safe)
        return r.isNull ? .zero : r
    }
}

/// The card panel: floats over the trailing edge of the board and slides in and out with
/// offset and opacity only. The board underneath never resizes, so the animation is pure
/// compositing; the old system inspector resized (and reflowed) the whole board every frame.
struct CardPanelHost: View {
    @Environment(AppStore.self) private var store
    var layout: CardPanelLayout
    /// True when dropping the board's trailing inset would not move anything on screen.
    var insetHidden: () -> Bool

    private static let size = PanelWidth.card
    @AppStorage(PanelWidth.card.key, store: AppDefaults.current) private var storedWidth = Double(PanelWidth.card.ideal)
    /// The width while the leading edge is dragged; committed to storage when the drag ends.
    @State private var liveWidth: CGFloat?
    @State private var dragStartWidth: CGFloat?
    @State private var insetTask: Task<Void, Never>?

    /// Clamped to the board area too, so a width saved in a bigger window still fits.
    private var width: CGFloat {
        liveWidth ?? Self.size.clamp(CGFloat(storedWidth), available: layout.area.width)
    }

    var body: some View {
        let shownID = store.selectedCardID.flatMap { store.card($0) == nil ? nil : $0 }
        let isOpen = shownID != nil
        // Placed by measured frame inside a layer that ignores the safe area, so the panel's own
        // ScrollView can't stretch under the stats bar or past the window edge the way the board's does.
        GeometryReader { geo in
            let area = layout.area
            let origin = geo.frame(in: .global).origin
            ZStack(alignment: .trailing) {
                if let id = shownID {
                    panel(id)
                        .transition(.move(edge: .trailing).combined(with: .opacity))
                }
            }
            .frame(width: max(0, area.width), height: max(0, area.height), alignment: .trailing)
            .clipped()  // slide in from the board's edge, never over the master panel
            .offset(x: area.minX - origin.x, y: area.minY - origin.y)
        }
        .ignoresSafeArea()
        // Animates only open/close. Switching cards keeps `isOpen`, so the content swaps in place.
        .animation(Theme.panel, value: isOpen)
        .onChange(of: isOpen) { _, open in scheduleInset(open: open) }
    }

    private func panel(_ id: UUID) -> some View {
        CardDetailView(cardID: id)
            .id(id)
            .frame(width: width)
            .frame(maxHeight: .infinity)
            .background(Theme.sidebar)
            .overlay(alignment: .leading) { Theme.hairlineStrong.frame(width: 1).allowsHitTesting(false) }
            // A drawn gradient instead of .shadow: no blur pass while the panel moves.
            .background(alignment: .leading) {
                LinearGradient(colors: [.clear, .black.opacity(0.32)], startPoint: .leading, endPoint: .trailing)
                    .frame(width: 22)
                    .offset(x: -22)
                    .allowsHitTesting(false)
            }
            .overlay(alignment: .leading) { resizeHandle }
    }

    /// Dragging the leading edge resizes the panel only; the board stays put underneath.
    private var resizeHandle: some View {
        Color.clear
            .frame(width: 7)
            .contentShape(Rectangle())
            .offset(x: -3)
            .pointerStyle(.frameResize(position: .leading))
            .gesture(
                DragGesture(minimumDistance: 1, coordinateSpace: .global)
                    .onChanged { value in
                        let start = dragStartWidth ?? width
                        if dragStartWidth == nil { dragStartWidth = start }
                        liveWidth = Self.size.dragged(from: start, translation: value.translation.width,
                                                      available: layout.area.width)
                    }
                    .onEnded { _ in
                        if let w = liveWidth { storedWidth = Double(w.rounded()) }
                        liveWidth = nil
                        dragStartWidth = nil
                        if layout.inset > 0 { layout.inset = width }
                    })
    }

    /// Gives the board room to scroll its last column out from under the panel, but only once the
    /// slide has finished, and without animation, so it never costs a frame mid-slide.
    private func scheduleInset(open: Bool) {
        insetTask?.cancel()
        insetTask = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(320))
            guard !Task.isCancelled else { return }
            if open {
                layout.inset = width
            } else if insetHidden() {
                // Dropping it while the user looks at that spot would make the board jump; keep it then.
                layout.inset = 0
            }
        }
    }
}

/// The last item in the board's scroll content: empty room the width of the open panel.
struct CardPanelInsetSpacer: View {
    var layout: CardPanelLayout
    var body: some View {
        Color.clear.frame(width: layout.inset, height: 1)
            .transaction { $0.animation = nil }
    }
}

/// Escape closes the card panel. It only exists while the panel is open, so Escape keeps its usual
/// meaning everywhere else (cancelling a quick-add, closing sheets). Its own view, so selection
/// changes don't re-evaluate ContentView.
struct CloseCardPanelShortcut: View {
    @Environment(AppStore.self) private var store
    var body: some View {
        // Esc closes the open card; with no card open, the master panel.
        if store.selectedCardID != nil {
            Button("Close Card") { store.selectedCardID = nil }
                .keyboardShortcut(.cancelAction)
                .opacity(0)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        } else if store.masterPanelOpen {
            Button("Close Master") { withAnimation(Theme.springy) { store.masterPanelOpen = false } }
                .keyboardShortcut(.cancelAction)
                .opacity(0)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
    }
}

// MARK: Lazy menus

/// One entry of a menu built on click. The panel's pickers are themed buttons that build a native
/// NSMenu only when pressed, so opening the panel creates no popup-button controls.
struct MenuChoice {
    var title: String
    var image: NSImage? = nil
    var checked = false
    var action: () -> Void

    /// Pops the menu up under the pointer with the checked item aligned to it, like a popup button.
    @MainActor
    static func popUp(_ choices: [MenuChoice]) {
        let menu = NSMenu()
        menu.autoenablesItems = false
        var selected: NSMenuItem?
        for choice in choices {
            let item = ClosureMenuItem(title: choice.title, handler: choice.action)
            item.image = choice.image
            item.state = choice.checked ? .on : .off
            if choice.checked { selected = item }
            menu.addItem(item)
        }
        menu.popUp(positioning: selected, at: NSEvent.mouseLocation, in: nil)
    }
}

private final class ClosureMenuItem: NSMenuItem {
    private var handler: () -> Void = {}

    convenience init(title: String, handler: @escaping () -> Void) {
        self.init(title: title, action: #selector(fire), keyEquivalent: "")
        self.handler = handler
        target = self
    }

    @objc private func fire() { handler() }
}

extension NSImage {
    /// An SF Symbol drawn in one color, for menu items.
    static func tinted(_ symbol: String, _ color: Color, pointSize: CGFloat = 12) -> NSImage? {
        let config = NSImage.SymbolConfiguration(pointSize: pointSize, weight: .regular)
            .applying(.init(paletteColors: [NSColor(color)]))
        return NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?.withSymbolConfiguration(config)
    }
}

/// The up/down chevron that marks a button as a menu.
struct MenuChevron: View {
    var body: some View {
        Image(systemName: "chevron.up.chevron.down")
            .font(.system(size: 8, weight: .bold))
            .foregroundStyle(Theme.textFaint)
    }
}
