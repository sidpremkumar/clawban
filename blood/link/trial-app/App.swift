// How often an iPhone gets a direct way to a Mac, and how long that takes. It connects again and again, and counts.
import ClawbanLink
import Network
import SwiftUI
import UIKit

@main struct TrialApp: App {
    @StateObject private var trial = Trial()
    @Environment(\.scenePhase) private var phase
    var body: some Scene {
        WindowGroup {
            TrialView(trial: trial)
                .onOpenURL { trial.pair($0.absoluteString) }
                .onChange(of: phase) { if phase == .background { trial.stop() } }
        }
    }
}

/// One connection, from the first word to its end.
struct Try: Codable, Identifiable {
    var id = UUID()
    var at = Date()
    var network: String
    var connected: Double? = nil, direct: Double? = nil, relayMs: Int? = nil, directMs: Int? = nil, pageMs: Int? = nil
    var words: String {
        guard let connected else { return "not connected" }
        var out = String(format: "connected in %.1f s", connected)
        if let relayMs { out += ", \(relayMs) ms by relay" }
        out += direct.map { String(format: "\ndirect after %.1f s", $0) } ?? "\nstayed on the relay"
        if let directMs { out += ", \(directMs) ms" }
        if let pageMs { out += "\n1 MB in \(pageMs) ms" }
        return out
    }
}

private struct Kept: Codable { var key = MacLink.newKey(), mac: Data?, name = "", relays: [Address] = [], tries: [Try] = [] }

@MainActor final class Trial: ObservableObject {
    @Published private(set) var says = ""
    @Published private(set) var network = "?"
    @Published private(set) var isRunning = false
    @Published private var kept: Kept
    private var link: PhoneLink?
    private var run: Task<Void, Never>?
    private var current: Try?
    private var began = Date()
    private var isRelay = true
    private var sent: [String: Date] = [:]
    private var pageAt = Date()
    private let monitor = NWPathMonitor()
    private let file = URL.applicationSupportDirectory.appendingPathComponent("trial.json")
    static let seconds = 20.0

    init() {
        let file = URL.applicationSupportDirectory.appendingPathComponent("trial.json")
        kept = (try? JSONDecoder().decode(Kept.self, from: Data(contentsOf: file))) ?? Kept()
        monitor.pathUpdateHandler = { path in
            let name = path.usesInterfaceType(.wifi) ? "Wi-Fi" : path.usesInterfaceType(.cellular) ? "Cellular" : path.status == .satisfied ? "Other" : "None"
            Task { @MainActor in self.network = name }
        }
        monitor.start(queue: .main)
    }

    var mac: String? { kept.mac == nil ? nil : kept.name }
    var tries: [Try] { kept.tries.reversed() }
    var sums: [(network: String, all: Int, connected: Int, direct: Int)] {
        Dictionary(grouping: kept.tries, by: \.network).sorted { $0.key < $1.key }.map { ($0.key, $0.value.count, $0.value.filter { $0.connected != nil }.count, $0.value.filter { $0.direct != nil }.count) }
    }
    var report: String {
        sums.map { "\($0.network): \($0.direct) of \($0.connected) connections went direct (\($0.all) tries)" }.joined(separator: "\n")
            + "\n\n" + tries.map { "\($0.at.formatted(date: .numeric, time: .shortened)) \($0.network): " + $0.words.replacingOccurrences(of: "\n", with: "; ") }.joined(separator: "\n")
    }

    private func save() {
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(kept).write(to: file, options: [.atomic, .completeFileProtection])
    }
    func clear() { kept.tries = []; save() }

