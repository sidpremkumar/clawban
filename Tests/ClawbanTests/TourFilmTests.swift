import AppKit
import SwiftUI
import XCTest
@testable import Clawban

/// Renders the frames of the video in the README (`docs/getting-started.mp4`) from the real `GettingStartedView`, so the
/// film can't drift from the app. It does nothing in a normal test run: `scripts/render-tour-video.sh` sets the
/// folder to write to and turns the frames into the mp4.
@MainActor
final class TourFilmTests: XCTestCase {
    static let fps = 24.0
    /// The fewest seconds any step is on screen, so short loops (the setup steps) still have time to read.
    static let minSeconds = 4.0

    func testRenderFrames() throws {
        guard let path = ProcessInfo.processInfo.environment["CLAWBAN_TOUR_FRAMES_DIR"] else {
            throw XCTSkip("Set CLAWBAN_TOUR_FRAMES_DIR (scripts/render-tour-video.sh does) to render the film.")
        }
        let dir = URL(fileURLWithPath: path, isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)

        let store = AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("tourfilm-\(UUID()).json"))
        let linear = LinearSync(store: store)
        let size = NSSize(width: 600, height: 620)
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.borderless],
                              backing: .buffered, defer: false)

        for (i, step) in TourStep.allCases.enumerated() {
            let period = TourStage.loopSeconds(step.scene)
            let seconds = max(period, Self.minSeconds)
            let frames = Int(seconds * Self.fps)
            func root(_ t: Double) -> AnyView {
                AnyView(GettingStartedView(initialStep: i).environment(linear).environment(\.tourFilmTime, t))
            }
            let host = NSHostingView(rootView: root(0))
            host.frame = NSRect(origin: .zero, size: size)
            window.contentView = host
            func render(_ t: Double) throws -> NSBitmapImageRep {
                host.rootView = root(t)
                host.layoutSubtreeIfNeeded()
                RunLoop.main.run(until: Date().addingTimeInterval(0.004))
                let rep = try XCTUnwrap(NSBitmapImageRep(
                    bitmapDataPlanes: nil, pixelsWide: 1200, pixelsHigh: 1240, bitsPerSample: 8, samplesPerPixel: 4,
                    hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
                rep.size = size  // 1200 px over 600 pt: a 2x render
                host.cacheDisplay(in: host.bounds, to: rep)
                return rep
            }
            for k in 0..<frames {
                let t = (Double(k) / Self.fps / period).truncatingRemainder(dividingBy: 1)
                let png = try XCTUnwrap(try render(t).representation(using: .png, properties: [:]))
                try png.write(to: dir.appendingPathComponent(String(format: "s%02d_%04d.png", i, k)))
            }
            // A still of the picture alone (the stage is the top 284 pt), for the README. One per scene.
            if step.scene != .setup, TourStep.allCases.first(where: { $0.scene == step.scene }) == step {
                let full = try XCTUnwrap(try render(TourStage.stillTime(step.scene)).cgImage)
                let stage = try XCTUnwrap(full.cropping(to: CGRect(x: 0, y: 0, width: 1200, height: 568)))
                let png = try XCTUnwrap(NSBitmapImageRep(cgImage: stage).representation(using: .png, properties: [:]))
                try png.write(to: dir.appendingPathComponent("still_\(step.scene).png"))
            }
            // The script needs each step's length to line the clips up.
            try "\(frames)".write(to: dir.appendingPathComponent(String(format: "s%02d.frames", i)), atomically: true, encoding: .utf8)
        }
    }
}
