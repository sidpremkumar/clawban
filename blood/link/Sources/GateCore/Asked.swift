import Foundation

/// What a phone sends: a number of its own, a space, and a whole line for the engine. The answer has the same number before the engine's
/// line. Number 0 is this program's own word to the phone.
public struct Asked: Equatable {
    public let number: UInt64
    /// Written anew from what was understood, so that the engine can't read it another way than this did.
    public let line: Data
    /// It waits for news, so it may take this many seconds longer.
    public let waits: Double

    /// Only a look at a page and the wait for news go on to the engine, which looks once more at which pages a phone may read. This
    /// program's own calls over the same socket are no phone's to make.
    public init?(_ message: Data) {
        guard message.count < 100_000, let space = message.prefix(21).firstIndex(of: 32),
            let number = UInt64(String(decoding: message[..<space], as: UTF8.self)), number > 0,
            let all = try? JSONSerialization.jsonObject(with: Data(message[(space + 1)...])) as? [String: Any], Set(all.keys) == ["v", "call"],
            all["v"] as? Int == 1, let call = all["call"] as? [String: Any], call.count == 1, let (kind, what) = call.first else { return nil }
        switch kind {
        case "Read": waits = 0
        case "News":
            guard let ms = (what as? [String: Any])?["wait_ms"] as? Double, ms >= 0, ms <= Self.longest * 1000 else { return nil }
            waits = ms / 1000
        default: return nil
        }
        guard let words = try? JSONSerialization.data(withJSONObject: call, options: [.withoutEscapingSlashes]) else { return nil }
        self.number = number
        line = Data(#"{"v":1,"call":"#.utf8) + words + Data("}".utf8)
    }

    public static let longest = 60.0
    public func answer(_ line: Data) -> Data { Data("\(number) ".utf8) + line }
    /// Blood writes what a variant holds without a name under "0". `kind` is one of the engine's `RefusedKind`. After `Away` the phone asks again a little later.
    public func refused(_ why: String, _ kind: String) -> Data {
        answer((try? JSONSerialization.data(withJSONObject: ["v": 1, "reply": ["Refused": ["0": ["why": why, "kind": kind]]]])) ?? Data())
    }
}
