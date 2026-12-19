#if DEBUG
import SwiftUI

/// Debug-only screenshot harness for scripts/ios-shots.sh: launch arguments open a screen and pick a device frame,
/// so the UI can be checked (and iterated on) in the Simulator without a phone.
///
///   -ClawbanShot missions | inbox | board | mission:review-gate | card:CLW-212 | chat | canvas | switcher | settings
///   -ClawbanBoard rex           switch board first
enum ShotHarness {
    private static var defaults: UserDefaults { .standard }
    static var scenario: String? { defaults.string(forKey: "ClawbanShot") }

    @MainActor static func apply(to store: AppStore) {
        if let board = defaults.string(forKey: "ClawbanBoard") { store.currentBoardID = board }
        guard let scenario else { return }
        switch scenario {
        case "inbox": store.screen = .inbox
        case "board": store.screen = .board
        case "chat": store.path = [.boardChat]
        case "canvas": store.showCanvas = true
        case "switcher": store.showSwitcher = true
        case "settings": store.showSettings = true
        case let s where s.hasPrefix("card:"): store.path = [.card(String(s.dropFirst(5)))]
        case let s where s.hasPrefix("mission:"): store.path = [.mission(String(s.dropFirst(8)))]
        default: break
        }
    }
}
#endif
