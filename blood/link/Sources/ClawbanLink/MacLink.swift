import CryptoKit
import Foundation

/// A phone that may connect. `port` is where it was heard last, so that at home it finds the Mac without a relay.
public struct Phone: Codable, Equatable, Sendable {
    public let key: Data
    public let name: String
    public var port: UInt16 = 0
    public init(key: Data, name: String, port: UInt16 = 0) { (self.key, self.name, self.port) = (key, name, port) }
}

public enum MacEvent {
    case connected(Phone), gone(Phone)
    case message(Phone, Lane, Data)
    case path(Phone, String)
    /// The user allowed it. Keep it, and give it to `MacLink.init` the next time.
    case paired(Phone)
}

/// The Mac's end: a seat for each phone, with a socket and a token of its own.
public final class MacLink {
    private let key: Curve25519.KeyAgreement.PrivateKey
    private let name: String, relays: [Address], stuns: [Stun]
    private let lock = NSLock()
    private var seats: [Data: Seat] = [:]
    private var pairing: Seat?
    private let tell: (MacEvent) -> Void

    /// `tell` is called on queues of the link's own. Nothing opens a socket before there is a phone or an offer.
    public init(key: Data, name: String, relays: [Address], stuns: [Stun] = Stun.usual, phones: [Phone], tell: @escaping (MacEvent) -> Void) throws {
        self.key = try Curve25519.KeyAgreement.PrivateKey(rawRepresentation: key)
        (self.name, self.relays, self.stuns, self.tell) = (name, relays, stuns, tell)
        for phone in phones { seat(phone) }
    }

    public static func newKey() -> Data { Curve25519.KeyAgreement.PrivateKey().rawRepresentation }

    /// The phones, each with the port that its seat has now.
    public var phones: [Phone] { lock.withLock { seats.values.compactMap { seat in seat.phone.map { Phone(key: $0.key, name: $0.name, port: seat.port.number) } } } }

    private func seat(_ phone: Phone) {
        let token = RelayToken.own(mac: key.publicKey.rawRepresentation, phone: phone.key)
        let seat = Seat(key: key, name: name, phone: phone, secret: nil, token: token, relays: relays, stuns: stuns, tell: tell)
        let old = lock.withLock { let old = seats[phone.key]; seats[phone.key] = seat; return old }
        old?.stop()
        seat?.begins(every: 1)
    }

    /// What the QR code says. `asks` once, with the name of the first phone that has the secret; nobody is let in before it is answered. A
    /// new offer ends the one before.
    public func offers(for time: Double = 120, asks: @escaping (Phone, @escaping (Bool) -> Void) -> Void) -> PairingOffer {
        let offer = PairingOffer(mac: key.publicKey.rawRepresentation, secret: PairingOffer.newSecret(), relays: relays, name: name)
        let seat = Seat(key: key, name: name, phone: nil, secret: offer.secret, token: RelayToken.pairing(secret: offer.secret), relays: relays, stuns: [], tell: { _ in })
        seat?.asks = asks
        seat?.allowed = { [weak self, weak seat] phone in
            self?.seat(phone)
            self?.tell(.paired(phone))
            // The answer may get lost, so it stays for a little.
            DispatchQueue.global().asyncAfter(deadline: .now() + 15) { if let seat { self?.closes(seat) } }
        }
        let old = lock.withLock { let old = pairing; pairing = seat; return old }
        old?.stop()
        seat?.begins(every: 1)
        DispatchQueue.global().asyncAfter(deadline: .now() + time) { [weak self, weak seat] in if let seat, !seat.isAllowed { self?.closes(seat) } }
        return offer
    }

    private func closes(_ seat: Seat) {
        lock.withLock { if pairing === seat { pairing = nil } }
        seat.stop()
    }

    public func remove(_ phone: Data) { lock.withLock { seats.removeValue(forKey: phone) }?.removes() }

    /// False when it isn't connected, or the message is too large.
    @discardableResult public func send(_ message: Data, _ lane: Lane, to phone: Data) -> Bool { lock.withLock { seats[phone] }?.sends(message, lane) ?? false }

    public func stop() {
        let all = lock.withLock { () -> [Seat] in
            defer { (seats, pairing) = ([:], nil) }
            return Array(seats.values) + [pairing].compactMap { $0 }
        }
        for seat in all { seat.stop() }
    }
}

/// One phone's place at the Mac, or that of whoever scans the code.
final class Seat: Wire {
    private struct Shaken { let a: Data, b: Data; var session: SecureSession }

    private let key: Curve25519.KeyAgreement.PrivateKey
    private let name: String
    private(set) var phone: Phone?
    private let secret: Data?
    private let tell: (MacEvent) -> Void
    var asks: ((Phone, @escaping (Bool) -> Void) -> Void)?
    var allowed: ((Phone) -> Void)?
    private(set) var isAllowed = false
    /// Answered, but nothing sealed came yet: an old message A that somebody recorded opens as well, and must not end what is there.
    private var shaken: [Shaken] = []
    private var punches = 0

