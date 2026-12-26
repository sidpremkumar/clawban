// Runs one scene of one app and reads CPU and memory from outside it. measure.sh calls it:
//   usage check                 what is compiling now, one a line
//   usage may                   0: nobody is at the Mac and a window may open. 1: not now, and one line says why
//   usage locked                0: the screen is locked. 1: it isn't, or macOS doesn't say
//   usage touched PID           waits. 0: someone touched the Mac, or another reason not to run came up. 1: process PID ended before that
//   usage end PID               the same, and it ends PID and all that PID started, children first. Says "watching" once it runs
//   usage may|touched --locked  the other way round, for scripts/update/check.sh: only behind the locked screen
// 2 is a failure, or a call that isn't one of these.
//   usage run|try SHARED SAMPLES LOG SETTLE SECONDS ACTION SHOT -- BINARY ARGS..
// Prints one tab-separated line: start ms, CPU average and peak second (100 is one core), memory average and peak (MB),
// frames, the processes, what the window server used and what everything but the app used (% of one core), the user's other
// processes over 20%, the window's sizes, how many pictures as large as it the app holds, their MB, the frames before measuring, and why the run is spoiled ("-" when it isn't). With $MEASURE_MEMORY the load spoils no run, the
// Mac's memory does, and start and CPU stay empty. SAMPLES gets one line a second. The first touch ends the app at once, and the line says "thrown away";
// $MEASURE_FAKE is a test's file of facts, such as "idle 400 mic 1"; no window is waited for, and the run is spoiled.
// ACTION: none | hide | roll:X,Y (the wheel, 40 points 120 times a second, two seconds down and two up) | drag:X,Y,TOX (takes
// the card at X,Y and sweeps it up and down the column at TOX, 120 moves a second). X and Y count from the window's top left.
// The events go to the app's own window, never through the real pointer. It came from the board's trial, which is in git's history.
import AppKit
import CoreAudio
import CoreGraphics
import Foundation
import IOKit.pwr_mgt

typealias Disclaim = @convention(c) (UnsafeMutablePointer<posix_spawnattr_t?>, Int32) -> Int32
typealias Responsible = @convention(c) (pid_t) -> pid_t
func symbol<T>(_ name: String, _: T.Type) -> T { unsafeBitCast(dlsym(UnsafeMutableRawPointer(bitPattern: -2), name)!, to: T.self) }
// Private, for this script only: the app answers for its own helpers, WebKit's too, so they can be told from others.
let disclaim = symbol("responsibility_spawnattrs_setdisclaim", Disclaim.self)
let responsible = symbol("responsibility_get_pid_responsible_for_pid", Responsible.self)
// Private too: AppKit takes a posted event's place in its window from here.
let setPlace = symbol("CGEventSetWindowLocation", (@convention(c) (CGEvent, CGPoint) -> Void).self)
let connection = symbol("CGSMainConnectionID", (@convention(c) () -> Int32).self)
let spaces = symbol("CGSCopyManagedDisplaySpaces", (@convention(c) (Int32) -> Unmanaged<CFArray>).self)
var base = mach_timebase_info_data_t()
mach_timebase_info(&base)
let a = CommandLine.arguments
/// Whoever ends the run holds this for good: the first touch, a failure, or the result.
let gate = NSLock()
func fail(_ why: String) -> Never { gate.lock(); FileHandle.standardError.write(Data("usage: \(why)\n".utf8)); exit(2) }
func now() -> Double { Double(clock_gettime_nsec_np(CLOCK_UPTIME_RAW)) / 1e9 }
func pause(_ seconds: Double) { if seconds > 0 { usleep(UInt32(seconds * 1e6)) } }
func allPids() -> [pid_t] {
    var pids = [pid_t](repeating: 0, count: 16384)
    let n = Int(proc_listallpids(&pids, Int32(pids.count * 4)))
    return pids.prefix(n).filter { $0 > 0 }
}
func path(_ pid: pid_t) -> String {
    var b = [CChar](repeating: 0, count: 4096)
    return proc_pidpath(pid, &b, 4096) > 0 ? String(cString: b) : ""
}
/// What would spoil a measurement: compilers. facts.py knows of other measurements.
func busy() -> Set<String> {
    let builders: Set = ["rustc", "cargo", "cargo-clippy", "clippy-driver", "clang", "ld", "swift-frontend", "swiftc", "xcodebuild"]
    let names = allPids().filter { $0 != getpid() }.map(path).filter {
        builders.contains(($0 as NSString).lastPathComponent) || $0.contains("/.blood/toolchains/")
    }
    return Set(names.map { ($0 as NSString).lastPathComponent })
}
/// Seconds of CPU the whole Mac has used, all cores together.
func wholeMac() -> Double {
    var load = host_cpu_load_info(), count = mach_msg_type_number_t(MemoryLayout<host_cpu_load_info>.size / 4)
    _ = withUnsafeMutablePointer(to: &load) {
        $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { host_statistics(mach_host_self(), HOST_CPU_LOAD_INFO, $0, &count) }
    }
    return Double(load.cpu_ticks.0 + load.cpu_ticks.1 + load.cpu_ticks.3) / Double(sysconf(_SC_CLK_TCK))
}
func everyone() -> [pid_t: Double] {
    Dictionary(uniqueKeysWithValues: Set(allPids()).compactMap { pid in use(pid).map { (pid, $0.cpu) } })
}
/// The window server's CPU seconds and when they were read. It is another user's process, so only ps may ask.
func windowServer() -> (cpu: Double, at: Double) {
    let ps = Process(), pipe = Pipe()
    ps.executableURL = URL(fileURLWithPath: "/bin/ps")
    ps.arguments = ["-Axo", "time=,comm="]
    ps.standardOutput = pipe
    guard (try? ps.run()) != nil else { fail("ps doesn't run") }
    let said = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    ps.waitUntilExit()
    guard let line = said.split(separator: "\n").first(where: { $0.hasSuffix("/WindowServer") }),
          let time = line.split(separator: " ").first else { fail("ps names no window server") }
    return (time.split(separator: ":").reduce(0) { $0 * 60 + (Double($1) ?? 0) }, now())
}
if a.count > 1, a[1] == "check" {
    busy().sorted().forEach { print($0) }
    exit(0)
}

