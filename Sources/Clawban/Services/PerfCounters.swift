import Foundation
import os

/// Debug aid: with `-perf-counters` on the command line, counts how often chosen view bodies and callbacks run
/// and logs the totals every 5 s (`log show --predicate 'category == "perf"' --last 2m`). Off by default, so a
/// call is one bool check.
@MainActor
enum Perf {
    static let enabled = CommandLine.arguments.contains("-perf-counters")
    private static var counts: [String: Int] = [:]
    private static var timer: Timer?
    private static let log = Logger(subsystem: "com.sidpremkumar.clawban", category: "perf")

    static func hit(_ name: String) {
        guard enabled else { return }
        counts[name, default: 0] += 1
        if timer == nil {
            timer = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in
                MainActor.assumeIsolated { flush() }
            }
        }
    }

    private static func flush() {
        guard !counts.isEmpty else { return }
        let line = counts.sorted { $0.value > $1.value }.map { "\($0.key)=\($0.value)" }.joined(separator: " ")
        log.notice("\(line, privacy: .public)")
        FileHandle.standardError.write(Data((line + "\n").utf8))
        counts.removeAll()
    }
}
