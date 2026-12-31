import Darwin
import Foundation

/// An IPv4 address and a port.
public struct Address: Hashable, Codable, CustomStringConvertible, Sendable {
    /// In the machine's own byte order.
    public let ip: UInt32
    public let port: UInt16

    public init(ip: UInt32, port: UInt16) { (self.ip, self.port) = (ip, port) }

    /// `1.2.3.4:4500`. No names: nothing here asks a name server but for STUN.
    public init?(_ text: String) {
        let parts = text.split(separator: ":")
        var raw = in_addr()
        guard parts.count == 2, let port = UInt16(parts[1]), port > 0, inet_pton(AF_INET, String(parts[0]), &raw) == 1 else { return nil }
        self.init(ip: UInt32(bigEndian: raw.s_addr), port: port)
    }

    public var description: String { "\(ip >> 24).\(ip >> 16 & 255).\(ip >> 8 & 255).\(ip & 255):\(port)" }
    /// Somewhere a datagram may be sent to because the other side says so: one machine, and not this one.
    var isOneMachine: Bool { ip >> 24 != 0 && ip >> 24 != 127 && ip >> 28 < 14 }
}

/// One UDP socket that talks to everybody: relays, STUN servers and the other side. With one socket the address that a STUN server
/// sees is the one the other side reaches. It isn't connected, so it follows the Mac or phone from one network to the next.
final class Socket {
    private let fd: Int32
    private let source: DispatchSourceRead
    let number: UInt16

    /// `heard` runs on `queue`, with all that came at once. `broke`: iOS took the socket away while the app slept.
    init?(_ wanted: UInt16 = 0, queue: DispatchQueue, heard: @escaping ([(Data, Address)]) -> Void, broke: @escaping () -> Void = {}) {
        let fd = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
        guard fd >= 0 else { return nil }
        var (size, one): (Int32, Int32) = (1 << 20, 1)
        setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &size, 4)
        setsockopt(fd, SOL_SOCKET, SO_SNDBUF, &size, 4)
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, 4)
        _ = fcntl(fd, F_SETFL, O_NONBLOCK)
        func binds(_ port: UInt16) -> Bool {
            Address(ip: 0, port: port).raw { bind(fd, $0, $1) } == 0
        }
        // Another program may have the one it had last time.
        guard binds(wanted) || binds(0) else { close(fd); return nil }
        var (mine, length) = (sockaddr_in(), socklen_t(MemoryLayout<sockaddr_in>.size))
        _ = withUnsafeMutablePointer(to: &mine) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(fd, $0, &length) } }
        (self.fd, number) = (fd, UInt16(bigEndian: mine.sin_port))
        source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        source.setEventHandler {
            var buffer = [UInt8](repeating: 0, count: 2048)
            var all: [(Data, Address)] = []
            while all.count < 64 {
                var (from, size) = (sockaddr_in(), socklen_t(MemoryLayout<sockaddr_in>.size))
                let count = withUnsafeMutablePointer(to: &from) {
                    $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { recvfrom(fd, &buffer, buffer.count, 0, $0, &size) }
                }
                if count < 0 {
                    // Refused is only that somebody we sent to isn't there.
                    if errno == ECONNREFUSED || errno == EINTR { continue }
                    if errno != EAGAIN && all.isEmpty { return broke() }
                    break
                }
                all.append((Data(buffer[0..<count]), Address(ip: UInt32(bigEndian: from.sin_addr.s_addr), port: UInt16(bigEndian: from.sin_port))))
            }
            if !all.isEmpty { heard(all) }
        }
        source.setCancelHandler { close(fd) }
        source.resume()
    }

    /// Whatever can't be sent is lost, as on the way.
    func send(_ data: Data, to: Address) {
        _ = data.withUnsafeBytes { bytes in to.raw { sendto(fd, bytes.baseAddress, bytes.count, 0, $0, $1) } }
    }

    deinit { source.cancel() }

    /// This machine's own addresses at home, without those of VPNs.
    static func home() -> [UInt32] {
        var (list, found): (UnsafeMutablePointer<ifaddrs>?, [UInt32]) = (nil, [])
        guard getifaddrs(&list) == 0 else { return [] }
        defer { freeifaddrs(list) }
        var next = list
        while let one = next?.pointee {
            next = one.ifa_next
            guard let address = one.ifa_addr, address.pointee.sa_family == UInt8(AF_INET), one.ifa_flags & UInt32(IFF_UP) != 0,
                String(cString: one.ifa_name).hasPrefix("en") else { continue }
            let ip = address.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { UInt32(bigEndian: $0.pointee.sin_addr.s_addr) }
            // 169.254: it has none yet.
            if ip >> 16 != 0xA9FE && !found.contains(ip) { found.append(ip) }
        }
        return Array(found.prefix(4))
    }

    /// Waits for a name server, so never on a link's queue.
    static func look(up name: String, port: UInt16) -> Address? {
        var hints = addrinfo(ai_flags: 0, ai_family: AF_INET, ai_socktype: SOCK_DGRAM, ai_protocol: IPPROTO_UDP, ai_addrlen: 0, ai_canonname: nil, ai_addr: nil, ai_next: nil)
        var info: UnsafeMutablePointer<addrinfo>?
        guard getaddrinfo(name, nil, &hints, &info) == 0, let first = info else { return nil }
        defer { freeaddrinfo(info) }
        return first.pointee.ai_addr.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { Address(ip: UInt32(bigEndian: $0.pointee.sin_addr.s_addr), port: port) }
    }
}

extension Address {
    fileprivate func raw<T>(_ body: (UnsafePointer<sockaddr>, socklen_t) -> T) -> T {
        var to = sockaddr_in()
        to.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        to.sin_family = sa_family_t(AF_INET)
        to.sin_port = port.bigEndian
        to.sin_addr.s_addr = ip.bigEndian
        return withUnsafePointer(to: &to) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { body($0, socklen_t(MemoryLayout<sockaddr_in>.size)) } }
    }
}