/// A test's word for a fact, instead of the Mac's.
func faked(_ fact: String) -> String? {
    guard let file = ProcessInfo.processInfo.environment["MEASURE_FAKE"] else { return nil }
    let said = ((try? String(contentsOfFile: file, encoding: .utf8)) ?? "").split(whereSeparator: \.isWhitespace).map(String.init)
    return said.firstIndex(of: fact).map { said[$0 + 1] } ?? "0"
}
func isSo(_ fact: String, _ real: @autoclosure () -> Bool) -> Bool { faked(fact).map { $0 == "1" } ?? real() }
/// Seconds since a hand touched the Mac: the least over the hardware's counts of every kind of key, mouse and trackpad event. Not its
/// count of "any": that one also starts over when a process first sends an event to another, as act() does.
func untouched() -> Double {
    faked("idle").map { Double($0)! } ?? (1..<32).map { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: CGEventType(rawValue: $0)!) }.min()!
}
/// An app is in full screen, on any screen: macOS gives it a space of its own, of kind 4. A window that is only as large isn't.
func filled() -> Bool {
    let screens = spaces(connection()).takeRetainedValue() as? [[String: Any]] ?? []
    return screens.isEmpty || screens.contains { ($0["Current Space"] as? [String: Any])?["type"] as? Int != 0 }
}
/// Some app listens to a microphone. Yes when it can't be told.
func listening() -> Bool {
    func ask(_ of: AudioObjectID, _ what: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope) -> [UInt32]? {
        var at = AudioObjectPropertyAddress(mSelector: what, mScope: scope, mElement: kAudioObjectPropertyElementMain), size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(of, &at, 0, nil, &size) == noErr else { return nil }
        var said = [UInt32](repeating: 0, count: Int(size) / 4)
        return size == 0 || AudioObjectGetPropertyData(of, &at, 0, nil, &size, &said) == noErr ? said : nil
    }
    let global = kAudioObjectPropertyScopeGlobal
    guard let all = ask(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDevices, global) else { return true }
    return all.contains { ask($0, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput)?.isEmpty == false
        && ask($0, kAudioDevicePropertyDeviceIsRunningSomewhere, global) != [0] }
}
/// Who keeps the display awake, as a film does. Not the tools that do only that.
func playing() -> String? {
    var all: Unmanaged<CFDictionary>?
    guard IOPMCopyAssertionsByProcess(&all) == kIOReturnSuccess else { return "something unknown" }
    let held = (all?.takeRetainedValue() as? [NSNumber: [[String: Any]]] ?? [:]).values.joined()
    return held.first { ["PreventUserIdleDisplaySleep", "NoDisplaySleepAssertion"].contains($0["AssertType"] as? String)
        && !["caffeinate", "powerd", "Caffeine"].contains($0["Process Name"] as? String) }.map { $0["Process Name"] as? String ?? "something unknown" }
}
/// Why no window may open now.
func mayNot() -> String? {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    if isSo("locked", session?["CGSSessionScreenIsLocked"] as? Bool == true || session?["kCGSSessionOnConsoleKey"] as? Bool != true) { return "the screen is locked, or another user's" }
    if isSo("asleep", CGDisplayIsAsleep(CGMainDisplayID()) != 0) { return "the display sleeps" }
    if untouched() < 300 { return "someone used this Mac \(Int(untouched())) s ago, not 5 minutes" }
    if isSo("filled", filled()) { return "an app is in full screen" }
    if isSo("mic", listening()) { return "a microphone is in use" }
    if let who = faked("playing").map({ $0 == "0" ? nil : $0 }) ?? playing() { return "\(who) keeps the display awake" }
    return nil
}
/// Why nothing may go on that is only for behind the locked screen. It has to be this user's own, for five minutes, by macOS's word. What can't be
/// told counts as unlocked.
func unlocked() -> String? {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    let mine = faked("locked").map { $0 == "?" ? nil : $0 == "1" } ?? (session?["kCGSSessionOnConsoleKey"] as? Bool == true ? session?["CGSSessionScreenIsLocked"] as? Bool ?? false : nil)
    guard let mine else { return "nobody can tell whether the screen is locked" }
    if !mine { return "the screen isn't locked" }
    guard let since = faked("since").map({ $0 == "?" ? nil : Double($0) }) ?? (session?["CGSSessionScreenLockedTime"] as? Double).map({ Date().timeIntervalSince1970 - $0 })
    else { return "nobody can tell since when the screen is locked" }
    return since < 300 ? "the screen has been locked for \(Int(since)) s, not 5 minutes" : nil
}
func mayNotLocked() -> String? {
    if let why = unlocked() { return why }
    if isSo("mic", listening()) { return "a microphone is in use" }
    if let who = faked("playing").map({ $0 == "0" ? nil : $0 }) ?? playing() { return "\(who) keeps the display awake" }
    return nil
}
/// Waits for a reason to stop, or for the end of `pid`: a touch or the unlocking is seen at once, the rest within a second.
func waitToStop(_ pid: pid_t = getpid(), locked: Bool = false) -> String? {
    for i in 0... {
        if let why = locked ? (i % 50 == 0 ? mayNotLocked() : unlocked()) : i % 50 == 0 || untouched() < 300 ? mayNot() : nil { return why }
        if kill(pid, 0) != 0 { return nil }
        pause(0.02)
    }
    return nil
}
if a.count == 2, a[1] == "locked" { exit(isSo("locked", (CGSessionCopyCurrentDictionary() as? [String: Any])?["CGSSessionScreenIsLocked"] as? Bool == true) ? 0 : 1) }
let behind = a.count > 2 && a[2] == "--locked"
if a.count == 2 || (a.count == 3 && behind), a[1] == "may" {
    let why = behind ? mayNotLocked() : mayNot()
    if let why { print(why) }
    exit(why == nil ? 0 : 1)
}
if a.count == 4, a[1] == "touched", behind, let pid = pid_t(a[3]), pid > 1 {
    let why = waitToStop(pid, locked: true)
    print(why ?? "process \(pid) ended")
    exit(why == nil ? 1 : 0)
}
if a.count == 3, a[1] == "touched" || a[1] == "end", let pid = pid_t(a[2]), pid > 1 {
    if a[1] == "end" { FileHandle.standardOutput.write(Data("watching\n".utf8)) }
    let why = waitToStop(pid)
    if why != nil, a[1] == "end" { (below(pid) + [pid]).forEach { kill($0, SIGKILL) } }
    print(why ?? "process \(pid) ended")
    exit(why == nil ? 1 : 0)
}
guard a.count > 9, a[1] == "run" || a[1] == "try", let dashes = a.firstIndex(of: "--") else { fail("see the top of usage.swift") }
let settle = Double(a[5])!, seconds = Int(a[6])!, action = a[7], command = Array(a[(dashes + 1)...])
// So that no real window ever gets past the rule on a test's word.
if faked("idle") != nil, FileManager.default.contents(atPath: command[0])?.starts(with: Data("#!".utf8)) != true { fail("made-up facts are for a test's script, not for an app") }