    init?(key: Curve25519.KeyAgreement.PrivateKey, name: String, phone: Phone?, secret: Data?, token: Data, relays: [Address], stuns: [Stun], tell: @escaping (MacEvent) -> Void) {
        (self.key, self.name, self.phone, self.secret, self.tell) = (key, name, phone, secret, tell)
        super.init(name: "seat", role: 0x01, token: token, relays: relays, stuns: stuns, port: phone?.port ?? 0)
    }

    func stop() { queue.async { [self] in if !isOver { leaves(); ends() } } }

    func removes() {
        queue.async { [self] in
            tells(Control(removed: true))
            queue.asyncAfter(deadline: .now() + 1) { self.stop() }
            // From now on it is a stranger.
            phone = nil
        }
    }

    func sends(_ message: Data, _ lane: Lane) -> Bool {
        waits {
            guard session != nil, !isOver, phone != nil, (try? stream.send(message, lane: lane.rawValue)) != nil else { return false }
            pump()
            return true
        }
    }

    private func leaves() {
        guard session != nil else { return }
        (session, peer) = (nil, nil)
        if let phone { tell(.gone(phone)) }
    }

    override func tick(_ now: Double) { if session != nil && now - heardAt > 15 { leaves() } }
    override func broke() { leaves() }

    override func shakes(_ data: Data, from: Address) {
        guard data.first == Self.helloA else { return }
        let a = Data(data.dropFirst())
        if let known = shaken.first(where: { $0.a == a }) { return port.send(Data([Self.helloB]) + known.b, to: from) }
        var noise = NoiseHandshake(role: .responder, localStatic: key)
        // Strangers hear nothing.
        guard let hello = (try? noise.readMessageA(a)).flatMap({ Hello($0) }), let who = noise.remoteStaticKey else { return }
        if let secret {
            guard hello.secret == secret else { return }
            if phone == nil {
                let new = Phone(key: who, name: hello.name)
                phone = new
                asks?(new) { [weak self] yes in
                    self?.queue.async {
                        guard let self, yes, !self.isAllowed, !self.isOver else { return }
                        self.isAllowed = true
                        self.allowed?(new)
                    }
                }
            }
            // It asks again every half second.
            guard isAllowed else { return }
        }
        guard who == phone?.key, let (b, session) = try? noise.writeMessageB(payload: Hello(name: name).data) else { return }
        shaken.append(Shaken(a: a, b: b, session: session))
        if shaken.count > 4 { shaken.removeFirst() }
        port.send(Data([Self.helloB]) + b, to: from)
    }

    override func strange(_ data: Data, from: Address) {
        for i in shaken.indices {
            var copy = shaken[i].session
            guard copy.open(data) != nil else { continue }
            let next = shaken.remove(at: i).session
            // Whatever the old one had is over, and the phone asks for all it needs.
            leaves()
            (session, stream, peer) = (next, Lanes(), from)
            opens(data, from: from)
            if let phone, secret == nil { tell(.connected(phone)); tell(.path(phone, describes(from))) }
            says()
            return
        }
    }

    private func describes(_ way: Address) -> String { relays[way] == nil ? "direct \(way)" : "relay \(way)" }

    override func opened(_ kind: UInt8, _ data: Data, from: Address, isNewest: Bool) {
        // The phone chooses the path. What is still under way on the old one doesn't change it back.
        guard kind != Self.probe, isNewest, from != peer else { return }
        moves(to: from)
        if let phone, secret == nil { tell(.path(phone, describes(from))) }
    }

    override func got(_ lane: Lane, _ message: Data) { if let phone, secret == nil { tell(.message(phone, lane, message)) } }

    private func says() {
        guard secret == nil else { return }
        let home = Socket.home().map { Address(ip: $0, port: port.number) }
        tells(Control(here: home, isAll: false))
        looksAround { [weak self] seen in self?.tells(Control(here: home + seen.filter { !home.contains($0) }, isAll: true)) }
    }

    override func told(_ control: Control) {
        if control.look == true { says() }
        guard let to = control.punch?.filter(\.isOneMachine).prefix(3), !to.isEmpty else { return }
        punches += 1
        let mine = punches
        // The phone goes first. Some routers that hear from a stranger before their own side sent to it give their side another port then.
        for i in 0..<12 {
            queue.asyncAfter(deadline: .now() + 0.6 + Double(i) * 0.25) { [weak self] in
                guard let self, mine == punches, !isOver else { return }
                for one in to { port.send(Self.punch, to: one) }
            }
        }
    }
}
