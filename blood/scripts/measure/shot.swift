// Takes a picture of a process's largest window with ScreenCaptureKit: shot PID OUT.png
import AppKit
import ScreenCaptureKit

let args = CommandLine.arguments
guard args.count == 3, let pid = Int32(args[1]) else { fatalError("usage: shot PID OUT.png") }
_ = NSApplication.shared
let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
let mine = content.windows.filter { $0.owningApplication?.processID == pid }
guard let window = mine.max(by: { $0.frame.width < $1.frame.width }) else { print("no window to take a picture of"); exit(1) }
let config = SCStreamConfiguration()
config.width = Int(window.frame.width)
config.height = Int(window.frame.height)
config.showsCursor = false
let image: CGImage = try await SCScreenshotManager.captureImage(contentFilter: SCContentFilter(desktopIndependentWindow: window), configuration: config)
try NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[2]))
