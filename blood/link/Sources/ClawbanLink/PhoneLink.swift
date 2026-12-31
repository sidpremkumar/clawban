import CryptoKit
import Foundation

public enum PhoneEvent {
    case connected(mac: String), gone
    case message(Lane, Data)
    /// In words, for a log, and whether a relay is on the way.
    case path(String, isRelay: Bool)
    /// Where the Mac is at home. Keep them for the next `PhoneLink.init`.
    case home([Address])
    /// The Mac's user allowed this phone. This link is over; the next is made without the offer's secret.
    case paired(mac: String)
    /// The Mac's user removed this phone.
    case removed
}

/// The phone's end. It dials through the nearest relay that knows the Mac, looks for a direct way meanwhile, and goes back to the relay
/// when that one goes quiet. It tries for as long as it runs.
public final class PhoneLink {
    let line: Line

    /// With `offer` it only pairs.
    public convenience init?(key: Data, name: String, offer: PairingOffer, tell: @escaping (PhoneEvent) -> Void) {
        self.init(key: key, name: name, mac: offer.mac, relays: offer.relays, home: [], stuns: [], secret: offer.secret, tell: tell)
        line.begins(every: 0.2)
    }

    public convenience init?(key: Data, name: String, mac: Data, relays: [Address], home: [Address], stuns: [Stun] = Stun.usual, staysOnRelay: Bool = false, tell: @escaping (PhoneEvent) -> Void) {
        self.init(key: key, name: name, mac: mac, relays: relays, home: home, stuns: stuns, secret: nil, tell: tell)
        line.staysOnRelay = staysOnRelay
        line.begins(every: 0.2)
    }

    private init?(key: Data, name: String, mac: Data, relays: [Address], home: [Address], stuns: [Stun], secret: Data?, tell: @escaping (PhoneEvent) -> Void) {
        guard mac.count == 32, let key = try? Curve25519.KeyAgreement.PrivateKey(rawRepresentation: key),
            let line = Line(key: key, name: name, mac: mac, relays: relays, home: home, stuns: stuns, secret: secret, tell: tell) else { return nil }
        self.line = line
    }

    /// False when the Mac isn't there, or the message is too large. True is not that it arrived: only the Mac's own answer is.
    @discardableResult public func send(_ message: Data, _ lane: Lane) -> Bool { line.sends(message, lane) }

    /// For when iOS puts the app away.
    public func stop() { line.queue.async { [line] in line.ends() } }

    deinit { stop() }
}

final class Line: Wire {
    private struct Probe { let to: Address, isHome: Bool; var sent: [Double] = [], trips: [Int] = [] }

    private let key: Curve25519.KeyAgreement.PrivateKey
    private let name: String, mac: Data, secret: Data?
    private let tell: (PhoneEvent) -> Void
    private var home: [Address]

    private var noise: NoiseHandshake?
    private var a = Data(), beganAt = 0.0, shookAt = 0.0, lookedAt = -100.0

    private var probes: [UInt64: Probe] = [:]
    private var choice = PathChoice()
    /// Pings on the path in use, by their numbers.
    private var pings: [UInt64: Double] = [:]
    private var pingedAt = 0.0
    /// When the path in use was heard last.
    private var peerAt = 0.0
    private var macSeen: [Address] = []
    private var isMacSeen = false
    private var seen: [Address]?
    /// For tests and trials: it looks for no direct way.
    var staysOnRelay = false
    /// When to look for a direct way again, and how often that was tried.
    private var looksAt = Double.infinity, looks = 0

    init?(key: Curve25519.KeyAgreement.PrivateKey, name: String, mac: Data, relays: [Address], home: [Address], stuns: [Stun], secret: Data?, tell: @escaping (PhoneEvent) -> Void) {
        (self.key, self.name, self.mac, self.home, self.secret, self.tell) = (key, name, mac, Array(home.prefix(4)), secret, tell)
        let token = secret.map { RelayToken.pairing(secret: $0) } ?? RelayToken.own(mac: mac, phone: key.publicKey.rawRepresentation)
        super.init(name: "phone", role: 0x02, token: token, relays: relays, stuns: stuns, port: 0)
    }

