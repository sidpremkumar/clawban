#if DEBUG
import SwiftUI

/// Debug-only screenshot harness for scripts/ios-shots.sh: launch arguments open a screen and pick a device frame,
/// so the UI can be checked (and iterated on) in the Simulator without a phone.
///
///   -ClawbanShot yard | board | card:CLW-212 | canvas | switcher | settings
///   -ClawbanBoard rex           switch board first
enum ShotHarness {
    private static var defaults: UserDefaults { .standard }
    static var scenario: String? { defaults.string(forKey: "ClawbanShot") }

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
#endif
