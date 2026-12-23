// Takes a picture of a process's windows with ScreenCaptureKit: shot PID TITLE OUT.png
import AppKit
import ScreenCaptureKit

let args = CommandLine.arguments
guard args.count == 4, let pid = Int32(args[1]) else { fatalError("usage: shot PID TITLE OUT.png") }
_ = NSApplication.shared
let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
let mine = content.windows.filter { $0.owningApplication?.processID == pid }
guard let window = mine.first(where: { $0.title == args[2] }), let display = content.displays.first else {
    fatalError("no window \(args[2])")
}
// The display cut to the window, with only this app's windows in it: a menu is a window of its own.
let filter = SCContentFilter(display: display, including: mine)
let config = SCStreamConfiguration()
let frame = window.frame.insetBy(dx: -12, dy: -12)
config.sourceRect = frame
config.width = Int(frame.width * 2)
config.height = Int(frame.height * 2)
config.showsCursor = false
let image: CGImage = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!
try png.write(to: URL(fileURLWithPath: args[3]))
print("\(args[3]) \(image.width)x\(image.height)")