    func sends(_ message: Data, _ lane: Lane) -> Bool {
        waits {
            guard session != nil, !isOver, (try? stream.send(message, lane: lane.rawValue)) != nil else { return false }
            pump()
            return true
        }
    }

    private var bestRelay: Address? {
        relays.filter { $0.value.ackedAt != nil && $0.value.hasMac != false }.min { ($0.value.trip ?? 9) < ($1.value.trip ?? 9) }?.key
    }

    // MARK: Dialing

    override func tick(_ now: Double) {
        guard session == nil else { return stays(now) }
        if now - lookedAt >= 0.5 { lookedAt = now; looksForMac() }
        if noise == nil || now - beganAt > 10 {
            var new = NoiseHandshake(role: .initiator, localStatic: key, remoteStatic: mac)
            guard let first = try? new.writeMessageA(payload: Hello(name: name, secret: secret).data) else { return }
            (noise, a, beganAt) = (new, first, now)
        }
        if now - shookAt >= 0.5 { knocks(now) }
    }

    private func knocks(_ now: Double) {
        guard session == nil, noise != nil else { return }
        shookAt = now
        for to in home + [bestRelay].compactMap({ $0 }) { port.send(Data([Self.helloA]) + a, to: to) }
    }

    /// The first answer of a relay needn't wait for the next tick. With several, the nearest is known a little later.
    override func acked(_ relay: Address) { if session == nil && relays.count == 1 && seconds() - shookAt > 0.1 { knocks(seconds()) } }

    override func shakes(_ data: Data, from: Address) {
        guard data.first == Self.helloB, session == nil, var trial = noise, let (payload, new) = try? trial.readMessageB(Data(data.dropFirst())) else { return }
        let hello = Hello(payload)
        (session, stream, noise, peer) = (new, Lanes(), nil, from)
        (heardAt, peerAt, choice, probes, pings) = (seconds(), seconds(), PathChoice(), [:], [:])
        if secret != nil {
            ends()
            return tell(.paired(mac: hello?.name ?? ""))
        }
        pings(from)
        tell(.connected(mac: hello?.name ?? ""))
        tellsPath()
        (looks, macSeen, isMacSeen) = (0, [], false)
        looksForWay(asks: false)
    }

    private func tellsPath() {
        guard let peer else { return }
        let isRelay = relays[peer] != nil
        tell(.path("\(isRelay ? "relay" : "direct") \(peer)" + (choice.currentMs.map { ", \($0) ms" } ?? ""), isRelay: isRelay))
    }

    private func leaves() {
        guard session != nil else { return }
        (session, peer, probes, looksAt) = (nil, nil, [:], .infinity)
        // The relay may have forgotten the Mac, or know it again.
        lookedAt = -100
        tell(.gone)
    }
    override func broke() { leaves() }

    // MARK: Connected

    private func pings(_ to: Address) {
        let id = UInt64.random(in: 1...UInt64.max)
        pingedAt = seconds()
        pings[id] = pingedAt
        pings = pings.filter { pingedAt - $0.value < 5 }
        seals(Data([Self.here]) + id.bytes, to: to)
    }

