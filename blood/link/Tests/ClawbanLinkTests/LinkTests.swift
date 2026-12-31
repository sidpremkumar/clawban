import Foundation
import Testing

@testable import ClawbanLink

/// A relay in this process, with the rules of BetterRDP's `relay.py`, and a bad network on demand.
final class TestRelay: @unchecked Sendable {
    let queue = DispatchQueue(label: "relay")
    private var port: Socket!
    private var seats: [Data: [UInt8: Address]] = [:], members: [Address: (Data, UInt8)] = [:], cookies: [Address: Data] = [:]
    private var (loss, isUp, passed) = (0.0, true, 0)
    /// All that phones sent through it to the Mac, as an eavesdropper has it.
    private var heard: [Data] = []
    let address: Address

    init() {
        var me: TestRelay?
        port = nil
        let queue = queue
        let box = Box()
        let port = Socket(queue: queue, heard: { for (data, from) in $0 { box.relay?.takes(data, from) } })!
        address = Address(ip: 0x7F00_0001, port: port.number)
        self.port = port
        me = self
        queue.sync { box.relay = me }
    }
    private final class Box { weak var relay: TestRelay? }

    func set(loss: Double? = nil, isUp: Bool? = nil) { queue.sync { self.loss = loss ?? self.loss; self.isUp = isUp ?? self.isUp } }
    var count: Int { queue.sync { passed } }
    var fromPhones: [Data] { queue.sync { heard } }
    /// Sends the Mac something as if the phone had.
    func replays(_ data: Data) { queue.sync { for one in seats.values { if let mac = one[1] { port.send(data, to: mac) } } } }

    private func takes(_ data: Data, _ from: Address) {
        guard isUp, Double.random(in: 0..<1) >= loss else { return }
        if data.first == 0x52, data.count >= 18 {
            let (kind, token) = (data[1], Data(data[2..<18]))
            if kind == 0x50 { return port.send(data + Data([seats[token]?[1] == nil ? 0 : 1]), to: from) }
            if seats[token]?[kind] == from { return port.send(Data([0x52, 0xFF]), to: from) }
            guard data.count == 34, cookies[from] == Data(data[18...]) else {
                let cookie = Data((0..<16).map { _ in UInt8.random(in: 0...255) })
                cookies[from] = cookie
                return port.send(Data([0x52, 0xC7]) + cookie, to: from)
            }
            cookies[from] = nil
            if let old = seats[token]?[kind] { members[old] = nil }
            seats[token, default: [:]][kind] = from
            members[from] = (token, kind)
            return port.send(Data([0x52, 0xFF]), to: from)
        }
        guard let (token, role) = members[from], let to = seats[token]?[role == 1 ? 2 : 1] else { return }
        if role == 2 && heard.count < 1000 { heard.append(data) }
        passed += 1
        port.send(data, to: to)
    }
}

final class Log<T>: @unchecked Sendable {
    private let lock = NSLock()
    private var all: [T] = []
    func add(_ one: T) { lock.withLock { all.append(one) } }
    var now: [T] { lock.withLock { all } }
    func waits(_ time: Double = 15, for good: ([T]) -> Bool) async -> Bool {
        let end = seconds() + time
        while seconds() < end { if good(now) { return true }; try? await Task.sleep(nanoseconds: 10_000_000) }
        return good(now)
    }
}

/// A Mac that sends back what it gets, and a phone that is paired with it.
final class Pair {
    let macKey = MacLink.newKey(), phoneKey = MacLink.newKey()
    let (atMac, atPhone) = (Log<String>(), Log<String>())
    let got = Log<Data>()
    let relays: [TestRelay]
    private(set) var mac: MacLink!, phone: PhoneLink!
    var macPublic: Data { mac.offers(asks: { _, _ in }).mac }
    var phonePublic: Data { mac.phones[0].key }

