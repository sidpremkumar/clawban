// swift-tools-version: 6.0
import PackageDescription

/// The way between the iPhone app and the Mac: docs/ios-connection.md. Much of it comes from BetterRDP.
/// The iPhone app has `ClawbanLink` in it, and the Mac app `clawban-gate` beside its engine. `link-trial` tries the way out over a real relay.
let package = Package(
    name: "ClawbanLink",
    platforms: [.macOS(.v15), .iOS(.v18)],
    products: [.library(name: "ClawbanLink", targets: ["ClawbanLink"]), .executable(name: "clawban-gate", targets: ["clawban-gate"]), .executable(name: "link-trial", targets: ["link-trial"])],
    targets: [
        .target(name: "ClawbanLink", swiftSettings: [.swiftLanguageMode(.v5)]),
        .executableTarget(name: "link-trial", dependencies: ["ClawbanLink"], swiftSettings: [.swiftLanguageMode(.v5)]),
        .target(name: "GateCore", dependencies: ["ClawbanLink"], swiftSettings: [.swiftLanguageMode(.v5)]),
        .executableTarget(name: "clawban-gate", dependencies: ["ClawbanLink", "GateCore"], swiftSettings: [.swiftLanguageMode(.v5)]),
        .testTarget(name: "GateCoreTests", dependencies: ["ClawbanLink", "GateCore"], swiftSettings: [.swiftLanguageMode(.v5)]),
        .testTarget(name: "ClawbanLinkTests", dependencies: ["ClawbanLink"], swiftSettings: [.swiftLanguageMode(.v5)]),
    ]
)
