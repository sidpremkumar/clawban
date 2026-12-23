// What the lab can't do from a shell.
//
//   lab-tool quit <pid>            ask an app to quit, as the Dock does
//   lab-tool handler <scheme>      the app macOS opens such links with
//   lab-tool shot <pid> <png>      a picture of the app's windows, with ScreenCaptureKit
import AppKit
import ScreenCaptureKit

func fail(_ why: String) -> Never {
    FileHandle.standardError.write(Data("lab-tool: \(why)\n".utf8))
    exit(1)
}

/// The app's windows side by side on the desktop as they are, cut to the area they cover.
func shot(pid: pid_t, to path: String) async throws {
    let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
    let windows = content.windows.filter { $0.owningApplication?.processID == pid && $0.windowLayer < 20 && $0.frame.height > 60 }
    guard let first = windows.first else { fail("no window of \(pid)") }
    let area = windows.dropFirst().reduce(first.frame) { $0.union($1.frame) }.insetBy(dx: -24, dy: -24)
    guard let display = content.displays.first(where: { $0.frame.intersects(area) }) else { fail("no display") }
    let config = SCStreamConfiguration()
    config.sourceRect = area.offsetBy(dx: -display.frame.minX, dy: -display.frame.minY)
    config.width = Int(area.width) * 2
    config.height = Int(area.height) * 2
    config.showsCursor = false
    let grey = CGColor(gray: 0.5, alpha: 1)
    config.backgroundColor = grey
    // Only this app's windows: nothing else on the user's screen gets into a public picture.
    let filter = SCContentFilter(display: display, including: windows)
    let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
    withExtendedLifetime(grey) {}
    guard let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else { fail("no picture") }
    try png.write(to: URL(fileURLWithPath: path))
}

let args = Array(CommandLine.arguments.dropFirst())
switch (args.first, args.count) {
case ("quit", 2):
    guard let pid = pid_t(args[1]), let app = NSRunningApplication(processIdentifier: pid) else { fail("no app \(args[1])") }
    if !app.terminate() { fail("can't ask \(pid) to quit") }
case ("handler", 2):
    let app = URL(string: "\(args[1])://x").flatMap { NSWorkspace.shared.urlForApplication(toOpen: $0) }
    print(app?.path ?? "none")
case ("shot", 3):
    guard let pid = pid_t(args[1]) else { fail("no app \(args[1])") }
    _ = NSApplication.shared
    do { try await shot(pid: pid, to: args[2]) } catch { fail("\(error)") }
default:
    fail("usage: lab-tool quit <pid> | handler <scheme> | shot <pid> <png>")
}
