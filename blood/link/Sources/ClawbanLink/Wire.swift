import CryptoKit
import Foundation
import Network

/// Seconds, also those the machine slept through.
func seconds() -> Double { Double(clock_gettime_nsec_np(CLOCK_MONOTONIC)) / 1e9 }

/// Which messages go first. Each lane keeps its own order.
public enum Lane: Int, Sendable { case small = 1, large = 2 }

/// A server that says from which address one's datagrams come.
public struct Stun: Sendable {
    public let name: String, port: UInt16
    public init(_ name: String, _ port: UInt16) { (self.name, self.port) = (name, port) }
    public static let usual = [Stun("stun.cloudflare.com", 3478), Stun("stun.l.google.com", 19302)]
}

/// The first thing each side says, inside the handshake. `secret` only while pairing.
struct Hello: Codable {
    var v = 1
    var name = ""
    var secret: Data?

    var data: Data { (try? JSONEncoder().encode(self)) ?? Data() }
    init(name: String, secret: Data? = nil) { (self.name, self.secret) = (name, secret) }
    init?(_ data: Data) {
        guard let it = try? JSONDecoder().decode(Hello.self, from: data) else { return nil }
        self = it
        name = String(name.prefix(100))
    }
}

/// What the two links tell each other, on a lane of their own.
struct Control: Codable {
    /// Where the Mac may be reached without a relay.
    var here: [Address]?
    /// `here` has the public address too, or there is none to be found.
    var isAll: Bool?
    /// The phone's public addresses. The Mac sends to them, so that its own router lets the phone's datagrams in.
    var punch: [Address]?
    /// The phone wants to hear `here` again.
    var look: Bool?
    var removed: Bool?
}

/// What both ends have in common: a socket, the relays, and the session with the other side once there is one. All on `queue`.
class Wire {
    /// A relay's own datagrams, which it never forwards.
    private static let relayMark: UInt8 = 0x52
    static let helloA: UInt8 = 0x48, helloB: UInt8 = 0x42
    /// Opens the way through a router and says nothing.
    static let punch = Data([0x70, 0x00])
    /// Sealed ones besides those of `Lanes`. `probe` asks whether a path works, and `here` says that the phone uses it from now on.
    static let probe: UInt8 = 0x03, pong: UInt8 = 0x04, here: UInt8 = 0x05

    struct Relay {
        var ackedAt: Double?, askedAt = -100.0
        /// What the relay says about the Mac, and how long it took to say so.
        var hasMac: Bool?, trip: Double?, lookedAt = 0.0
    }

    let queue: DispatchQueue
    let stuns: [Stun]
    private(set) var port: Socket!
    private let role: UInt8
    let token: Data
    var relays: [Address: Relay]
    var session: SecureSession?
    var stream = Lanes()
    /// Where this side sends to.
    var peer: Address?
    var heardAt = 0.0
    private var asked: [Data: ([Address]) -> Void] = [:]
    private var ticker: DispatchSourceTimer?
    private var isAwake = false
    private var monitor: NWPathMonitor?
    private(set) var isOver = false

    /// Nil when this machine has no socket left to give.
    init?(name: String, role: UInt8, token: Data, relays: [Address], stuns: [Stun], port wanted: UInt16) {
        queue = DispatchQueue(label: "clawban.link.\(name)", qos: .userInitiated)
        (self.role, self.token, self.stuns) = (role, token, stuns)
        queue.setSpecific(key: Self.isMine, value: ObjectIdentifier(queue))
        self.relays = Dictionary(relays.map { ($0, Relay()) }, uniquingKeysWith: { a, _ in a })
        guard opens(wanted) else { return nil }
    }

    private func opens(_ wanted: UInt16) -> Bool {
        port = Socket(wanted, queue: queue, heard: { [weak self] in self?.heard($0) }, broke: { [weak self] in
            guard let self, !isOver else { return }
            reopens(port.number)
        })
        return port != nil
    }

    /// iOS took the socket away, or a test plays another network.
    func reopens(_ wanted: UInt16) { if opens(wanted) { moved() } }

    private static let isMine = DispatchSpecificKey<ObjectIdentifier>()
    /// Also from `queue` itself, as whoever hears a message may answer it at once.
    func waits<T>(_ body: () -> T) -> T { DispatchQueue.getSpecific(key: Self.isMine) == ObjectIdentifier(queue) ? body() : queue.sync(execute: body) }

    func begins(every: Double) {
        queue.async { [self] in
            let timer = DispatchSource.makeTimerSource(queue: queue)
            timer.schedule(deadline: .now(), repeating: every, leeway: .milliseconds(20))
            timer.setEventHandler { [weak self] in
                guard let self, !isOver else { return }
                keepsRelays()
                tick(seconds())
                pump()
            }
            timer.resume()
            ticker = timer
            let monitor = NWPathMonitor()
            var isFirst = true
            monitor.pathUpdateHandler = { [weak self] _ in
                if !isFirst { self?.moved() }
                isFirst = false
            }
            monitor.start(queue: queue)
            self.monitor = monitor
        }
    }

    /// On `queue`.
    func ends() {
        isOver = true
        ticker?.cancel()
        monitor?.cancel()
        session = nil
    }

    // MARK: For the two ends