struct Shared { var frames: UInt64 = 0, active: UInt64 = 0, covered: UInt64 = 0, changes: UInt64 = 0 }
FileManager.default.createFile(atPath: a[2], contents: Data(count: 4096))
let file = open(a[2], O_RDWR)
let shared = mmap(nil, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, file, 0)!.assumingMemoryBound(to: Shared.self)

func start() -> pid_t {
    var attr: posix_spawnattr_t?, files: posix_spawn_file_actions_t?, pid: pid_t = 0
    posix_spawnattr_init(&attr)
    _ = disclaim(&attr, 1)
    posix_spawn_file_actions_init(&files)
    for fd: Int32 in [1, 2] { posix_spawn_file_actions_addopen(&files, fd, a[4], O_WRONLY | O_CREAT | O_APPEND, 0o644) }
    var args = command.map { strdup($0) } + [nil]
    // Only here, so that nothing else this starts gets it.
    setenv("DYLD_INSERT_LIBRARIES", getenv("MEASURE_PROBE"), 1)
    defer { unsetenv("DYLD_INSERT_LIBRARIES") }
    gate.lock()
    let ok = posix_spawn(&pid, command[0], &files, &attr, &args, environ) == 0
    gate.unlock()
    guard ok else { fail("could not start \(command[0])") }
    return pid
}

