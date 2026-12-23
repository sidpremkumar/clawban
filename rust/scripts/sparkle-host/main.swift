// The Swift side of the handover in update-lab.sh: a windowless app around the UpdateController.swift beside it, the last one
// shipped, unchanged. So the feed it picks, and what it does with a downloaded update, are what installed copies do.
// It checks at once instead of in 30 minutes, and installs at once instead of when the Mac is idle.
//
//   Clawban --lab-log <file>
import AppKit

let arguments = CommandLine.arguments
let log = arguments.firstIndex(of: "--lab-log").map { arguments[$0 + 1] }

@MainActor func say(_ line: String) {
    guard let log, let file = FileHandle(forWritingAtPath: log) else { return }
    file.seekToEndOfFile()
    file.write(Data("\(line)\n".utf8))
    try? file.close()
}

@MainActor func watch() {
    let updates = UpdateController.shared
    let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"
    guard updates.enabled else { return say("\(version) swift doesn't update itself") }
    say("\(version) swift \(updates.betaUpdates ? "beta" : "stable") started")
    Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { timer in
        MainActor.assumeIsolated {
            if let next = updates.waitingVersion {
                timer.invalidate()
                say("\(version) swift Update ready: \(next)")
                updates.installWaitingUpdate()
            } else {
                updates.tick(now: .distantFuture, idleSeconds: 0)
            }
        }
    }
}

NSApplication.shared.setActivationPolicy(.accessory)
DispatchQueue.main.async { MainActor.assumeIsolated { watch() } }
NSApplication.shared.run()
