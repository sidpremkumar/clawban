// Looks at a process's windows from outside, also when they are behind others:
//   eyes shot PID TITLE OUT.png     a picture, by ScreenCaptureKit
//   eyes pixel PID TITLE X Y RRGGBB   fails unless the window shows about that colour there, in points from its top left
//   eyes ax PID                     the accessibility tree, as VoiceOver reads it
//   eyes says PID TEXT              fails unless an element reads exactly so
//   eyes press PID LABEL            presses the first element with that label, through accessibility
import AppKit
import ScreenCaptureKit

func stop(_ why: String) -> Never {
    FileHandle.standardError.write(Data("eyes: \(why)\n".utf8))
    exit(1)
}

func picture(_ pid: Int32, _ title: String) async throws -> CGImage {
    let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
    guard let window = content.windows.first(where: { $0.owningApplication?.processID == pid && $0.title == title }) else {
        stop("no window \(title)")
    }
    let filter = SCContentFilter(desktopIndependentWindow: window)
    let config = SCStreamConfiguration()
    config.width = Int(window.frame.width * 2)
    config.height = Int(window.frame.height * 2)
    config.showsCursor = false
    config.ignoreShadowsSingleWindow = true
    config.colorSpaceName = CGColorSpace.sRGB
    return try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
}

func shot(_ pid: Int32, _ title: String, _ path: String) async throws {
    let image = try await picture(pid, title)
    guard let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else { stop("no PNG") }
    try png.write(to: URL(fileURLWithPath: path))
}

func pixel(_ pid: Int32, _ title: String, _ x: Int, _ y: Int, _ wanted: String) async throws {
    guard let c = NSBitmapImageRep(cgImage: try await picture(pid, title)).colorAt(x: x * 2, y: y * 2), let want = Int(wanted, radix: 16) else {
        stop("no pixel at \(x) \(y)")
    }
    let has = [c.redComponent, c.greenComponent, c.blueComponent].map { Int(($0 * 255).rounded()) }
    let far = zip(has, [want >> 16, want >> 8 & 255, want & 255]).map { abs($0 - $1) }.max()!
    if far > 12 { stop("\(x) \(y) is \(has.map { String(format: "%02x", $0) }.joined()), not \(wanted)") }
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
guard args.count >= 3, let pid = Int32(args[2]) else { stop("shot PID TITLE OUT.png | pixel PID TITLE X Y RRGGBB | ax PID | press PID LABEL") }
if args[1] == "shot", args.count == 5 {
    _ = NSApplication.shared
    do { try await shot(pid, args[3], args[4]) } catch { stop("no picture: \(error)") }
    exit(0)
}
if args[1] == "pixel", args.count == 7, let x = Int(args[4]), let y = Int(args[5]) {
    _ = NSApplication.shared
    do { try await pixel(pid, args[3], x, y, args[6]) } catch { stop("no picture: \(error)") }
    exit(0)
}
guard let windows = get(AXUIElementCreateApplication(pid), "AXWindows") as? [AXUIElement], !windows.isEmpty else {
    stop("no windows to read. Is this terminal allowed under Privacy & Security, Accessibility?")
}
for window in windows {
    walk(window, 0) { e, depth in
        if args[1] == "says", args.count == 4 {
            if ["AXTitle", "AXDescription", "AXValue"].contains(where: { get(e, $0) as? String == args[3] }) { exit(0) }
        } else if args[1] == "ax" { print(String(repeating: "  ", count: depth) + line(e)) }
        else if args.count == 4, (get(e, "AXTitle") as? String ?? get(e, "AXDescription") as? String) == args[3] {
            exit(AXUIElementPerformAction(e, "AXPress" as CFString) == .success ? 0 : 1)
        }
    }
}
if args[1] == "says" { stop("nothing reads \(args.dropFirst(3).joined())") }
if args[1] != "ax" { stop("nothing to press is called \(args.dropFirst(3).joined())") }
