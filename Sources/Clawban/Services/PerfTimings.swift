import AppKit
import QuartzCore

/// Settings → Diagnostics → "Log performance timings" (or `-perf-timings` on the command line): times board switches
/// and the captain panel (open, close, width, divider drags), and the sidebar's slide in the installed app and appends
/// one line per action to `~/Library/Logs/Clawban/perf.log`.
/// Lines hold only fixed labels and numbers (no titles, notes, paths or ids). Off by default; while off nothing is
/// installed and a call is one bool check. (`Perf.hit` counts view bodies behind a launch flag; this times actions.)
///
/// Per action:
/// - `cpu_ms`: main-thread CPU time (`CLOCK_THREAD_CPUTIME_ID`) from the start of the run-loop turn that handled the
///   action (its wake-up or entry) to the last time the main thread went idle before the next frame.
/// - `idle_ms`: wall time from the action to the main thread first going idle (it can't draw before then).
/// - `frame_ms`: wall time from the action to the first display-link callback after the main thread went idle:
///   the next frame it could show the update in (to within one refresh interval). -1 if none came in 5 s.
/// - `cards`: cards in the board's shown columns (Done and Canceled hidden, its mission filter applied).
@MainActor
enum PerfTimings {
    static let enabledKey = "perfTimingsEnabled"
    private(set) static var enabled = false

    enum Event: String {
        case boardSwitch = "switch"
        case panelOpen = "panel.open"
        case panelClose = "panel.close"
        case panelWidth = "panel.width"
        case panelDrag = "panel.drag"
        case mateSelect = "captain.select"
        case sidebar = "sidebar.toggle"
    }

    private struct Pending {
        var event: Event
        var generation: Int
        var actionTime: CFTimeInterval
        var cpuStart: UInt64
        var cpuEnd: UInt64
        var idleTime: CFTimeInterval?
        var cards: () -> Int
    }

    private struct Drag {
        var event: Event = .panelDrag
        var start: CFTimeInterval
        var cpuStart: UInt64
        var frames = 0
        var lastFrame: CFTimeInterval?
        var maxGap: CFTimeInterval = 0
    }

    private static var pending: Pending?
    private static var drag: Drag?
    private static var generation = 0
    /// Main-thread CPU at the start of the current run-loop turn.
    private static var turnStartCPU: UInt64 = 0
    private static var observer: CFRunLoopObserver?
    private static var link: CADisplayLink?
    private static let linkTarget = LinkTarget()
    private static let file = PerfLogFile(url: PerfLogFile.defaultURL)
    private static let queue = DispatchQueue(label: "com.sidpremkumar.clawban.perf-log", qos: .utility)

    /// Turns timing on or off: installs or removes the run-loop observer. Called at launch and by the setting.
    static func configure(enabled on: Bool) {
        guard on != enabled else { return }
        enabled = on
        if on {
            turnStartCPU = threadCPU()
            let obs = CFRunLoopObserverCreateWithHandler(
                nil, CFRunLoopActivity.entry.rawValue | CFRunLoopActivity.afterWaiting.rawValue
                    | CFRunLoopActivity.beforeWaiting.rawValue,
                true, CFIndex.max  // after Core Animation's commit observer, so the turn's drawing work is counted
            ) { _, activity in
                MainActor.assumeIsolated { runLoopActivity(activity) }
            }
            CFRunLoopAddObserver(CFRunLoopGetMain(), obs, .commonModes)
            observer = obs
        } else {
            if let observer { CFRunLoopObserverInvalidate(observer) }
            observer = nil
            pending = nil
            drag = nil
            stopLinkIfIdle()
        }
    }

