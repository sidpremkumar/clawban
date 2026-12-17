import Foundation

/// Fields in `store.json` that this build doesn't know, kept so saving doesn't erase them.
///
/// Every build shares one store file. Without this, a build older than the data (a dev build of an earlier branch,
/// or a release from before a feature) decodes the file, silently drops keys it has no field for, and writes the
/// file back without them: running it once erased every board's missions. Now the store remembers the keys it
/// couldn't read and puts them back when it saves.
///
/// Covered: keys at the top of the file, on each board and on each card (matched by `id`). A board or card deleted
/// here takes its unknown keys with it. Keys nested deeper (inside a column, say) are not covered.
struct UnknownStoreFields: @unchecked Sendable {
    /// Only ever holds values parsed by `JSONSerialization`, and is never changed after it is made.
    private(set) var top: [String: Any] = [:]
    private(set) var boards: [String: [String: Any]] = [:]
    private(set) var cards: [String: [String: Any]] = [:]

    var isEmpty: Bool { top.isEmpty && boards.isEmpty && cards.isEmpty }

    init() {}

    /// The keys in `raw` (the file as read) that are missing from `known` (what this build encodes after decoding
    /// it). A key this build understands survives the decode and re-encode, so whatever is missing is one it can't
    /// read.
    init(raw: Data, known: Data) {
        guard let file = Self.object(raw), let mine = Self.object(known) else { return }
        top = Self.missing(in: mine, from: file, skipping: ["boards", "cards"])
        boards = Self.missingByID(in: mine["boards"], from: file["boards"])
        cards = Self.missingByID(in: mine["cards"], from: file["cards"])
    }

    /// Fast path for launch: finds keys in `raw` not in the build's known coding key sets in one JSON pass,
    /// without re-encoding `AppData` or parsing a second JSON tree.
    init(raw: Data, knownTopKeys: Set<String>, knownBoardKeys: Set<String>, knownCardKeys: Set<String>) {
        guard let file = Self.object(raw) else { return }
        top = file.filter { !knownTopKeys.contains($0.key) }
        boards = Self.missingByID(knownKeys: knownBoardKeys, from: file["boards"])
        cards = Self.missingByID(knownKeys: knownCardKeys, from: file["cards"])
    }

    /// `encoded` (this build's encoding of the store) with the unknown keys put back. A key `encoded` already has
    /// is never replaced. Returns `encoded` unchanged when there is nothing to add or it can't be parsed.
    func merged(into encoded: Data) -> Data {
        guard !isEmpty, var out = Self.object(encoded) else { return encoded }
        for (key, value) in top where out[key] == nil { out[key] = value }
        out["boards"] = Self.restore(boards, into: out["boards"])
        out["cards"] = Self.restore(cards, into: out["cards"])
        guard let data = try? JSONSerialization.data(withJSONObject: out, options: [.prettyPrinted, .sortedKeys])
        else { return encoded }
        return data
    }

    // MARK: Helpers

    private static func object(_ data: Data) -> [String: Any]? {
        (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    private static func missing(in mine: [String: Any], from file: [String: Any], skipping: Set<String> = []) -> [String: Any] {
        file.filter { mine[$0.key] == nil && !skipping.contains($0.key) }
    }

    private static func missingByID(in mine: Any?, from file: Any?) -> [String: [String: Any]] {
        guard let fileItems = file as? [[String: Any]] else { return [:] }
        var known: [String: [String: Any]] = [:]
        for item in (mine as? [[String: Any]]) ?? [] {
            if let id = item["id"] as? String { known[id] = item }
        }
        var result: [String: [String: Any]] = [:]
        for item in fileItems {
            guard let id = item["id"] as? String, let mineItem = known[id] else { continue }
            let extra = missing(in: mineItem, from: item)
            if !extra.isEmpty { result[id] = extra }
        }
        return result
    }

    private static func missingByID(knownKeys: Set<String>, from file: Any?) -> [String: [String: Any]] {
        guard let fileItems = file as? [[String: Any]] else { return [:] }
        var result: [String: [String: Any]] = [:]
        for item in fileItems {
            guard let id = item["id"] as? String else { continue }
            var extra: [String: Any] = [:]
            for (k, v) in item where !knownKeys.contains(k) { extra[k] = v }
            if !extra.isEmpty { result[id] = extra }
        }
        return result
    }

    private static func restore(_ extras: [String: [String: Any]], into items: Any?) -> Any? {
        guard !extras.isEmpty, let list = items as? [[String: Any]] else { return items }
        return list.map { item -> [String: Any] in
            guard let id = item["id"] as? String, let extra = extras[id] else { return item }
            var item = item
            for (key, value) in extra where item[key] == nil { item[key] = value }
            return item
        }
    }
}
