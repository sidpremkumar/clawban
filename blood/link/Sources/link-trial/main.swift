// Tries the link over a real relay, without either app:
//
//     link-trial mac   FOLDER --relay 1.2.3.4:4500 [--no-stun] [--app]     prints an offer, and answers what
//                                                                       the phone sends. --app shows it as a code for the trial app
//     link-trial phone FOLDER [OFFER] [--relay-only] [--seconds N] [--size BYTES] [--lines]
//
// FOLDER keeps the keys of this side, for trials only. `--relay-only` looks for no direct way. `--lines` sends each line of
// its input as the iPhone app would, and prints what comes back, until the input ends: for check.sh.
import ClawbanLink
import Foundation

setvbuf(stdout, nil, _IOLBF, 0)
let began = Date()
func say(_ text: String) { print(String(format: "%8.3f  ", Date().timeIntervalSince(began)) + text) }
func stop(_ why: String) -> Never { print(why); exit(1) }

var words = Array(CommandLine.arguments.dropFirst())
func flag(_ name: String) -> Bool { if let i = words.firstIndex(of: name) { words.remove(at: i); return true }; return false }
func option(_ name: String) -> String? {
    guard let i = words.firstIndex(of: name), i + 1 < words.count else { return nil }
    defer { words.removeSubrange(i...i + 1) }
    return words[i + 1]
}

struct Kept: Codable { var key = MacLink.newKey(), phones: [Phone] = [], mac: Data?, relays: [Address] = [], home: [Address] = [] }
let relays = (option("--relay") ?? "").split(separator: ",").compactMap { Address(String($0)) }
let (noStun, relayOnly, forApp) = (flag("--no-stun"), flag("--relay-only"), flag("--app"))
let asLines = flag("--lines")
let (time, size) = (Double(option("--seconds") ?? "") ?? 15, Int(option("--size") ?? "") ?? 5_000_000)
guard words.count >= 2, ["mac", "phone"].contains(words[0]) else { stop("usage: link-trial mac|phone FOLDER ...: see main.swift") }
let folder = URL(fileURLWithPath: words[1], isDirectory: true), file = folder.appendingPathComponent("\(words[0]).json")
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
let lock = NSRecursiveLock()
var kept = (try? JSONDecoder().decode(Kept.self, from: Data(contentsOf: file))) ?? Kept()
func keep(_ change: (inout Kept) -> Void) {
    lock.withLock {
        change(&kept)
        FileManager.default.createFile(atPath: file.path, contents: try? JSONEncoder().encode(kept), attributes: [.posixPermissions: 0o600])
    }
}
keep { _ in }

/// Two rows in each line, dark on light whatever the terminal's colours are.
func draws(_ rows: [String]) {
    let all = rows.map { $0.map { $0 == "1" } }
    for y in stride(from: 0, to: all.count, by: 2) {
        print("\u{1B}[30;107m" + all[y].indices.map { x in
            let (up, down) = (all[y][x], y + 1 < all.count && all[y + 1][x])
            return up && down ? "█" : up ? "▀" : down ? "▄" : " "
        }.joined() + "\u{1B}[0m")
    }
}

if words[0] == "mac" {
    guard !relays.isEmpty else { stop("--relay is missing") }
    var link: MacLink!
    link = try MacLink(key: kept.key, name: "Trial Mac", relays: relays, stuns: noStun ? [] : Stun.usual, phones: kept.phones) { event in
        switch event {
        case .connected(let phone): say("\(phone.name) is connected")
        case .gone(let phone): say("\(phone.name) is gone")
        case .path(let phone, let way): say("\(phone.name): \(way)")
        case .paired(let phone): say("\(phone.name) is paired"); keep { $0.phones.append(phone) }
        case .message(let phone, let lane, let data):
            // `page N` gets N bytes, and all else comes back.
            let text = data.count < 100 ? String(decoding: data, as: UTF8.self) : ""
            if text.hasPrefix("page "), let count = Int(text.dropFirst(5)), count <= 20_000_000 { link.send(Data(repeating: 0x5A, count: count), .large, to: phone.key) } else { link.send(data, lane, to: phone.key) }
        }
    }
    let offer = link.offers(for: 3600) { phone, answer in say("\(phone.name) wants to pair: allowed, as this is a trial"); answer(true) }.url
    let shown = forApp ? offer.replacingOccurrences(of: "clawban://", with: "clawban-trial://") : offer
    if forApp { draws(QRCode.rows(shown)) }
    print(shown)
    dispatchMain()
}

