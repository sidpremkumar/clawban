import ClawbanLink
import Foundation
import GateCore

// The program beside the engine that lets the user's iPhones look at the boards: docs/ios-connection.md. The engine starts it and tells it
// what to do, and knows it by its signature.

/// Whoever starts it with a connection to the engine would speak there in its name: as `engine_begins_clean` in `engine/native/caller.c`.
func beginsClean() -> Bool {
    let size = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, nil, 0)
    guard size > 0 else { return false }
    var open = [proc_fdinfo](repeating: proc_fdinfo(), count: Int(size) / MemoryLayout<proc_fdinfo>.stride)
    let got = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, &open, size)
    guard got > 0 else { return false }
    for one in open.prefix(Int(got) / MemoryLayout<proc_fdinfo>.stride) where one.proc_fd > 2 { close(one.proc_fd) }
    for fd in Int32(0)..<3 {
        var to = sockaddr_un()
        var length = socklen_t(MemoryLayout<sockaddr_un>.size - 1)
        let went = withUnsafeMutablePointer(to: &to) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getpeername(fd, $0, &length) } }
        guard went == 0, to.sun_family == sa_family_t(AF_UNIX) else { continue }
        let path = withUnsafeBytes(of: &to.sun_path) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        if path.split(separator: "/").last == "engine.sock" { return false }
    }
    return true
}

func says(_ words: String) { FileHandle.standardError.write(Data("clawban-gate: \(words)\n".utf8)) }

guard beginsClean() else { says("started with a connection to the engine"); exit(1) }
signal(SIGPIPE, SIG_IGN)
guard let folder = ProcessInfo.processInfo.environment["CLAWBAN_HOME"], folder.hasPrefix("/") else { says("CLAWBAN_HOME isn't there"); exit(2) }

// It ends with its engine, however that ends.
let parent = getppid()
let watch = DispatchSource.makeProcessSource(identifier: parent, eventMask: .exit, queue: .global())
watch.setEventHandler { exit(0) }
watch.resume()
if getppid() != parent || parent == 1 { exit(0) }

do { try Gate(folder: folder).run() } catch { says("phones.json can't be read, so no iPhone gets in"); Thread.sleep(forTimeInterval: 3_600) }
