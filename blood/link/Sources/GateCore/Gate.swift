import ClawbanLink
import Foundation

/// What the engine hears of the phones, as `data/phones.blood` has it.
public struct Stands: Codable, Equatable {
    public struct Row: Codable, Equatable { public var key: String, name: String, way: String }
    public struct Code: Codable, Equatable { public var link: String, rows: [String], until: Moment }
    /// `base.Moment`: a date as text.
    public struct Moment: Codable, Equatable {
        public let date: Date
        public init(_ date: Date) { self.date = date }
        public init(from decoder: Decoder) throws { date = Self.words.date(from: try decoder.singleValueContainer().decode(String.self)) ?? .distantPast }
        public func encode(to encoder: Encoder) throws {
            var one = encoder.singleValueContainer()
            try one.encode(Self.words.string(from: date))
        }
        private static let words: ISO8601DateFormatter = {
            let f = ISO8601DateFormatter()
            f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
            return f
        }()
    }
    public var phones: [Row] = []
    public var code: Code?
    public var asks: String?
    public var relays: [String] = []
    public var trouble = ""
    public init() {}
}

/// What the engine wants, by the same file.
public enum Order: Equatable {
    case pair, endPair, answer(Bool), remove(Data)

    init?(_ it: Any) {
        if let word = it as? String {
            switch word { case "Pair": self = .pair; case "EndPair": self = .endPair; default: return nil }
        } else if let one = it as? [String: Any], let yes = (one["Let"] as? [String: Any])?["yes"] as? Bool { self = .answer(yes) }
        else if let one = it as? [String: Any], let key = ((one["Remove"] as? [String: Any])?["key"] as? String).flatMap({ Data(base64Encoded: $0) }) { self = .remove(key) }
        else { return nil }
    }
}

/// Between the phones and the engine. It keeps nothing of what goes through.
public final class Gate {
    private let engine: Engine
    private let queue = DispatchQueue(label: "clawban.gate")
    private let calls = DispatchQueue(label: "clawban.gate.calls", qos: .userInitiated, attributes: .concurrent)
    private var keeper: Keeper
    private let stuns: [Stun]
    private var link: MacLink?
    private var relays: [Address] = []
    private var stands = Stands()
    private var answers: ((Bool) -> Void)?
    private var busy: [Data: Int] = [:]
    /// Tells one offer from the next, whose end must not end this one.
    private var offers = 0
    /// More than an app needs that shows one screen, and few enough that one phone can't hold up the engine.
    static let mostCalls = 16
    static let offered = 120.0

    public init(folder: String, stuns: [Stun] = Stun.usual) throws {
        engine = Engine(folder: folder)
        keeper = try Keeper(folder: folder)
        self.stuns = stuns
    }

    /// Goes on until the engine is gone.
    public func run() {
        var (name, last, failed): (String, UInt64, Int) = ("", 0, 0)
        while failed < 5 {
            do {
                try says()
                let ask: [String: Any] = ["News": ["engine": name, "after": last, "wait_ms": name.isEmpty ? 0 : 25_000]]
                let reply = try engine.reply(to: ask, within: 40)
                guard let news = Self.held(reply["News"]) as? [String: Any], let now = news["engine"] as? String, let to = (news["last"] as? NSNumber)?.uint64Value else { throw Engine.Failed.gone }
                (name, last, failed) = (now, to, 0)
            } catch {
                failed += 1
                Thread.sleep(forTimeInterval: 1)
            }
        }
        link?.stop()
    }

    /// Tells the engine how things stand, and does what comes back.
    private func says() throws {
        for _ in 0..<8 {
            let before = queue.sync { () -> Stands in shows(); return stands }
            let page = try JSONSerialization.jsonObject(with: JSONEncoder().encode(before))
            let reply = try engine.reply(to: ["Gate": ["0": ["Stands": ["0": page]]]], within: 20)
            guard let it = Self.held(reply["Gate"]) as? [String: Any], let relays = it["relays"] as? [String] else { throw Engine.Failed.gone }
            let orders = (it["orders"] as? [Any] ?? []).compactMap(Order.init)
            let isDone = queue.sync { () -> Bool in
                goes(through: relays.compactMap { Address($0) })
                for order in orders { does(order) }
                shows()
                return stands == before
            }
            if isDone { return }
        }
    }

    /// Something changed here, and not because the engine said so.
    private func changed() { calls.async { [self] in try? says() } }

    /// Blood writes what a variant holds without a name under "0".
    static func held(_ variant: Any?) -> Any? { (variant as? [String: Any])?["0"] }

    // MARK: On `queue`

    private func shows() {
        let known = link?.phones ?? keeper.phones
        let ways = Dictionary(stands.phones.map { ($0.key, $0.way) }, uniquingKeysWith: { a, _ in a })
        stands.phones = known.sorted { ($0.name, $0.key.base64EncodedString()) < ($1.name, $1.key.base64EncodedString()) }
            .map { Stands.Row(key: $0.key.base64EncodedString(), name: $0.name, way: ways[$0.key.base64EncodedString()] ?? "") }
    }

