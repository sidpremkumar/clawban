#if DEBUG
import SwiftUI

/// Debug-only screenshot harness for scripts/ios-shots.sh: launch arguments open a screen and pick a device frame,
/// so the UI can be checked (and iterated on) in the Simulator without a phone.
///
///   -ClawbanShot yard | board | card:CLW-212 | canvas | switcher | settings
///   -ClawbanBoard rex           switch board first
///   -ClawbanDevice duo          draw the iPhone Duo's open screen: 680×1000pt with its 110pt status-bar column on
///                               the right, centred in an iPad simulator (sheets still present full screen)
enum ShotHarness {
    static let duoSize = CGSize(width: 680, height: 1000)
    static let duoStatusColumn: CGFloat = 110

    private static var defaults: UserDefaults { .standard }
    static var scenario: String? { defaults.string(forKey: "ClawbanShot") }
    static var isDuo: Bool { defaults.string(forKey: "ClawbanDevice") == "duo" }

    @MainActor static func apply(to store: AppStore) {
        if let board = defaults.string(forKey: "ClawbanBoard") { store.currentBoardID = board }
        guard let scenario else { return }
        switch scenario {
        case "board": store.screen = .board
        case "canvas": store.showCanvas = true
        case "switcher": store.showSwitcher = true
        case "settings": store.showSettings = true
        case let s where s.hasPrefix("card:"): store.openCardID = String(s.dropFirst(5))
        default: break
        }
    }
}

/// Wraps the app in the Duo frame when -ClawbanDevice duo is set; otherwise passes it through.
struct ShotDeviceFrame<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        if ShotHarness.isDuo {
            ZStack {
                Color(white: 0.25)
                content
                    .safeAreaPadding(.trailing, ShotHarness.duoStatusColumn)
                    .frame(width: ShotHarness.duoSize.width, height: ShotHarness.duoSize.height)
                    .overlay(alignment: .topTrailing) { statusColumn }
                    .clipShape(RoundedRectangle(cornerRadius: 36))
            }
            .ignoresSafeArea()
        } else {
            content
        }
    }

    /// Stand-in for the system's status column: arrow, clock and Wi-Fi, as on the real screen.
    private var statusColumn: some View {
        VStack(spacing: 8) {
            Image(systemName: "location.fill").font(.system(size: 15, weight: .semibold))
            Text("9:41").font(.system(size: 22, weight: .semibold))
            Image(systemName: "wifi").font(.system(size: 26, weight: .semibold))
        }
        .foregroundStyle(.white)
        .frame(width: ShotHarness.duoStatusColumn)
        .padding(.top, 100)
        .allowsHitTesting(false)
    }
}
#endif