    func pair(_ url: String) {
        stop()
        guard let offer = PairingOffer(url: url.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "clawban-trial://", with: "clawban://")) else { says = "That is no code of trial.sh's."; return }
        says = "Pairing…"
        link = PhoneLink(key: kept.key, name: UIDevice.current.name, offer: offer) { event in
            guard case .paired(let mac) = event else { return }
            Task { @MainActor in
                (self.kept.mac, self.kept.name, self.kept.relays, self.says, self.link) = (offer.mac, mac, offer.relays, "", nil)
                self.save()
                self.start()
            }
        }
        if link == nil { says = "iOS gave no socket." }
    }

    func start() {
        guard !isRunning, let mac = kept.mac else { return }
        (isRunning, says) = (true, "")
        UIApplication.shared.isIdleTimerDisabled = true
        run = Task {
            while !Task.isCancelled {
                await once(mac)
                try? await Task.sleep(for: .seconds(2))
            }
        }
    }

    func stop() {
        run?.cancel()
        link?.stop()
        (run, link, isRunning) = (nil, nil, false)
        UIApplication.shared.isIdleTimerDisabled = false
    }

    private func once(_ mac: Data) async {
        let mine = Try(network: network)
        (current, began, isRelay, sent) = (mine, Date(), true, [:])
        // As a stranger each time: with the Mac's address at home it would need no punch.
        link = PhoneLink(key: kept.key, name: UIDevice.current.name, mac: mac, relays: kept.relays, home: []) { event in Task { @MainActor in self.heard(event, mine.id) } }
        var n = 0, asked = false
        while !Task.isCancelled, Date().timeIntervalSince(began) < Self.seconds {
            try? await Task.sleep(for: .milliseconds(200))
            n += 1
            let word = "\(isRelay ? "relay" : "direct") \(n)"
            sent[word] = Date()
            link?.send(Data(word.utf8), .small)
            if !asked, Date().timeIntervalSince(began) > Self.seconds - 5, current?.connected != nil { asked = true; pageAt = Date(); link?.send(Data("page 1000000".utf8), .small) }
        }
        link?.stop()
        link = nil
        // One that was cut short, or changed networks, says nothing.
        guard !Task.isCancelled, let done = current, done.network == network else { return }
        kept.tries.append(done)
        kept.tries = kept.tries.suffix(500)
        save()
    }

    private func heard(_ event: PhoneEvent, _ id: UUID) {
        guard current?.id == id else { return }
        let took = Date().timeIntervalSince(began)
        switch event {
        case .connected: if current?.connected == nil { current?.connected = took }
        case .path(_, let relay): isRelay = relay; if !relay, current?.direct == nil { current?.direct = took }
        case .message(.large, _): current?.pageMs = Int(Date().timeIntervalSince(pageAt) * 1000)
        case .message(.small, let data):
            let word = String(decoding: data, as: UTF8.self)
            guard let at = sent.removeValue(forKey: word) else { return }
            let ms = Int(Date().timeIntervalSince(at) * 1000)
            let (relay, direct) = (current?.relayMs, current?.directMs)
            if word.hasPrefix("relay") { current?.relayMs = min(relay ?? ms, ms) } else { current?.directMs = min(direct ?? ms, ms) }
        case .removed: stop(); kept.mac = nil; says = "The Mac no longer knows this iPhone."
        case .gone, .home, .paired, .message: break
        }
    }
    var now: String { current.map { $0.words } ?? "" }
}

struct TrialView: View {
    @ObservedObject var trial: Trial
    var body: some View {
        NavigationStack {
            List {
                Section("Mac") {
                    if let mac = trial.mac { LabeledContent("Paired with", value: mac) } else { Text("On your Mac, run trial.sh mac, then point this iPhone's Camera at the code.") }
                    PasteButton(payloadType: String.self) { if let one = $0.first { Task { @MainActor in trial.pair(one) } } }
                    if !trial.says.isEmpty { Text(trial.says).foregroundStyle(.secondary) }
                }
                if trial.mac != nil {
                    Section("Now, on \(trial.network)") {
                        if trial.isRunning { TimelineView(.periodic(from: .now, by: 0.5)) { _ in Text(trial.now).monospacedDigit() } }
                        Button(trial.isRunning ? "Stop" : "Start") { trial.isRunning ? trial.stop() : trial.start() }
                    }
                }
                if !trial.sums.isEmpty {
                    Section("Went direct") {
                        ForEach(trial.sums, id: \.network) { one in LabeledContent(one.network, value: "\(one.direct) of \(one.connected)") }
                        ShareLink("Share the results", item: trial.report)
                        Button("Clear", role: .destructive) { trial.clear() }
                    }
                    Section("Each try") { ForEach(trial.tries) { one in VStack(alignment: .leading) { Text(one.network + ", " + one.at.formatted(date: .omitted, time: .shortened)).font(.caption).foregroundStyle(.secondary); Text(one.words).font(.callout).monospacedDigit() } } }
                }
            }
            .navigationTitle("Link Trial")
        }
    }
}