    private func goes(through new: [Address]) {
        guard new != relays || link == nil else { return }
        if new != relays {
            // Who is connected hears of the new ones by the old, or it could only be told at the Mac.
            for phone in link?.phones ?? [] { tellsRelays(new, to: phone.key) }
            ends()
            relays = new
            let old = link
            link = nil
            for i in stands.phones.indices { stands.phones[i].way = "" }
            if let old {
                save(old.phones)
                // What was just said needs a moment to get out.
                queue.asyncAfter(deadline: .now() + 1) { old.stop(); self.begins(); self.changed() }
            } else { begins() }
            looks()
        } else { begins() }
    }

    private func begins() {
        guard link == nil, !relays.isEmpty else { return }
        do { link = try MacLink(key: keeper.key, name: Self.name, relays: relays, stuns: stuns, phones: keeper.phones) { [weak self] event in self?.queue.async { self?.heard(event) } } }
        catch { stands.trouble = "This Mac's key can't be used." }
    }

    private func looks() {
        let asked = relays
        guard !asked.isEmpty else { stands.relays = []; return }
        RelayCheck.answering(asked) { [weak self] found in
            self?.queue.async {
                guard let self, self.relays == asked else { return }
                self.stands.relays = found.map(\.description)
                self.changed()
            }
        }
    }

    private func does(_ order: Order) {
        switch order {
        case .pair:
            looks()
            guard let link else { return }
            ends()
            offers += 1
            let mine = offers
            let offer = link.offers(for: Self.offered) { [weak self] phone, answer in
                self?.queue.async {
                    guard let self, self.offers == mine else { return }
                    self.stands.asks = phone.name.isEmpty ? "An iPhone" : phone.name
                    self.answers = answer
                    self.changed()
                }
            }
            stands.code = Stands.Code(link: offer.url, rows: QRCode.rows(offer.url), until: Stands.Moment(Date().addingTimeInterval(Self.offered)))
            queue.asyncAfter(deadline: .now() + Self.offered) { if self.offers == mine { self.ends(); self.changed() } }
        case .endPair: ends()
        case .answer(let yes):
            answers?(yes)
            if yes { (stands.asks, answers) = (nil, nil) } else { ends() }
        case .remove(let key):
            link?.remove(key)
            save((link?.phones ?? keeper.phones).filter { $0.key != key })
        }
    }

    private func ends() {
        offers += 1
        answers?(false)
        (stands.code, stands.asks, answers) = (nil, nil, nil)
    }

    private func save(_ phones: [Phone]) {
        do {
            try keeper.keeps(phones)
            stands.trouble = ""
        } catch { stands.trouble = "The list of phones can't be saved." }
    }

    private func heard(_ event: MacEvent) {
        switch event {
        case .connected(let phone):
            tellsRelays(relays, to: phone.key)
            way(phone, "Connected")
        case .gone(let phone): way(phone, "")
        case .path(let phone, let words): way(phone, words.hasPrefix("relay") ? "Connected through the relay" : "Connected directly")
        case .paired:
            ends()
            save(link?.phones ?? [])
            changed()
        case .message(let phone, _, let message): asked(phone, message)
        }
    }

    private func way(_ phone: Phone, _ words: String) {
        shows()
        guard let i = stands.phones.firstIndex(where: { $0.key == phone.key.base64EncodedString() }) else { return }
        stands.phones[i].way = words
        // The port it has now, by which the phone finds this Mac at home.
        if let link { save(link.phones) }
        changed()
    }

    private func tellsRelays(_ new: [Address], to phone: Data) {
        guard !new.isEmpty, let words = try? JSONSerialization.data(withJSONObject: ["relays": new.map(\.description)]) else { return }
        link?.send(Data("0 ".utf8) + words, .small, to: phone)
    }

    private func asked(_ phone: Phone, _ message: Data) {
        guard let ask = Asked(message) else { return }
        guard busy[phone.key, default: 0] < Self.mostCalls else { link?.send(ask.refused("Too much at once.", "Away"), .small, to: phone.key); return }
        busy[phone.key, default: 0] += 1
        calls.async { [self] in
            let line = try? engine.answer(to: ask.line, within: 60 + ask.waits)
            queue.async { [self] in
                busy[phone.key, default: 1] -= 1
                guard let link else { return }
                guard let line else { link.send(ask.refused("Clawban doesn't answer on your Mac.", "Away"), .small, to: phone.key); return }
                if !link.send(ask.answer(line), ask.waits > 0 || line.count < 4_096 ? .small : .large, to: phone.key) { link.send(ask.refused("That is too much for your iPhone.", "Other"), .small, to: phone.key) }
            }
        }
    }

    static var name: String {
        var text = [CChar](repeating: 0, count: 256)
        gethostname(&text, text.count)
        let whole = String(cString: text)
        return whole.hasSuffix(".local") ? String(whole.dropLast(6)).replacingOccurrences(of: "-", with: " ") : whole
    }
}

extension Engine {
    /// This program's own calls.
    func reply(to call: [String: Any], within seconds: Double) throws -> [String: Any] {
        let line = Data(#"{"v":1,"call":"#.utf8) + (try JSONSerialization.data(withJSONObject: call, options: [.withoutEscapingSlashes])) + Data("}".utf8)
        guard let all = try JSONSerialization.jsonObject(with: answer(to: line, within: seconds)) as? [String: Any], let reply = all["reply"] as? [String: Any] else { throw Failed.gone }
        return reply
    }
}
