import ClawbanLink
import Foundation
import UIKit

/// The way to the user's Mac: docs/ios-connection.md. It has the phone's key, whose Mac it is and the relays, and takes lines to
/// `clawban-gate` and back without a look at them. All on the main thread.
@objc final class MacConnection: NSObject {
    @objc static let shared = MacConnection()

    private struct Kept: Codable { var key: Data, mac: Data, name: String, relays: [Address], home: [Address] }
    /// As `ios/mac.blood` reads it.
    private struct State: Codable, Equatable { var paired = false, name = "", on = false, way = "", pairing = false, relays = "", trouble = "" }

    private var kept: Kept?
    private var pairing: Kept?
    private var link: PhoneLink?
    /// Goes up with each new link, so that nothing of an old one counts.
    private var turn = 0
    private var on = false, way = "", trouble = ""
    private var isAwake = true
    private var isRead = false

    /// How it stands is another, and a line came. And there is a Mac now, or none any more, so that the screen begins anew.
    @objc var changed: (() -> Void)?
    @objc var heard: ((Data) -> Void)?
    @objc var other: (() -> Void)?

    // MARK: What is kept

    private static let folder: URL = {
        var folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Mac")
        #if DEBUG
        // A UI test begins without a Mac.
        if asked("-fresh") { try? FileManager.default.removeItem(at: folder) }
        #endif
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700, .protectionKey: FileProtectionType.complete])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
        return folder
    }()
    private static var file: URL { folder.appendingPathComponent("mac.json") }

    /// The folder for the copy of the boards.
    @objc var copyFolder: String {
        let copy = Self.folder.appendingPathComponent("Copy")
        try? FileManager.default.createDirectory(at: copy, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700, .protectionKey: FileProtectionType.complete])
        return copy.path
    }

    private func reads() {
        guard !isRead else { return }
        do {
            kept = try JSONDecoder().decode(Kept.self, from: Data(contentsOf: Self.file))
            isRead = true
        } catch CocoaError.fileReadNoSuchFile { isRead = true } catch is DecodingError { isRead = true } catch {}
    }

    private func save() {
        guard let kept else { try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent("Copy")); try? FileManager.default.removeItem(at: Self.file); return }
        do { try JSONEncoder().encode(kept).write(to: Self.file, options: [.atomic, .completeFileProtection]) } catch { trouble = "This iPhone can't save which Mac is yours." }
    }

    @objc var isPaired: Bool { reads(); return kept != nil }

    @objc var state: Data {
        reads()
        let relays = (kept?.relays ?? []).map(\.description).joined(separator: ", ")
        let state = State(paired: kept != nil, name: kept?.name ?? "", on: on, way: way, pairing: pairing != nil, relays: relays, trouble: trouble)
        return (try? JSONEncoder().encode(state)) ?? Data()
    }

    // MARK: The connection

    @objc func wake() { isAwake = true; begins() }
    /// iOS takes the socket away from an app that isn't on the screen.
    @objc func sleep() {
        isAwake = false
        ends()
    }

    private func ends() {
        turn += 1
        link?.stop()
        (link, on, way) = (nil, false, "")
    }

    private func begins() {
        reads()
        guard isAwake, link == nil else { return }
        turn += 1
        let mine = turn
        let tell: (PhoneEvent) -> Void = { [weak self] event in DispatchQueue.main.async { if let self, self.turn == mine { self.hears(event) } } }
        let name = UIDevice.current.name
        if let one = pairing, let offer { link = PhoneLink(key: one.key, name: name, offer: offer, tell: tell) }
        else if let one = kept { link = PhoneLink(key: one.key, name: name, mac: one.mac, relays: one.relays, home: one.home, tell: tell) }
    }

    private func hears(_ event: PhoneEvent) {
        switch event {
        case .connected(let mac):
            on = true
            trouble = ""
            if !mac.isEmpty, kept?.name != mac { kept?.name = mac; save() }
            if way.isEmpty { way = "Connected" }
        case .gone: (on, way) = (false, "")
        case .path(_, let isRelay): way = isRelay ? "Connected through a relay" : "Connected directly"
        case .home(let home):
            guard kept?.home != home else { return }
            kept?.home = home
            save()
            return
        case .message(_, let message):
            if message.starts(with: Data("0 ".utf8)) { return heardOfRelays(Data(message.dropFirst(2))) }
            heard?(message)
            return
        case .paired(let mac):
            guard var one = pairing else { return }
            if !mac.isEmpty { one.name = mac }
            // The boards of another Mac are nothing to this one.
            try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent("Copy"))
            (kept, pairing, offer, trouble) = (one, nil, nil, "")
            save()
            ends()
            begins()
            other?()
            return
        case .removed:
            forgets()
            trouble = "Your Mac disconnected this iPhone."
            other?()
            return
        }
        changed?()
    }

    /// The Mac's user changed them. The connection there is goes on, and the next one takes these.
    private func heardOfRelays(_ line: Data) {
        struct Told: Decodable { let relays: [String] }
        guard let told = try? JSONDecoder().decode(Told.self, from: line) else { return }
        let relays = told.relays.compactMap { Address($0) }
        guard !relays.isEmpty, relays != kept?.relays else { return }
        kept?.relays = Array(relays.prefix(8))
        save()
        ends()
        begins()
        changed?()
    }

    @objc func send(_ line: Data) { link?.send(line, .small) }

    // MARK: What the user wants

    private var offer: PairingOffer?

    /// A link may come from anywhere, a web page too, so the user is asked first. What they paste in Settings they mean.
    @objc func asks(_ text: String, over screen: UIViewController) {
        guard let offer = PairingOffer(url: text) else { open(text); return }
        reads()
        let name = offer.name.isEmpty ? "this Mac" : "“\(offer.name.prefix(60))”"
        let loses = kept.map { $0.mac == offer.mac ? "" : " It takes the place of “\($0.name)”." } ?? ""
        let ask = UIAlertController(title: "Connect to \(name)?", message: "Only if you just scanned the code in Clawban on your own Mac.\(loses)", preferredStyle: .alert)
        ask.addAction(UIAlertAction(title: "Cancel", style: .cancel))
        ask.addAction(UIAlertAction(title: "Connect", style: .default) { [weak self] _ in self?.open(text) })
        (screen.presentedViewController ?? screen).present(ask, animated: true)
    }

    /// What is in the code, which iOS's camera opens as a link. False when it is another one of the app's links.
    @discardableResult @objc func open(_ text: String) -> Bool {
        guard text.hasPrefix("clawban://link") else { return false }
        guard let offer = PairingOffer(url: text) else { trouble = "That isn't the code of a Mac."; changed?(); return true }
        reads()
        // The Mac knows a phone by its key, so this one keeps the one it has.
        pairing = Kept(key: kept?.key ?? MacLink.newKey(), mac: offer.mac, name: offer.name, relays: offer.relays, home: [])
        self.offer = offer
        trouble = ""
        ends()
        begins()
        let mine = turn
        DispatchQueue.main.asyncAfter(deadline: .now() + 120) { [weak self] in
            guard let self, self.pairing != nil, self.offer == offer, self.turn >= mine else { return }
            (self.pairing, self.offer) = (nil, nil)
            self.trouble = "Your Mac didn't answer. Press Pair an iPhone there again, and scan the new code."
            self.ends()
            self.begins()
            self.changed?()
        }
        changed?()
        return true
    }

    /// `ios/mac.blood` says it: `pair`, `relays` or `forget`, and what goes with it.
    @objc func wants(_ line: String) {
        let parts = line.split(separator: " ", maxSplits: 1).map(String.init)
        switch parts.first {
        case "pair":
            if !open(parts.count > 1 ? parts[1] : "") { trouble = "That isn't the code of a Mac."; changed?() }
        case "relays":
            let relays = (parts.count > 1 ? parts[1] : "").split(separator: ",").compactMap { Address(String($0)) }
            guard !relays.isEmpty, kept != nil else { return }
            kept?.relays = relays
            save()
            ends()
            begins()
            changed?()
        case "forget":
            forgets()
            other?()
        default: break
        }
    }

    private func forgets() {
        ends()
        (kept, pairing, offer, trouble) = (nil, nil, nil, "")
        save()
    }
}
