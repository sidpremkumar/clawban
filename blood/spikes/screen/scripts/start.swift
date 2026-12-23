// Milliseconds from starting the program to its window being on screen: start PROGRAM [TIMES, 5]
import CoreGraphics
import Foundation

let args = CommandLine.arguments
for _ in 0..<(args.count > 2 ? Int(args[2])! : 5) {
    let app = Process()
    app.executableURL = URL(fileURLWithPath: args[1])
    app.arguments = ["chat"]
    let from = ProcessInfo.processInfo.systemUptime
    try app.run()
    var shown = false
    while !shown && ProcessInfo.processInfo.systemUptime - from < 10 {
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as! [[String: Any]]
        shown = windows.contains { $0[kCGWindowOwnerPID as String] as? Int32 == app.processIdentifier && $0[kCGWindowLayer as String] as? Int == 0 }
        if !shown { usleep(1000) }
    }
    print(shown ? String(format: "window on screen after %.0f ms", (ProcessInfo.processInfo.systemUptime - from) * 1000) : "no window in 10 s")
    Thread.sleep(forTimeInterval: 1.5)
    app.terminate()
    app.waitUntilExit()
    Thread.sleep(forTimeInterval: 1)
}
