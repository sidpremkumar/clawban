import ClawbanRune
import RuneView
import SwiftUI

/// Clawban for iPhone. Every screen is drawn by Rune, from rust/apps/ios/src, on mock data for now. Swift hosts it, and
/// has the web view that canvases are shown in.
@main
struct ClawbanApp: App {
    var body: some Scene {
        WindowGroup {
            // Rune pads for the safe area and the keyboard itself, so SwiftUI must not.
            RuneHostView(factory: { clawban_ios_create_view(Self.argument("ClawbanShot"), Self.argument("ClawbanBoard"), showCanvas) })
                .ignoresSafeArea()
                .preferredColorScheme(.dark)
        }
    }

    /// A launch argument of scripts/ios-shots.sh: `-ClawbanShot inbox`, `-ClawbanBoard rex`. Debug builds only.
    /// rust/apps/ios/src/shots.rs has what they can be.
    private static func argument(_ name: String) -> String? {
        #if DEBUG
        UserDefaults.standard.string(forKey: name)
        #else
        nil
        #endif
    }
}