    func tick(_ now: Double) {}
    /// A handshake's datagram.
    func shakes(_ data: Data, from: Address) {}
    /// A sealed one that this session doesn't open.
    func strange(_ data: Data, from: Address) {}
    func opened(_ kind: UInt8, _ data: Data, from: Address, isNewest: Bool) {}
    func got(_ lane: Lane, _ message: Data) {}
    func told(_ control: Control) {}
    func broke() {}
    /// The machine is in another network, or woke up.
    func moved() {
        for relay in relays.keys { registers(relay) }
    }

    // MARK: Relays

    func registers(_ relay: Address, cookie: Data = Data()) {
        relays[relay]?.askedAt = seconds()
        port.send(Data([Self.relayMark, role]) + token + cookie, to: relay)
    }

    private func keepsRelays() {
        let now = seconds()
        for (address, relay) in relays {
            let isWell = relay.ackedAt.map { now - $0 < 25 } ?? false
            if now - relay.askedAt >= (isWell ? 10 : 1.5) { registers(address) }
        }
    }

    func looksForMac() {
        for relay in relays.keys {
            relays[relay]?.lookedAt = seconds()
            port.send(Data([Self.relayMark, 0x50]) + token, to: relay)
        }
    }

    private func relaySays(_ data: Data, from: Address) {
        if data.count == 2, data[1] == 0xFF { relays[from]?.ackedAt = seconds(); acked(from) }
        if data.count == 18, data[1] == 0xC7 { registers(from, cookie: Data(data[2...])) }
        if data.count == 19, data[1] == 0x50, Data(data[2..<18]) == token {
            relays[from]?.hasMac = data[18] == 1
            if let at = relays[from]?.lookedAt { relays[from]?.trip = seconds() - at }
        }
    }
    func acked(_ relay: Address) {}

    // MARK: Datagrams

    private func heard(_ all: [(Data, Address)]) {
        for (data, from) in all where !isOver {
            switch data.first {
            case Self.relayMark: if relays[from] != nil { relaySays(data, from: from) }
            case 0x01:
                guard data.count >= 20, let answer = asked.removeValue(forKey: Data(data[8..<20])) else { break }
                let seen = STUNMessage.parseMappedAddress(data, transactionID: Data(data[8..<20]))
                answer(seen.flatMap { Address("\($0.host):\($0.port)") }.map { [$0] } ?? [])
            case Self.helloA, Self.helloB: shakes(data, from: from)
            case SecureSession.header: opens(data, from: from)
            default: break
            }
        }
        if !isOver { pump() }
    }

    func opens(_ data: Data, from: Address) {
        guard let plain = session?.open(data), let kind = plain.first else { return strange(data, from: from) }
        heardAt = seconds()
        let isNewest = session.map { $0.lastOpened + 1 == $0.highestReceived } ?? false
        opened(kind, plain, from: from, isNewest: isNewest)
        switch kind {
        case Self.probe, Self.here:
            if plain.count == 9 { seals(Data([Self.pong]) + plain.dropFirst(), to: from) }
        case Lanes.piece, Lanes.came:
            do {
                for (lane, message) in try stream.receive(plain, seconds()) where !isOver {
                    if let lane = Lane(rawValue: lane) { got(lane, message) } else if let control = try? JSONDecoder().decode(Control.self, from: message) { told(control) }
                }
            } catch { broke() }
        default: break
        }
    }

    func seals(_ plain: Data, to: Address) {
        if let data = try? session?.seal(plain) { port.send(data, to: to) }
    }

    func tells(_ control: Control) {
        guard session != nil, let data = try? JSONEncoder().encode(control) else { return }
        try? stream.send(data, lane: 0)
        pump()
    }

    /// Sends what may go now, and comes back when more may.
    func pump() {
        guard session != nil, let peer else { return }
        let now = seconds()
        stream.tick(now)
        if let answer = stream.answer() { seals(answer, to: peer) }
        while let data = stream.next(now) { seals(data, to: peer) }
        guard !isAwake, let at = stream.wakes(now) else { return }
        isAwake = true
        queue.asyncAfter(deadline: .now() + max(at - now, 0.001)) { [weak self] in
            self?.isAwake = false
            self?.pump()
        }
    }

    func moves(to: Address) {
        guard peer != to else { return }
        peer = to
        stream.pathChanged()
    }

    /// The addresses under which the world sees this socket: none, one, or two where the router has another for each destination.
    func looksAround(_ then: @escaping ([Address]) -> Void) {
        let stuns = stuns
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let servers = stuns.compactMap { Socket.look(up: $0.name, port: $0.port) }
            self?.queue.async {
                guard let self, !self.isOver else { return }
                var (found, left): ([Address], Int) = ([], servers.count)
                var isDone = false
                func ends() { if !isDone { isDone = true; then(found) } }
                if servers.isEmpty { return ends() }
                for server in servers {
                    let id = STUNMessage.randomTransactionID()
                    self.asked[id] = { seen in
                        for one in seen where !found.contains(one) { found.append(one) }
                        left -= 1
                        if left == 0 { ends() }
                    }
                    for wait in [0.0, 0.25] {
                        self.queue.asyncAfter(deadline: .now() + wait) { [weak self] in
                            if self?.asked[id] != nil { self?.port.send(STUNMessage.bindingRequest(transactionID: id), to: server) }
                        }
                    }
                    self.queue.asyncAfter(deadline: .now() + 0.8) { [weak self] in self?.asked[id] = nil; ends() }
                }
            }
        }
    }
}