struct Use { var cpu = 0.0, memory = 0.0 }
func use(_ pid: pid_t) -> Use? {
    var info = rusage_info_v4()
    let ok = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
    }
    guard ok == 0 else { return nil }
    let ticks = Double(info.ri_user_time + info.ri_system_time)
    return Use(cpu: ticks * Double(base.numer) / Double(base.denom) / 1e9, memory: Double(info.ri_phys_footprint) / 1_048_576)
}

func window(of pid: pid_t, _ which: CGWindowListOption = .optionOnScreenOnly) -> (id: CGWindowID, frame: CGRect)? {
    if faked("window") != nil { return (0, .zero) }
    let list = CGWindowListCopyWindowInfo(which, kCGNullWindowID) as! [[String: Any]]
    for w in list where w["kCGWindowOwnerPID"] as? pid_t == pid {
        let frame = CGRect(dictionaryRepresentation: w["kCGWindowBounds"] as! CFDictionary)!
        if frame.width > 600 { return (w["kCGWindowNumber"] as! CGWindowID, frame) }
    }
    return nil
}

/// Everything `pid` started, children before parents.
func below(_ pid: pid_t) -> [pid_t] {
    var children = [pid_t](repeating: 0, count: 256)
    _ = proc_listchildpids(pid, &children, 1024)
    return children.filter { $0 > 1 }.flatMap { below($0) + [$0] }
}
/// Ends what the app started, then the app. By pid, and never after its pid was given back.
func end(_ pid: pid_t) {
    for each in below(pid) + [pid] { kill(each, SIGTERM) }
    for _ in 0..<30 { if waitpid(pid, nil, WNOHANG) != 0 { return }; pause(0.1) }
    kill(pid, SIGKILL)
}

/// The Mac's memory pressure (1 is normal), the swap in use, and the pages swapped in and out since it started.
func swapping() -> [UInt64] {
    if let pages = faked("swapped") { return [1, 0, UInt64(pages)!, 0] }
    var level: Int32 = 0, swap = xsw_usage(), pages = vm_statistics64(), one = 4, all = MemoryLayout<xsw_usage>.size
    var count = mach_msg_type_number_t(MemoryLayout<vm_statistics64>.size / 4)
    sysctlbyname("kern.memorystatus_vm_pressure_level", &level, &one, nil, 0)
    sysctlbyname("vm.swapusage", &swap, &all, nil, 0)
    _ = withUnsafeMutablePointer(to: &pages) {
        $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { host_statistics64(mach_host_self(), HOST_VM_INFO64, $0, &count) }
    }
    return [UInt64(level), swap.xsu_used, pages.swapins, pages.swapouts]
}

