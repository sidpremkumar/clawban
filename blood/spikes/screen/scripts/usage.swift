// CPU and memory of the trial app, read from outside it. The board trial's (blood/spikes/board), without its drag, so that
// the figures can be set side by side.
//   usage run LOG SETTLE SECONDS ACTION -- BINARY ARGS..   starts it, waits SETTLE, then samples once a second for SECONDS
//   usage start TIMES -- BINARY ARGS..                     time from starting the process to its first window on screen
// ACTION is what happens to its window meanwhile, sent from this process, so any app can be measured the same way:
//   none | hide | roll:X,Y (the wheel, 40 points 120 times a second, two seconds up and two down)
//   down:X,Y,TIMES (the wheel down so many times 40 points) | down-hide:X,Y,TIMES (and then hidden)
// X and Y count from the top left of a 900 point high content area. SHOT=PATH TITLE=WINDOW saves a picture at the end,
// FOOTPRINT=PATH what the memory is made of. START_LOG=PATH keeps what the app says as it starts.
// CPU is user + system time (100% is one core). Memory is phys_footprint, the figure `footprint -p` prints.
import AppKit
import CoreGraphics
import Foundation

typealias Disclaim = @convention(c) (UnsafeMutablePointer<posix_spawnattr_t?>, Int32) -> Int32
typealias Responsible = @convention(c) (pid_t) -> pid_t
func symbol<T>(_ name: String, _: T.Type) -> T { unsafeBitCast(dlsym(UnsafeMutableRawPointer(bitPattern: -2), name)!, to: T.self) }
// Private, for this script only: it makes the app answer for its own WebKit helpers, so they can be told from others.
let disclaim = symbol("responsibility_spawnattrs_setdisclaim", Disclaim.self)
let responsible = symbol("responsibility_get_pid_responsible_for_pid", Responsible.self)
// Private too: AppKit takes a posted event's place in its window from here.
let setPlace = symbol("CGEventSetWindowLocation", (@convention(c) (CGEvent, CGPoint) -> Void).self)
var base = mach_timebase_info_data_t()
mach_timebase_info(&base)

func start(_ command: [String], log: String) -> pid_t {
    var attr: posix_spawnattr_t?, files: posix_spawn_file_actions_t?, pid: pid_t = 0
    posix_spawnattr_init(&attr)
    _ = disclaim(&attr, 1)
    posix_spawn_file_actions_init(&files)
    for fd: Int32 in [1, 2] { posix_spawn_file_actions_addopen(&files, fd, log, O_WRONLY | O_CREAT | O_APPEND, 0o644) }
    var args = command.map { strdup($0) } + [nil]
    guard posix_spawn(&pid, command[0], &files, &attr, &args, environ) == 0 else { fatalError("could not start \(command[0])") }
    return pid
}

func now() -> Double { Double(clock_gettime_nsec_np(CLOCK_UPTIME_RAW)) / 1e9 }

struct Use { var cpu = 0.0, memory = 0.0, peak = 0.0 }
func use(_ pid: pid_t) -> Use? {
    var info = rusage_info_v4()
    let ok = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
    }
    guard ok == 0 else { return nil }
    let ticks = Double(info.ri_user_time + info.ri_system_time)
    return Use(cpu: ticks * Double(base.numer) / Double(base.denom) / 1e9, memory: Double(info.ri_phys_footprint) / 1_048_576,
               peak: Double(info.ri_lifetime_max_phys_footprint) / 1_048_576)
}

func helpers(of pid: pid_t) -> [pid_t] {
    var pids = [pid_t](repeating: 0, count: 8192)
    let n = Int(proc_listallpids(&pids, Int32(pids.count * 4)))
    return pids.prefix(n).filter { $0 > 0 && $0 != pid && responsible($0) == pid }
}

func name(_ pid: pid_t) -> String {
    var b = [CChar](repeating: 0, count: 256)
    proc_name(pid, &b, 256)
    return String(cString: b)
}

let a = CommandLine.arguments, command = Array(a[(a.firstIndex(of: "--")! + 1)...])

/// The app's window on screen: its number and frame, y down.
func window(of pid: pid_t) -> (id: CGWindowID, frame: CGRect)? {
    let list = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as! [[String: Any]]
    guard let w = list.first(where: { $0["kCGWindowOwnerPID"] as? pid_t == pid && $0["kCGWindowLayer"] as? Int == 0 }) else { return nil }
    return (w["kCGWindowNumber"] as! CGWindowID, CGRect(dictionaryRepresentation: w["kCGWindowBounds"] as! CFDictionary)!)
}