    private func stays(_ now: Double) {
        guard let peer else { return }
        if now - heardAt > 8 { return leaves() }
        if now - peerAt > 2.5 {
            if relays[peer] == nil {
                if let relay = bestRelay { uses(relay); looksAt = now + 10 }
            } else {
                // The relay sees another address of ours perhaps, or this one is down and another isn't.
                relays[peer]?.ackedAt = nil
                registers(peer)
                if let other = bestRelay { uses(other) }
            }
        }
        if now - pingedAt >= (choice.currentMs == nil ? 0.2 : 1) { pings(self.peer ?? peer) }
        if now >= looksAt { looksForWay(asks: true) }
        guard !probes.isEmpty else { return }
        for (id, probe) in probes {
            // At home an answer comes at once. A router may need the Mac's first datagram, which comes later.
            if probe.sent.count < (probe.isHome ? 10 : 28) {
                seals(Data([Self.probe]) + (id | UInt64(probe.sent.count)).bytes, to: probe.to)
                probes[id]?.sent.append(now)
            } else if now - (probe.sent.last ?? 0) > 1 {
                probes[id] = nil
                if choice.shouldMove(to: probe.trips, final: true) == true { return uses(probe.to) }
            }
        }
    }

    override func moved() {
        super.moved()
        guard session != nil else { shookAt = 0; return }
        // The ways out of the old network are gone. A relay is there from every one.
        if let relay = bestRelay ?? relays.keys.first, let peer { if relays[peer] == nil { uses(relay) } else { pings(peer) } }
        (probes, looks, looksAt) = ([:], 0, seconds() + 1)
    }

    private func uses(_ way: Address) {
        guard way != peer else { return }
        choice.pathChanged()
        pings = [:]
        peerAt = seconds()
        moves(to: way)
        if relays[way] == nil { (probes, looksAt) = ([:], .infinity) } else { registers(way) }
        pings(way)
        tellsPath()
    }

    override func opened(_ kind: UInt8, _ data: Data, from: Address, isNewest: Bool) {
        if from == peer { peerAt = seconds() }
        guard kind == Self.pong, data.count == 9 else { return }
        let id = data.dropFirst().reduce(UInt64(0)) { $0 << 8 | UInt64($1) }
        if let at = pings.removeValue(forKey: id) {
            if from == peer { choice.noteCurrent(rttMs: Int((seconds() - at) * 1000)) }
            return
        }
        guard var probe = probes[id & ~0xFF], Int(id & 0xFF) < probe.sent.count, from == probe.to else { return }
        probe.trips.append(Int((seconds() - probe.sent[Int(id & 0xFF)]) * 1000))
        probes[id & ~0xFF] = probe
        if choice.shouldMove(to: probe.trips, final: false) == true { uses(probe.to) }
    }

    /// Both sides find out their public addresses, and each sends to the other's.
    private func looksForWay(asks: Bool) {
        if staysOnRelay { looksAt = .infinity; return }
        looks += 1
        looksAt = looks < 6 ? seconds() + [15, 60, 300, 600, 1200][looks - 1] : .infinity
        if let peer, relays[peer] == nil, !asks { looksAt = .infinity }
        (seen, isMacSeen) = (nil, false)
        if asks { tells(Control(look: true)) }
        looksAround { [weak self] in self?.seen = $0; self?.tries() }
    }

    private func tries() {
        guard let peer, relays[peer] != nil, session != nil, !staysOnRelay else { return }
        for to in macSeen where !probes.values.contains(where: { $0.to == to }) {
            let isHome = home.contains(to)
            if isHome || (isMacSeen && seen != nil) { probes[UInt64.random(in: 1...(UInt64.max >> 8)) << 8] = Probe(to: to, isHome: isHome) }
        }
        if isMacSeen, let seen, !seen.isEmpty { tells(Control(punch: seen)) }
    }

    override func told(_ control: Control) {
        if control.removed == true {
            leaves()
            ends()
            return tell(.removed)
        }
        guard let here = control.here?.filter(\.isOneMachine).prefix(6) else { return }
        macSeen = Array(here)
        if control.isAll == true { isMacSeen = true } else {
            home = Array(here.prefix(4))
            tell(.home(home))
        }
        tries()
    }

    override func got(_ lane: Lane, _ message: Data) { tell(.message(lane, message)) }
}

extension UInt64 {
    fileprivate var bytes: Data { Swift.withUnsafeBytes(of: bigEndian) { Data($0) } }
}