    /// Starts timing `event`, which was just triggered. `cards` is read once the frame is shown, outside the timing.
    /// A measurement still waiting for its frame is logged as it stands (`superseded=1`).
    static func mark(_ event: Event, cards: @escaping () -> Int) {
        guard enabled else { return }
        if let p = pending { finish(p, frameTime: nil, superseded: true) }
        generation += 1
        let now = threadCPU()
        pending = Pending(event: event, generation: generation, actionTime: CACurrentMediaTime(),
                          cpuStart: min(turnStartCPU, now), cpuEnd: now, cards: cards)
        startLink()
        let gen = generation
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) {
            MainActor.assumeIsolated {
                if let p = pending, p.generation == gen { finish(p, frameTime: nil, superseded: false) }
            }
        }
    }

    /// A divider drag (or the sidebar's slide) started: counts the frames the main thread serves until `dragEnded`.
    static func dragBegan(_ event: Event = .panelDrag) {
        guard enabled, drag == nil else { return }
        drag = Drag(event: event, start: CACurrentMediaTime(), cpuStart: threadCPU())
        startLink()
    }

    static func dragEnded() {
        guard enabled, let d = drag else { return }
        drag = nil
        let dur = CACurrentMediaTime() - d.start
        let cpu = Double(threadCPU() &- d.cpuStart) / 1e6
        let fps = dur > 0 ? Double(d.frames) / dur : 0
        write(d.event, [("dur_ms", dur * 1000), ("frames", Double(d.frames)), ("fps", fps),
                        ("max_gap_ms", d.maxGap * 1000), ("cpu_ms", cpu)], cards: nil)
        stopLinkIfIdle()
    }

    // MARK: - Run loop and frames

    private static func runLoopActivity(_ activity: CFRunLoopActivity) {
        let cpu = threadCPU()
        if activity == .beforeWaiting {
            guard var p = pending else { return }
            p.cpuEnd = cpu
            if p.idleTime == nil { p.idleTime = CACurrentMediaTime() }
            pending = p
        } else {
            turnStartCPU = cpu
        }
    }

    fileprivate static func frame(_ link: CADisplayLink) {
        let now = CACurrentMediaTime()
        if var d = drag {
            if let last = d.lastFrame { d.maxGap = max(d.maxGap, now - last) }
            d.lastFrame = now
            d.frames += 1
            drag = d
        }
        if let p = pending, p.idleTime != nil { finish(p, frameTime: now, superseded: false) }
    }

    private static func finish(_ p: Pending, frameTime: CFTimeInterval?, superseded: Bool) {
        pending = nil
        let cpu = Double(p.cpuEnd &- p.cpuStart) / 1e6
        let idle = p.idleTime.map { ($0 - p.actionTime) * 1000 } ?? -1
        let frame = frameTime.map { ($0 - p.actionTime) * 1000 } ?? -1
        var fields: [(String, Double)] = [("cpu_ms", cpu), ("idle_ms", idle), ("frame_ms", frame)]
        if superseded { fields.append(("superseded", 1)) }
        write(p.event, fields, cards: p.cards())
        stopLinkIfIdle()
    }

    private static func startLink() {
        guard link == nil else { return }
        let source: CADisplayLink? = (NSApp.keyWindow ?? NSApp.mainWindow)?
            .displayLink(target: linkTarget, selector: #selector(LinkTarget.tick(_:)))
            ?? NSScreen.main?.displayLink(target: linkTarget, selector: #selector(LinkTarget.tick(_:)))
        source?.add(to: .main, forMode: .common)
        link = source
    }

    private static func stopLinkIfIdle() {
        guard pending == nil, drag == nil else { return }
        link?.invalidate()
        link = nil
    }

    private static func write(_ event: Event, _ fields: [(String, Double)], cards: Int?) {
        let line = PerfLogFile.line(at: Date(), event: event.rawValue, fields: fields, cards: cards)
        let file = file
        queue.async { file.append(line) }
    }

    private static func threadCPU() -> UInt64 { clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) }

    private final class LinkTarget: NSObject {
        @objc func tick(_ link: CADisplayLink) {
            MainActor.assumeIsolated { PerfTimings.frame(link) }
        }
    }
}

/// The perf log: one line per measurement, kept under `maxBytes` by dropping its older half once it grows past it.
/// Used from one serial queue.
final class PerfLogFile: @unchecked Sendable {
    static let defaultURL = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent("Library/Logs/Clawban/perf.log")

    let url: URL
    let maxBytes: Int

    init(url: URL, maxBytes: Int = 1_000_000) {
        self.url = url
        self.maxBytes = maxBytes
    }

    /// `2026-12-17T10:11:12.345Z switch cpu_ms=123.4 idle_ms=150.2 frame_ms=160.1 cards=42`
    static func line(at date: Date, event: String, fields: [(String, Double)], cards: Int?) -> String {
        let stamp = date.formatted(Date.ISO8601FormatStyle(includingFractionalSeconds: true))
        var parts = [stamp, event]
        for (key, value) in fields { parts.append("\(key)=\(String(format: "%.1f", value))") }
        if let cards { parts.append("cards=\(cards)") }
        return parts.joined(separator: " ")
    }

    func append(_ line: String) {
        let fm = FileManager.default
        try? fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let data = Data((line + "\n").utf8)
        guard let size = (try? fm.attributesOfItem(atPath: url.path))?[.size] as? Int else {
            try? data.write(to: url)
            return
        }
        if size + data.count > maxBytes {
            trim()
        }
        guard let handle = try? FileHandle(forWritingTo: url) else { return }
        defer { try? handle.close() }
        _ = try? handle.seekToEnd()
        try? handle.write(contentsOf: data)
    }

    /// Keeps the newer half of the file, from a line start.
    private func trim() {
        guard let old = try? Data(contentsOf: url) else { return }
        var start = old.count / 2
        if let nl = old[start...].firstIndex(of: UInt8(ascii: "\n")) { start = nl + 1 } else { start = old.count }
        try? Data(old[start...]).write(to: url, options: .atomic)
    }
}
