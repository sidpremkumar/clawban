// Looks at a process's windows from outside, also when they are behind others:
//   eyes shot PID TITLE OUT.png     a picture, by ScreenCaptureKit; TITLE - is its widest window
//   eyes ax PID                     the accessibility tree, as VoiceOver reads it
//   eyes press PID LABEL            presses the first element with that label, through accessibility
import AppKit
import ScreenCaptureKit

func stop(_ why: String) -> Never {
    FileHandle.standardError.write(Data("eyes: \(why)\n".utf8))
    exit(1)
}

func shot(_ pid: Int32, _ title: String, _ path: String) async throws {
    let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
    let fitting = content.windows.filter { $0.owningApplication?.processID == pid && (title == "-" || $0.title == title) }
    guard let window = title == "-" ? fitting.max(by: { $0.frame.width < $1.frame.width }) : fitting.first else {
        stop("no window \(title)")
    }
    let filter = SCContentFilter(desktopIndependentWindow: window)
    let config = SCStreamConfiguration()
    config.width = Int(window.frame.width * 2)
    config.height = Int(window.frame.height * 2)
    config.showsCursor = false
    config.ignoreShadowsSingleWindow = true
    let image: CGImage = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
    guard let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else { stop("no PNG") }
    try png.write(to: URL(fileURLWithPath: path))
}

func get(_ e: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    return AXUIElementCopyAttributeValue(e, name as CFString, &value) == .success ? value : nil
}

func line(_ e: AXUIElement) -> String {
    ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXIndex", "AXSelected", "AXFocused"].compactMap { name in
        guard let v = get(e, name), case let text = "\(v)", !text.isEmpty else { return nil }
        return "\(name.dropFirst(2))=\(text)"
    }.joined(separator: " ")
}

func walk(_ e: AXUIElement, _ depth: Int, _ visit: (AXUIElement, Int) -> Void) {
    visit(e, depth)
    for child in get(e, "AXChildren") as? [AXUIElement] ?? [] { walk(child, depth + 1, visit) }
}

let args = CommandLine.arguments
guard args.count >= 3, let pid = Int32(args[2]) else { stop("shot PID TITLE OUT.png | ax PID | press PID LABEL") }
if args[1] == "shot", args.count == 5 {
    _ = NSApplication.shared
    do { try await shot(pid, args[3], args[4]) } catch { stop("no picture: \(error)") }
    exit(0)
}
guard let windows = get(AXUIElementCreateApplication(pid), "AXWindows") as? [AXUIElement], !windows.isEmpty else {
    stop("no windows to read. Is this terminal allowed under Privacy & Security, Accessibility?")
}
for window in windows {
    walk(window, 0) { e, depth in
        if args[1] == "ax" { print(String(repeating: "  ", count: depth) + line(e)) }
        else if args.count == 4, (get(e, "AXTitle") as? String ?? get(e, "AXDescription") as? String) == args[3] {
            exit(AXUIElementPerformAction(e, "AXPress" as CFString) == .success ? 0 : 1)
        }
    }
}
if args[1] != "ax" { stop("nothing to press is called \(args.dropFirst(3).joined())") }
