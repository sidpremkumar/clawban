import ClawbanRune
import RuneView
import SwiftUI

/// The whole Swift side of the spike: every screen is drawn by Rune, from rust/apps/ios.
@main
struct ClawbanRuneSpikeApp: App {
    var body: some Scene {
        WindowGroup {
            // Rune pads for the safe area and the keyboard itself, so SwiftUI must not.
            RuneHostView(factory: { clawban_ios_create_view() })
                .ignoresSafeArea()
        }
    }
}