    init(relays: [TestRelay] = [TestRelay()], onRelay: Bool = true) async throws {
        self.relays = relays
        startMac([])
        let paired = Log<Phone>()
        let offer = mac.offers { phone, answer in paired.add(phone); answer(true) }
        let pairs = PhoneLink(key: phoneKey, name: "Phone", offer: try #require(PairingOffer(url: offer.url))) { [atPhone] in if case .paired(let name) = $0 { atPhone.add("paired \(name)") } }
        try #require(await atPhone.waits { $0 == ["paired Mac"] })
        #expect(paired.now.map(\.name) == ["Phone"])
        pairs?.stop()
        phone = PhoneLink(key: phoneKey, name: "Phone", mac: offer.mac, relays: relays.map(\.address), home: [], stuns: [], staysOnRelay: onRelay) { [atPhone, got] in
            switch $0 {
            case .connected: atPhone.add("connected")
            case .gone: atPhone.add("gone")
            case .path(let way, _): atPhone.add(way)
            case .removed: atPhone.add("removed")
            case .message(_, let data): got.add(data)
            case .home, .paired: break
            }
        }
        try #require(await atPhone.waits { $0.contains("connected") })
    }

    func startMac(_ phones: [Phone]) {
        mac = try! MacLink(key: macKey, name: "Mac", relays: relays.map(\.address), stuns: [], phones: phones) { [weak self, atMac] in
            switch $0 {
            case .connected: atMac.add("connected")
            case .gone: atMac.add("gone")
            case .path(_, let way): atMac.add(way)
            case .paired: break
            case .message(let phone, let lane, let data): _ = self?.mac.send(data, lane, to: phone.key)
            }
        }
    }

    func echoes(_ data: Data, _ time: Double = 15) async -> Bool {
        guard phone.send(data, .large) else { return false }
        return await got.waits(time) { $0.last == data }
    }
    deinit { phone?.stop(); mac?.stop() }
}

@Suite struct LinkTests {
    @Test func pairsAndTalksThroughTheRelay() async throws {
        let pair = try await Pair()
        #expect(await pair.echoes(Data(repeating: 7, count: 1_000_000)))
        #expect(pair.atPhone.now[2].hasPrefix("relay "))
        #expect(pair.relays[0].count > 1000)
    }

    @Test func getsThroughWhenMuchIsLost() async throws {
        let pair = try await Pair()
        pair.relays[0].set(loss: 0.15)
        #expect(await pair.echoes(Data(repeating: 8, count: 200_000), 40))
    }

    @Test func aRelayAloneLearnsNothing() async throws {
        let pair = try await Pair()
        #expect(await pair.echoes(Data("a very secret answer".utf8)))
        #expect(!pair.relays[0].fromPhones.contains { $0.range(of: Data("secret".utf8)) != nil || $0.range(of: Data("Phone".utf8)) != nil })
    }

    @Test func oldDatagramsEndNothing() async throws {
        let pair = try await Pair()
        #expect(await pair.echoes(Data("one".utf8)))
        for old in pair.relays[0].fromPhones { pair.relays[0].replays(old) }
        #expect(await pair.echoes(Data("two".utf8)))
        #expect(!pair.atMac.now.contains("gone") && !pair.atPhone.now.contains("gone"))
    }

    /// Whether this machine hands itself a datagram for its own address at home. macOS can keep that from a program that wasn't allowed the
    /// local network, such as a runner in the background. Bare sockets alone, so that a mistake in how the link chooses its way skips nothing.
    static let hearsItselfAtHome: Bool = {
        guard let home = Socket.home().first else { return false }
        let (queue, came) = (DispatchQueue(label: "home"), DispatchSemaphore(value: 0))
        guard let to = Socket(queue: queue, heard: { _ in came.signal() }), let from = Socket(queue: queue, heard: { _ in }) else { return false }
        return withExtendedLifetime((to, from)) {
            (0..<20).contains { _ in
                from.send(Data([1]), to: Address(ip: home, port: to.number))
                return came.wait(timeout: .now() + 0.1) == .success
            }
        }
    }()

    @Test(.enabled(if: hearsItselfAtHome, "this machine gets nothing at its own address")) func movesToADirectWayAndBack() async throws {
        let pair = try await Pair(onRelay: false)
        #expect(await pair.atPhone.waits { $0.last?.hasPrefix("direct") ?? false }, "it went \(pair.atPhone.now)")
        #expect(await pair.echoes(Data(repeating: 9, count: 3_000_000)))
        // Another network: the phone has another address, and what was open is shut.
        pair.phone.line.queue.sync { pair.phone.line.reopens(0) }
        #expect(await pair.echoes(Data(repeating: 1, count: 1_000_000)))
        #expect(pair.atPhone.now.contains { $0.hasPrefix("relay") })
        #expect(!pair.atPhone.now.contains("gone"))
        #expect(await pair.atPhone.waits { $0.last?.hasPrefix("direct") ?? false }, "it went \(pair.atPhone.now)")
        // At home it goes on without a relay.
        pair.relays[0].set(isUp: false)
        #expect(await pair.echoes(Data("still there".utf8)))
    }

