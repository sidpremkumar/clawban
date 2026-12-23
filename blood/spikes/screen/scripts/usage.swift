// A process's CPU time so far in ms and its memory footprint in MB, as Activity Monitor counts it: usage PID
import Foundation

guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]) else { fatalError("usage: usage PID") }
var info = rusage_info_v4()
let ok = withUnsafeMutablePointer(to: &info) {
    $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
}
guard ok == 0 else { fatalError("no process \(pid)") }
var base = mach_timebase_info_data_t()
mach_timebase_info(&base)
let ms = Double(info.ri_user_time + info.ri_system_time) * Double(base.numer) / Double(base.denom) / 1e6
print(String(format: "%.1f %.1f %llu", ms, Double(info.ri_phys_footprint) / 1_048_576, info.ri_pkg_idle_wkups + info.ri_interrupt_wkups))
