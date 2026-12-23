// Takes a picture of an app's window, wherever it is behind others: shot PID OUT.png
import AppKit
import ScreenCaptureKit

let args = CommandLine.arguments
guard args.count == 3, let pid = Int32(args[1]) else { fatalError("usage: shot PID OUT.png") }
_ = NSApplication.shared
let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
guard let window = content.windows.first(where: { $0.owningApplication?.processID == pid && $0.title == "Crash trial" }) else { fatalError("no window") }
let config = SCStreamConfiguration()
config.width = Int(window.frame.width * 2)
config.height = Int(window.frame.height * 2)
config.showsCursor = false
let image: CGImage = try await SCScreenshotManager.captureImage(contentFilter: SCContentFilter(desktopIndependentWindow: window), configuration: config)
try NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[2]))
