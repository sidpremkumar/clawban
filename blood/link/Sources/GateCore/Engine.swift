import Foundation

/// The engine beside this program, over `engine.sock`: one connection for each call and one line of JSON each way, as `engine/beside.blood`
/// has it. The engine knows this program by its signature.
public struct Engine: Sendable {
    let path: String
    public static let most = 32_000_000
    public init(folder: String) { path = folder + "/engine.sock" }

    public enum Failed: Error { case gone }

    /// The engine's own line, without its end. `call` is a whole line as well: `{"v":1,"call":…}`.
    public func answer(to call: Data, within seconds: Double) throws -> Data {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw Failed.gone }
        defer { close(fd) }
        var on: Int32 = 1
        _ = fcntl(fd, F_SETFD, FD_CLOEXEC)
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, 4)
        var to = sockaddr_un()
        to.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        guard bytes.count < MemoryLayout.size(ofValue: to.sun_path) else { throw Failed.gone }
        withUnsafeMutableBytes(of: &to.sun_path) { $0.copyBytes(from: bytes) }
        let went = withUnsafePointer(to: &to) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) } }
        // Another user's program gets no word from here.
        var (user, group): (uid_t, gid_t) = (0, 0)
        guard went == 0, getpeereid(fd, &user, &group) == 0, user == getuid() else { throw Failed.gone }
        let end = Date().addingTimeInterval(seconds)
        // It speaks first, and says which build it is. The phone's app is another one anyway.
        _ = try line(fd, end)
        try say(fd, Data(#"{"v":1,"call":{"Hello":{"build":"gate"}}}"#.utf8), end)
        _ = try line(fd, end)
        try say(fd, call, end)
        return try line(fd, end)
    }

    private func waits(_ fd: Int32, _ what: Int16, _ end: Date) throws {
        var one = pollfd(fd: fd, events: what, revents: 0)
        let left = end.timeIntervalSinceNow * 1000
        guard left > 0, poll(&one, 1, Int32(min(left, 1_000_000)) + 1) > 0 else { throw Failed.gone }
    }

    private func say(_ fd: Int32, _ line: Data, _ end: Date) throws {
        let all = line + Data([10])
        var sent = 0
        while sent < all.count {
            try waits(fd, Int16(POLLOUT), end)
            let n = all.withUnsafeBytes { send(fd, $0.baseAddress! + sent, min(all.count - sent, 65_536), MSG_DONTWAIT) }
            if n > 0 { sent += n } else if errno != EAGAIN && errno != EINTR { throw Failed.gone }
        }
    }

    private func line(_ fd: Int32, _ end: Date) throws -> Data {
        var all = Data(), part = [UInt8](repeating: 0, count: 262_144)
        while true {
            try waits(fd, Int16(POLLIN), end)
            let n = recv(fd, &part, part.count, MSG_DONTWAIT)
            if n > 0 {
                all.append(contentsOf: part[0..<n])
                if all.last == 10 { return all.dropLast() }
                if all.count > Self.most { throw Failed.gone }
            } else if n == 0 || (errno != EAGAIN && errno != EINTR) { throw Failed.gone }
        }
    }
}
