import Foundation

/// Each board's horizontal scroll offset, so switching boards (which rebuilds the board view)
/// brings you back to where you were. Pure value logic; `BoardScrollStore` persists it.
struct BoardScrollOffsets: Equatable {
    var values: [UUID: Double] = [:]

    init(values: [UUID: Double] = [:]) { self.values = values }

    /// From the UserDefaults dictionary (board id string -> x). Bad keys / values are dropped.
    init(decoding raw: [String: Any]?) {
        for (key, value) in raw ?? [:] {
            guard let id = UUID(uuidString: key), let x = (value as? NSNumber)?.doubleValue,
                  x.isFinite, x > 0 else { continue }
            values[id] = x
        }
    }

    /// The UserDefaults form. Boards at the far left (0) aren't stored.
    func encoded() -> [String: Double] {
        var out: [String: Double] = [:]
        for (id, x) in values where x.isFinite && x > 0 { out[id.uuidString] = x }
        return out
    }

    /// The offset to scroll to for this content: never negative, never past the last column.
    static func clamp(_ x: Double, contentWidth: Double, viewportWidth: Double) -> Double {
        guard x.isFinite else { return 0 }
        return min(max(x, 0), max(0, contentWidth - viewportWidth))
    }

    /// Whether `x` is reachable yet: content that is still laying out is too narrow to scroll that far.
    static func isReachable(_ x: Double, contentWidth: Double, viewportWidth: Double) -> Bool {
        x <= max(0, contentWidth - viewportWidth) + 0.5
    }
}

/// The app-wide memory of `BoardScrollOffsets`, persisted in UserDefaults under `boardScrollX`.
/// Saves are coalesced: the first change starts one timer, and every change until it fires rides along,
/// so a scroll gesture costs at most one write (and one Task) per `saveDelay`, with the last position saved.
@MainActor
final class BoardScrollStore {
    static let shared = BoardScrollStore(defaults: AppDefaults.current)
    static let key = "boardScrollX"

    private let defaults: UserDefaults
    private let saveDelay: Duration
    private var offsets: BoardScrollOffsets
    private var pending: Task<Void, Never>?
    /// How many save timers were started (tests).
    private(set) var timersStarted = 0

    init(defaults: UserDefaults = .standard, saveDelay: Duration = .milliseconds(500)) {
        self.defaults = defaults
        self.saveDelay = saveDelay
        offsets = BoardScrollOffsets(decoding: defaults.dictionary(forKey: Self.key))
    }

    var hasPendingSave: Bool { pending != nil }

    func offset(for board: UUID) -> Double { offsets.values[board] ?? 0 }

    func set(_ x: Double, for board: UUID) {
        guard offsets.values[board] ?? 0 != x else { return }
        offsets.values[board] = x
        guard pending == nil else { return }
        timersStarted += 1
        pending = Task { [weak self, saveDelay] in
            try? await Task.sleep(for: saveDelay)
            guard !Task.isCancelled else { return }
            self?.flush()
        }
    }

    func flush() {
        pending?.cancel()
        pending = nil
        defaults.set(offsets.encoded(), forKey: Self.key)
    }
}