/// How many pictures of the window's own size in pixels, such as a Metal layer's drawables, are in the memory of `pid`, and their MB.
/// macOS's `footprint` counts them; its whole answer goes beside the samples.
func pictures(of pid: pid_t) -> (count: Int, size: Double) {
    let tool = Process(), pipe = Pipe(), scale = NSScreen.main?.backingScaleFactor ?? 2
    tool.executableURL = URL(fileURLWithPath: "/usr/bin/footprint")
    (tool.arguments, tool.standardOutput) = (["-v", "-p", String(pid)], pipe)
    gate.lock()
    guard (try? tool.run()) != nil else { fail("footprint doesn't run") }
    gate.unlock()
    let said = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    try? said.write(toFile: a[3] + ".footprint", atomically: true, encoding: .utf8)
    let large = faked("picture") ?? window(of: pid, .optionAll).map { "\(Int($0.frame.width * scale))x\(Int($0.frame.height * scale))" } ?? "none"
    // FROM - TO [object] resident dirty clean reclaimable IOSurface SID: ID WxH .., in pages of 16 KB
    var held: [Double] = []
    for line in said.split(separator: "\n") {
        let f = line.split(separator: " ")
        if f.count > 11, f[8] == "IOSurface", f[11] == large, let pages = Double(f[5]), pages > 0 { held.append(pages / 64) }
    }
    return (held.count, held.reduce(0, +))
}

func act(on pid: pid_t) {
    let name = action.prefix { $0 != ":" }, n = action.dropFirst(name.count + 1).split(separator: ",").map { Double($0) ?? 0 }
    if name == "none" { return }
    if name == "hide" { NSRunningApplication(processIdentifier: pid)?.hide(); return }
    guard let (id, frame) = window(of: pid) else { end(pid); fail("the window went away") }
    let post = { (e: CGEvent, x: Double, y: Double) in
        e.location = CGPoint(x: frame.minX + x, y: frame.minY + y)
        // The window the event is for; AppKit reads it from these.
        for field in [51, 91, 92] { e.setIntegerValueField(CGEventField(rawValue: UInt32(field))!, value: Int64(id)) }
        setPlace(e, CGPoint(x: x, y: y))
        e.postToPid(pid)
    }
    let mouse = { (kind: CGEventType, x: Double, y: Double) in
        let e = CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: .zero, mouseButton: .left)!
        e.setIntegerValueField(.mouseEventClickState, value: kind == .mouseMoved ? 0 : 1)
        post(e, x, y)
    }
    Thread.detachNewThread {
        mouse(.mouseMoved, n[0], n[1])
        pause(0.1)
        if name == "drag" { mouse(.leftMouseDown, n[0], n[1]); pause(0.1) }
        let from = now()
        for i in 1... {
            let t = Double(i) / 120
            if name == "drag" {
                // The older app's trial had the same sweep: across to the column, then up and down it, over both scrolling edges.
                mouse(.leftMouseDragged, n[2] - (n[2] - n[0]) * exp(-t * 8) + 60 * sin(t * 5), 510 - 369 * cos(t * 1.5))
            } else {
                let down = i / 240 % 2 == (n.count > 2 ? 1 : 0)
                post(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: down ? -40 : 40, wheel2: 0, wheel3: 0)!, n[0], n[1])
            }
            pause(from + t - now())
        }
    }
}

let memoryOnly = ProcessInfo.processInfo.environment["MEASURE_MEMORY"] != nil
func compiling() -> [String] { memoryOnly ? [] : busy().map { "\($0) ran" } }
var spoiled = Set(compiling()), sizes = Set<String>(), busy20: [String] = []
Thread.detachNewThread {
    _ = waitToStop()
    gate.lock()
    // The app, and whoever takes its picture.
    below(getpid()).forEach { kill($0, SIGKILL) }
    print("0\t0\t0\t0\t0\t0\t-\t0\t0\t-\t-\t-\t-\t-\tthrown away")
    exit(0)
}
let began = now(), pid = start()
while window(of: pid) == nil {
    if now() - began > 20 { end(pid); fail("no window in 20 s; see \(a[4])") }
    usleep(1000)
}
let took = (now() - began) * 1000
pause(1)
act(on: pid)
// A build in these seconds spoils the run too: it may end just before the first sample.
for _ in 0..<Int(settle - 1) { spoiled.formUnion(compiling()); pause(1) }