if words.count > 2 {
    guard let offer = PairingOffer(url: words[2]) else { stop("That is no offer.") }
    let done = DispatchSemaphore(value: 0)
    let link = PhoneLink(key: kept.key, name: "Trial iPhone", offer: offer) { if case .paired(let mac) = $0 { say("paired with \(mac)"); done.signal() } }
    guard done.wait(timeout: .now() + 20) == .success else { stop("Nobody answered the offer.") }
    link?.stop()
    keep { ($0.mac, $0.relays, $0.home) = (offer.mac, offer.relays, []) }
}
guard let mac = kept.mac else { stop("This folder isn't paired yet: give an offer.") }
if asLines {
    let line: PhoneLink? = PhoneLink(key: kept.key, name: "Trial iPhone", mac: mac, relays: kept.relays, home: relayOnly ? [] : kept.home, stuns: noStun ? [] : Stun.usual, staysOnRelay: relayOnly) { event in
        switch event {
        case .connected(let mac): print("connected \(mac)")
        case .gone: print("gone")
        case .path(let way, _): print("way \(way)")
        case .home(let home): keep { $0.home = home }
        case .paired: break
        case .removed: print("removed")
        case .message(_, let data): print(String(decoding: data, as: UTF8.self))
        }
    }
    guard let line else { stop("no socket") }
    while let one = readLine() { if !line.send(Data(one.utf8), .small) { print("not sent") } }
    exit(0)
}
var (sent, trips, pageAt): ([String: Date], [Double], Date?) = ([:], [], nil)
var link: PhoneLink!
link = PhoneLink(key: kept.key, name: "Trial iPhone", mac: mac, relays: kept.relays, home: relayOnly ? [] : kept.home, stuns: noStun ? [] : Stun.usual, staysOnRelay: relayOnly) { event in
    lock.withLock {
        switch event {
        case .connected(let mac): say("connected to \(mac)"); pageAt = Date(); link.send(Data("page \(size)".utf8), .small)
        case .gone: say("gone")
        case .path(let way, _): say(way)
        case .home(let home): keep { $0.home = home }
        case .paired: break
        case .removed: say("removed")
        case .message(.large, let data):
            let took = Date().timeIntervalSince(pageAt ?? Date())
            say(String(format: "a page of %d bytes in %.2f s, %.1f MB/s", data.count, took, Double(data.count) / took / 1e6))
        case .message(.small, let data): if let at = sent.removeValue(forKey: String(decoding: data, as: UTF8.self)) { trips.append(Date().timeIntervalSince(at) * 1000) }
        }
    }
}
if link == nil { stop("no socket") }
let end = Date().addingTimeInterval(time)
var n = 0
while Date() < end {
    n += 1
    lock.withLock { sent["small \(n)"] = Date() }
    if !link.send(Data("small \(n)".utf8), .small) { lock.withLock { sent["small \(n)"] = nil; n -= 1 } }
    Thread.sleep(forTimeInterval: 0.05)
}
Thread.sleep(forTimeInterval: 0.5)
lock.withLock {
    let sorted = trips.sorted()
    if sorted.isEmpty { say("no answers") } else { say(String(format: "%d of %d messages answered: median %.0f ms, slowest %.0f ms", sorted.count, n, sorted[sorted.count / 2], sorted.last!)) }
}