    @Test func comesBackAfterTheRelayWasGone() async throws {
        let pair = try await Pair()
        pair.relays[0].set(isUp: false)
        #expect(await pair.atPhone.waits(20) { $0.last == "gone" })
        #expect(!pair.phone.send(Data("lost".utf8), .small))
        pair.relays[0].set(isUp: true)
        #expect(await pair.atPhone.waits(20) { $0.filter { $0 == "connected" }.count == 2 })
        #expect(await pair.echoes(Data("back".utf8)))
    }

    @Test func comesBackAfterTheMacStartsAnew() async throws {
        let pair = try await Pair()
        let phones = pair.mac.phones
        pair.mac.stop()
        pair.startMac(phones)
        #expect(await pair.atPhone.waits(25) { $0.filter { $0 == "connected" }.count == 2 })
        #expect(await pair.echoes(Data("back".utf8)))
    }

    @Test func goesOverToAnotherRelay() async throws {
        let pair = try await Pair(relays: [TestRelay(), TestRelay()])
        #expect(await pair.echoes(Data("one".utf8)))
        let used = try #require(pair.atPhone.now.last { $0.hasPrefix("relay") })
        let first = try #require(pair.relays.first { used.contains($0.address.description) })
        first.set(isUp: false)
        #expect(await pair.atPhone.waits(20) { $0.contains { $0.hasPrefix("relay") && !$0.contains(first.address.description) } })
        #expect(await pair.echoes(Data("two".utf8)))
    }

    @Test func aRemovedPhoneHearsItAndStaysOut() async throws {
        let pair = try await Pair()
        let (key, mac) = (pair.phonePublic, pair.macPublic)
        pair.mac.remove(key)
        #expect(await pair.atPhone.waits { $0.last == "removed" })
        let again = Log<Bool>()
        let link = PhoneLink(key: pair.phoneKey, name: "Phone", mac: mac, relays: pair.relays.map(\.address), home: [], stuns: []) { _ in again.add(true) }
        #expect(!(await again.waits(3) { !$0.isEmpty }))
        link?.stop()
    }

    @Test func onlyWhoIsAllowedGetsIn() async throws {
        let relay = TestRelay()
        let mac = try MacLink(key: MacLink.newKey(), name: "Mac", relays: [relay.address], stuns: [], phones: []) { _ in }
        let asked = Log<String>()
        let offer = mac.offers { phone, answer in asked.add(phone.name); answer(false) }
        let events = Log<Bool>()
        let refused = PhoneLink(key: MacLink.newKey(), name: "Refused", offer: offer) { _ in events.add(true) }
        #expect(await asked.waits { $0 == ["Refused"] })
        refused?.stop()
        // The code is used up, and one with a made-up secret isn't asked about.
        let second = PhoneLink(key: MacLink.newKey(), name: "Second", offer: offer) { _ in events.add(true) }
        let guess = PhoneLink(key: MacLink.newKey(), name: "Guess", offer: PairingOffer(mac: offer.mac, secret: Data(count: 16), relays: offer.relays, name: "")) { _ in events.add(true) }
        #expect(!(await events.waits(2) { !$0.isEmpty }))
        #expect(asked.now == ["Refused"] && mac.phones.isEmpty)
        second?.stop(); guess?.stop(); mac.stop()
    }

    @Test func readsOnlyWholeOffers() throws {
        let offer = PairingOffer(mac: Data(repeating: 1, count: 32), secret: PairingOffer.newSecret(), relays: [Address("1.2.3.4:4500")!], name: "Sam's Mac & more")
        #expect(PairingOffer(url: offer.url) == offer)
        for bad in ["", "https://x", "clawban://link", "clawban://link?pk=AA&s=AA&r=1.2.3.4:1", offer.url.replacingOccurrences(of: "1.2.3.4", with: "relay.example")] { #expect(PairingOffer(url: bad) == nil) }
        for bad in ["1.2.3.4", "1.2.3.4:0", "1.2.3:4", "a:1"] { #expect(Address(bad) == nil) }
    }
}
