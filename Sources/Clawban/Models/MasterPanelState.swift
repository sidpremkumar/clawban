import Foundation

/// The master panel's tabs.
enum MasterPanelTab: String, Codable, CaseIterable {
    case chat = "Chat", minion = "Minion", canvas = "Canvas"
}

/// How a board's master panel was left: open or closed, which tab, how wide. Each board has its own.
struct MasterPanelState: Codable, Equatable {
    var isOpen = false
    var tab: MasterPanelTab = .chat
    /// The width the user dragged it to; nil until they do (the default width applies).
    var width: Double?
}

/// Where each board's master panel state is saved: one JSON dictionary (board id to state) in UserDefaults.
/// Not in store.json, so opening a panel doesn't count as a change to the boards.
enum MasterPanelStates {
    static let key = "masterPanelStates"

    static func load(from defaults: UserDefaults) -> [UUID: MasterPanelState] {
        guard let raw = defaults.data(forKey: key),
              let decoded = try? JSONDecoder().decode([String: MasterPanelState].self, from: raw) else { return [:] }
        var states: [UUID: MasterPanelState] = [:]
        for (id, state) in decoded { if let uuid = UUID(uuidString: id) { states[uuid] = state } }
        return states
    }

    /// Saves `states`, leaving out boards whose panel is as a new board's would be.
    static func save(_ states: [UUID: MasterPanelState], to defaults: UserDefaults) {
        var out: [String: MasterPanelState] = [:]
        for (id, state) in states where state != MasterPanelState() { out[id.uuidString] = state }
        if out.isEmpty { defaults.removeObject(forKey: key); return }
        if let raw = try? JSONEncoder().encode(out) { defaults.set(raw, forKey: key) }
    }
}