var names = Set<String>(), first: [pid_t: Double] = [:], last: [pid_t: Double] = [:]
var samples: [(at: Double, cpu: Double, memory: Double, frames: UInt64)] = []
let serverBefore = windowServer(), cpuBefore = everyone(), before = shared.pointee, macBefore = wholeMac(), swapBefore = swapping(), from = now()
for i in 0...seconds {
    pause(from + Double(i) - now())
    guard use(pid) != nil else { fail("the app ended early; see \(a[4])") }
    // The app and everything it answers for. Helpers come and go, so each one's CPU counts from when it was first seen.
    var memory = 0.0
    for each in allPids() where each == pid || responsible(each) == pid {
        guard let u = use(each) else { continue }
        first[each] = first[each] ?? u.cpu
        last[each] = u.cpu
        names.insert((path(each) as NSString).lastPathComponent)
        memory += u.memory
    }
    samples.append((now(), last.reduce(0) { $0 + $1.value - first[$1.key]! }, memory, shared.pointee.frames))
    spoiled.formUnion(compiling())
    if let frame = window(of: pid, .optionAll)?.frame { sizes.insert("\(Int(frame.width))x\(Int(frame.height))") }
    if memoryOnly, swapping() != swapBefore || swapBefore[0] != 1 { spoiled.insert("memory pressure or swap") }
}
let after = shared.pointee
let others = max(0, (wholeMac() - macBefore - samples.last!.cpu) / max(now() - from, 0.001) * 100)
let serverAfter = windowServer()
let server = (serverAfter.cpu - serverBefore.cpu) / (serverAfter.at - serverBefore.at) * 100
if sizes.count != 1 { spoiled.insert("the window changed its size") }
if seconds > 0 && others > 200 && !memoryOnly { spoiled.insert("a busy Mac") }
if seconds > 0 {
    for (each, cpu) in everyone() where last[each] == nil && each != getpid() {
        let load = (cpu - (cpuBefore[each] ?? 0)) / (now() - from) * 100
        if load > 20 { busy20.append(String(format: "%@ %.0f%%", (path(each) as NSString).lastPathComponent, load)) }
        if load > 80 && !memoryOnly { spoiled.insert(String(format: "%@ used %.0f%%", (path(each) as NSString).lastPathComponent, load)) }
    }
}
if after.changes != before.changes { spoiled.insert("focus or cover changed") }
if after.covered != 0 && action != "hide" { spoiled.insert("covered") }
if after.active != (ProcessInfo.processInfo.environment["MEASURE_FOCUS"] == nil ? 0 : 1) && action != "hide" { spoiled.insert("wrong focus") }
if a[1] == "try" { spoiled.insert("a try") }
if faked("") != nil { spoiled.insert("faked") }
let held = pictures(of: pid)
if a[8] != "-" {
    // ../drive/eyes.swift, built beside this.
    gate.lock()
    let shot = try Process.run(URL(fileURLWithPath: a[0]).deletingLastPathComponent().appendingPathComponent("eyes"), arguments: ["shot", String(pid), "-", a[8]])
    gate.unlock()
    shot.waitUntilExit()
}
end(pid)

let steps = zip(samples, samples.dropFirst()).map { (($1.cpu - $0.cpu) / ($1.at - $0.at) * 100, $1.memory, $1.frames - $0.frames) }
try steps.map { String(format: "%.3f\t%.1f\t%d", memoryOnly ? .nan : $0.0, $0.1, $0.2) }.joined(separator: "\n").write(toFile: a[3], atomically: true, encoding: .utf8)
let s = samples.first!, e = samples.last!, memory = samples.map(\.memory), span = max(e.at - s.at, 0.001)
gate.lock()
print((memoryOnly ? "\t\t" : String(format: "%.0f\t%.3f\t%.3f", took, (e.cpu - s.cpu) / span * 100, steps.map(\.0).max() ?? 0))
      + String(format: "\t%.1f\t%.1f\t%d", memory.reduce(0, +) / Double(memory.count), memory.max()!, e.frames - s.frames),
      names.sorted().joined(separator: "+"), (memoryOnly ? "" : String(format: "%.2f", server)) + String(format: "\t%.0f\t", others) + (busy20.isEmpty ? "none" : busy20.sorted().joined(separator: " + ")),
      sizes.sorted().joined(separator: ", "), String(format: "%d\t%.1f\t%d", held.count, held.size, before.frames), spoiled.isEmpty ? "-" : spoiled.sorted().joined(separator: ", "), separator: "\t")
