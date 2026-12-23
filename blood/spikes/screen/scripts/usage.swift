// A process's CPU and memory, read once a second from outside: usage PID [SECONDS, 60]
// CPU is of one core. Memory is the physical footprint, the number `footprint -p PID` and Activity Monitor give.
import Foundation

func fail(_ words: String) -> Never { FileHandle.standardError.write(Data((words + "\n").utf8)); exit(1) }
let args = CommandLine.arguments
guard args.count >= 2, let pid = Int32(args[1]) else { fail("usage: usage PID [SECONDS]") }
let seconds = args.count > 2 ? Int(args[2]) ?? 60 : 60
var base = mach_timebase_info_data_t()
mach_timebase_info(&base)

func read() -> (at: Double, cpu: Double, mb: Double, wakes: UInt64) {
    var info = rusage_info_v4()
    let ok = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
    }
    guard ok == 0 else { fail("process \(pid) is gone") }
    let cpu = Double(info.ri_user_time + info.ri_system_time) * Double(base.numer) / Double(base.denom) / 1e9
    return (ProcessInfo.processInfo.systemUptime, cpu, Double(info.ri_phys_footprint) / 1_048_576, info.ri_pkg_idle_wkups + info.ri_interrupt_wkups)
}

let first = read()
var last = first, peak = 0.0, memory = [first.mb], told = false
for i in 1...seconds {
    Thread.sleep(forTimeInterval: first.at + Double(i) - ProcessInfo.processInfo.systemUptime)
    let now = read()
    peak = max(peak, (now.cpu - last.cpu) / (now.at - last.at) * 100)
    memory.append(now.mb)
    last = now
    // Says what the memory is, the first time there is far more of it than this app ever needed.
    if now.mb > 120 && !told {
        told = true
        print(String(format: "%.1f MB at second %d:", now.mb, i))
        let tool = Process()
        tool.executableURL = URL(fileURLWithPath: "/usr/bin/footprint")
        tool.arguments = ["-p", String(pid)]
        try? tool.run()
        tool.waitUntilExit()
    }
}
let took = last.at - first.at
print(String(format: "%.0f s: CPU average %.2f%%, busiest second %.2f%%; memory average %.1f MB, peak %.1f MB; %.1f wakeups a second",
    took, (last.cpu - first.cpu) / took * 100, peak, memory.reduce(0, +) / Double(memory.count), memory.max()!, Double(last.wakes - first.wakes) / took))
