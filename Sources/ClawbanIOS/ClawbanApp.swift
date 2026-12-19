import SwiftUI

/// Clawban for iPhone. Mock data only for now.
/// Every push to main that changes Sources/ClawbanIOS ships a TestFlight build (docs/ios.md).
@main
struct ClawbanApp: App {
    @State private var store = AppStore()

    var body: some Scene {
        WindowGroup {
            root
                .environment(store)
                .preferredColorScheme(.dark)
        }
    }

    @ViewBuilder private var root: some View {
        #if DEBUG
        ShotDeviceFrame { RootView() }
            .onAppear { ShotHarness.apply(to: store) }
        #else
        RootView()
        #endif
    }
}