func act(_ action: String, on pid: pid_t) {
    let name = action.prefix { $0 != ":" }, n = action.dropFirst(name.count + 1).split(separator: ",").map { Double($0)! }
    guard name != "none" else { return }
    if name == "hide" { NSRunningApplication(processIdentifier: pid)!.hide(); return }
    let (id, frame) = window(of: pid)!
    let at = { (x: Double, y: Double) in CGPoint(x: frame.minX + x, y: frame.maxY - 900 + y) }
    let post = { (e: CGEvent) in
        // The window the event is for; AppKit reads it from these.
        for field in [51, 91, 92] { e.setIntegerValueField(CGEventField(rawValue: UInt32(field))!, value: Int64(id)) }
        // So that the app's driver doesn't take it for the user's.
        e.setIntegerValueField(.eventSourceUserData, value: 74205)
        setPlace(e, CGPoint(x: e.location.x - frame.minX, y: e.location.y - frame.minY))
        e.postToPid(pid)
    }
    Thread.detachNewThread {
        let from = now()
        for i in 1... {
            if name != "roll" && i > Int(n[2]) {
                if name == "down-hide" { usleep(500_000); NSRunningApplication(processIdentifier: pid)!.hide() }
                return
            }
            let t = Double(i) / 120
            let e = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: name == "roll" && i / 240 % 2 == 0 ? 40 : -40, wheel2: 0, wheel3: 0)!
            e.location = at(n[0], n[1])
            post(e)
            let wait = from + t - now()
            if wait > 0 { usleep(UInt32(wait * 1e6)) }
        }
    }
}
if a[1] == "start" {
    var took: [Double] = []
    for _ in 0..<Int(a[2])! {
        let from = now(), pid = start(command, log: ProcessInfo.processInfo.environment["START_LOG"] ?? "/dev/null")
        while true {
            if window(of: pid) != nil { break }
            if now() - from > 20 { fatalError("no window in 20 s") }
            usleep(1000)
        }
        took.append((now() - from) * 1000)
        sleep(1)
        kill(pid, SIGTERM)
        waitpid(pid, nil, 0)
        sleep(1)
    }
    print("start to first window, ms:", took.map { String(format: "%.0f", $0) }.joined(separator: ", "))
    exit(0)
}

let pid = start(command, log: a[2]), seconds = Int(a[4])!
sleep(4)
act(a[5], on: pid)
usleep(UInt32(Double(a[3])! * 1e6))

func report(_ label: String, _ s: [(at: Double, use: Use)]) {
    let steps = zip(s, s.dropFirst()).map { ($1.use.cpu - $0.use.cpu) / ($1.at - $0.at) * 100 }
    let average = (s.last!.use.cpu - s[0].use.cpu) / (s.last!.at - s[0].at) * 100, memory = s.map(\.use.memory)
    print(String(format: "%@: CPU average %.2f%%, peak second %.2f%%; memory average %.1f MB, peak %.1f MB, highest since start %.1f MB",
                 label, average, steps.max()!, memory.reduce(0, +) / Double(memory.count), memory.max()!, s.last!.use.peak))
}

var app: [(at: Double, use: Use)] = [], web: [(at: Double, use: Use)] = []
var first: [pid_t: Double] = [:], last: [pid_t: Double] = [:], names = Set<String>()
for i in 0...seconds {
    if i > 0 { sleep(1) }
    guard let u = use(pid) else { fatalError("the app ended early") }
    app.append((now(), u))
    // Helpers come and go, so each one's CPU counts from when it was first seen.
    var sum = Use()
    for kid in helpers(of: pid) {
        guard let k = use(kid) else { continue }
        first[kid] = first[kid] ?? k.cpu
        last[kid] = k.cpu
        names.insert(name(kid))
        sum.memory += k.memory
        sum.peak += k.peak
    }
    sum.cpu = last.reduce(0) { $0 + $1.value - first[$1.key]! }
    web.append((now(), sum))
}
report("app", app)
if !names.isEmpty { report("\(first.count) helpers (" + names.sorted().joined(separator: ", ") + ")", web) }
let env = ProcessInfo.processInfo.environment
if let path = env["FOOTPRINT"] {
    let tool = Process()
    tool.executableURL = URL(fileURLWithPath: "/usr/bin/footprint")
    tool.arguments = ["-p", String(pid)]
    FileManager.default.createFile(atPath: path, contents: nil)
    tool.standardOutput = FileHandle(forWritingAtPath: path)
    try tool.run()
    tool.waitUntilExit()
}
if let path = env["SHOT"], let title = env["TITLE"] {
    // shot.swift, built beside this.
    let shot = try Process.run(URL(fileURLWithPath: a[0]).deletingLastPathComponent().appendingPathComponent("shot"), arguments: [String(pid), title, path])
    shot.waitUntilExit()
}
kill(pid, SIGTERM)
waitpid(pid, nil, 0)
