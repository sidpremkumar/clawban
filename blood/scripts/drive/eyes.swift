// Looks at a process's windows from outside, also when they are behind others:
//   eyes shot PID TITLE OUT.png     a picture, by ScreenCaptureKit; TITLE - is its widest window
//   eyes pixel PID TITLE X Y RRGGBB   waits up to 3 seconds until the window's picture has about that colour there
//   eyes ax PID                     the accessibility tree, as VoiceOver reads it
//   eyes expect PID WORDS           waits up to 3 seconds until some element's text has the words in it
//   eyes gone PID WORDS             the same, until no element's text has them
//   eyes see PID TITLE WORDS        the same, but reads the picture: a window can lag behind its accessibility tree
//   eyes press PID LABEL            presses the first element with that label, through accessibility
// It ends by itself: after a few seconds more than it may wait, and with the app it looks at. Exit codes: 0 done, 1 not found
// or not so, 5 macOS doesn't let this terminal take pictures, 6 no answer in time or the app is gone.
import AppKit
import ScreenCaptureKit
import Vision

func stop(_ why: String, _ code: Int32 = 1) -> Never {
    FileHandle.standardError.write(Data("eyes: \(why)\n".utf8))
    _exit(code)
}

// How long `expect`, `see` and `pixel` look again, and how long macOS may take to answer.
let patience = 3.0, answer = 5.0

// Away from the main thread, which may be the one that hangs.
func endInTime(_ pid: Int32, _ what: String) -> DispatchSourceProcess {
    let queue = DispatchQueue(label: "end in time", qos: .userInteractive)
    let gone = DispatchSource.makeProcessSource(identifier: pid, eventMask: .exit, queue: queue)
    gone.setEventHandler { stop("the app is gone", 6) }
    gone.resume()
    if kill(pid, 0) != 0 { stop("the app is gone", 6) }
    let limit = (["expect", "gone", "see", "pixel"].contains(what) ? patience : 0) + answer
    queue.asyncAfter(deadline: .now() + limit) { stop("\(what) got no answer in \(Int(limit)) seconds", 6) }
    return gone
}

func refused() -> Never { stop("macOS doesn't let this terminal take pictures (Screen Recording is off for it). This is no fault of the app.", 5) }

func noPicture(_ error: Error) -> Never {
    let e = error as NSError
    if e.domain == SCStreamErrorDomain, e.code == SCStreamError.userDeclined.rawValue { refused() }
    stop("no picture: \(error)")
}

func picture(_ pid: Int32, _ title: String) async throws -> CGImage {
    // Only asks whether it is allowed. ScreenCaptureKit would make macOS ask the user.
    guard CGPreflightScreenCaptureAccess() else { refused() }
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
    config.colorSpaceName = CGColorSpace.sRGB
    return try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
}

func shot(_ pid: Int32, _ title: String, _ path: String) async throws {
    let image = try await picture(pid, title)
    guard let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else { stop("no PNG") }
    try png.write(to: URL(fileURLWithPath: path))
}

func pixel(_ pid: Int32, _ title: String, _ x: Int, _ y: Int, _ wanted: String) async throws {
    let end = Date(timeIntervalSinceNow: patience), want = Int(wanted, radix: 16) ?? 0
    var has: [Int] = []
    repeat {
        guard let c = NSBitmapImageRep(cgImage: try await picture(pid, title)).colorAt(x: x * 2, y: y * 2) else { stop("no pixel at \(x) \(y)") }
        has = [c.redComponent, c.greenComponent, c.blueComponent].map { Int(($0 * 255).rounded()) }
        if zip(has, [want >> 16, want >> 8 & 255, want & 255]).allSatisfy({ abs($0 - $1) <= 12 }) { return }
    } while Date() < end
    stop("\(x) \(y) is \(has.map { String(format: "%02x", $0) }.joined()), not \(wanted)")
}

func see(_ pid: Int32, _ title: String, _ words: String) async throws {
    let end = Date(timeIntervalSinceNow: patience)
    var seen: [String] = []
    repeat {
        let text = VNRecognizeTextRequest()
        try VNImageRequestHandler(cgImage: try await picture(pid, title)).perform([text])
        seen = (text.results ?? []).compactMap { $0.topCandidates(1).first?.string }
        if seen.contains(where: { $0.contains(words) }) { return }
    } while Date() < end
    stop("\"\(words)\" isn't in the picture, only: \(seen.joined(separator: " | "))")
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
guard args.count >= 3, let pid = Int32(args[2]) else { stop("shot PID TITLE OUT.png | ax PID | expect PID WORDS | see PID TITLE WORDS | pixel PID TITLE X Y RRGGBB | press PID LABEL") }
let ending = endInTime(pid, args[1])
if ["shot", "see"].contains(args[1]), args.count == 5 {
    _ = NSApplication.shared
    do { try await args[1] == "see" ? see(pid, args[3], args[4]) : shot(pid, args[3], args[4]) } catch { noPicture(error) }
    exit(0)
}
if args[1] == "pixel", args.count == 7, let x = Int(args[4]), let y = Int(args[5]) {
    _ = NSApplication.shared
    do { try await pixel(pid, args[3], x, y, args[6]) } catch { noPicture(error) }
    exit(0)
}
if ["expect", "gone"].contains(args[1]), args.count == 4 {
    var seen: [String] = []
    let end = Date(timeIntervalSinceNow: patience)
    repeat {
        seen = []
        for window in get(AXUIElementCreateApplication(pid), "AXWindows") as? [AXUIElement] ?? [] {
            walk(window, 0) { e, _ in seen += ["AXTitle", "AXDescription", "AXValue"].compactMap { get(e, $0) as? String } }
        }
        if !seen.isEmpty, seen.contains(where: { $0.contains(args[3]) }) == (args[1] == "expect") { exit(0) }
        usleep(100_000)
    } while Date() < end
    stop("\"\(args[3])\" is\(args[1] == "gone" ? " still" : "n't") there, only: \(seen.filter { !$0.isEmpty }.joined(separator: " | "))")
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
