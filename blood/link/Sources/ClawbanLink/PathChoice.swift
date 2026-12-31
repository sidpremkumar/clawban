import Foundation

/**
 * PathChoice — whether a direct path to the Mac is worth moving to.
 *
 * It used to be enough that one answered: direct had to be faster than
 * through a relay. On 2026-12-29 a laptop working through the relay at 38 ms
 * reconnected, found the direct path open, moved to it, and spent the rest of
 * the session at 185 ms: the two networks reach each other by a long way
 * round, and each reaches the relay by a short one. So both are timed first.
 */
public struct PathChoice: Sendable {
    /** Round trips on the path in use, newest last (ms). */
    private var current: [Int] = []
    static let window = 20
    static let enough = 3

    public init() {}

    public mutating func noteCurrent(rttMs: Int) {
        current.append(max(0, rttMs))
        if current.count > Self.window { current.removeFirst() }
    }

    /** The path in use is a different one now. */
    public mutating func pathChanged() { current = [] }

    /** Best recent round trip on the path in use; nil until there are enough to say. */
    public var currentMs: Int? { current.count >= Self.enough ? current.min() : nil }

    /**
     * Whether to move to a path with these round trips. nil = keep measuring.
     * `final`: no more are coming, so decide. A little slower is still worth
     * it: nothing in between to share, fill up or fail.
     */
    public func shouldMove(to candidate: [Int], final: Bool) -> Bool? {
        guard let best = candidate.min() else { return final ? false : nil }
        guard final || candidate.count >= Self.enough else { return nil }
        // A path in use that has not answered three times by the end is no path to stay on.
        guard let currentMs else { return final ? true : nil }
        return Double(best) <= Double(currentMs) * 1.2 + 5
    }
}
