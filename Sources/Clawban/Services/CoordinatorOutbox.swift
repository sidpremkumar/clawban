import Foundation

/// The `[Clawban]` lines waiting to go to coordinator threads (captains, minions, mission mates), batched into one
/// message per thread. A send that fails is tried again with a growing wait; after `maxAttempts` failed sends the
/// batch is kept as a dead letter, never thrown away, so the user can see it and send it again.
///
/// A value type with no clock: `AgentMonitor` passes the time in and does the sending. `AgentMonitor` also saves
/// `snapshot` to disk after each change (`save(_:to:)`) and reads it back at launch (`load(from:)`), so quitting or
/// updating Clawban loses neither a waiting batch nor a dead letter.
struct CoordinatorOutbox: Sendable {
    /// One message for one thread: its lines, and how its sends have gone.
    struct Batch: Identifiable, Equatable, Codable, Sendable {
        let id: UUID
        var threadID: String
        var lines: [String]
        /// Optional card provenance aligned 1-to-1 with `lines` (nil when no line is card-bound; older snapshots omit it).
        var lineCardIDs: [UUID?]? = nil
        /// The `PREventLog` entries its lines are about.
        var prEventIDs: [UUID] = []
        /// Sends that failed since it was queued (or since the user retried it as a dead letter).
        var attempts = 0
        /// Every send that failed, ever; never reset. Above zero, the thread may already have these lines (a send
        /// that timed out can still have arrived), so the message is marked `retriedNote`.
        var failedSends = 0
        /// Times it was held back without a send: the thread couldn't take a message then.
        var deferrals = 0
        var firstFailedAt: Date?
        var lastFailedAt: Date?
        var lastError: String?
        /// When it may be sent again. nil for a batch that hasn't failed, and for a dead letter.
        var nextAttemptAt: Date?
    }

    /// What a failed send did to its batch.
    enum Failure: Equatable, Sendable {
        /// Waiting to be sent again at this time.
        case retry(at: Date)
        /// Out of attempts: kept as a dead letter.
        case deadLettered
        /// The batch is gone (its thread was dropped while the send was in flight).
        case gone
    }

    /// A batch is sent at most this many times before it becomes a dead letter.
    static let maxAttempts = 5
    /// Maximum number of dead-letter batches retained; oldest entries are evicted once exceeded.
    static let maxDeadLetters = 100
    /// The wait after the first failed send; it doubles after each further one.
    static let firstRetryDelay: TimeInterval = 30
    /// No wait between two sends is longer than this.
    static let maxRetryDelay: TimeInterval = 5 * 60
    /// The wait after a batch was held back without a send (`deferred`). Fixed: it costs no attempt.
    static let deferDelay: TimeInterval = 60
    /// The first line of a message whose earlier send failed. Starts with "[Clawban]" like every event line.
    static let retriedNote = "[Clawban] (retried) An earlier send of the lines below failed or timed out, so some "
        + "may have reached you already. Don't act on a line twice."

    /// How long to wait after the `attempts`-th failed send: 30s, 60s, 2m, 4m, then never more than 5m.
    static func retryDelay(afterAttempts attempts: Int) -> TimeInterval {
        let doublings = min(max(attempts - 1, 0), 16)
        return min(firstRetryDelay * pow(2, Double(doublings)), maxRetryDelay)
    }

    /// Lines not yet in a batch, with the PR events they are about.
    struct Pending: Equatable, Codable, Sendable {
        var lines: [String] = []
        /// Optional card provenance aligned 1-to-1 with `lines` (nil when no line is card-bound).
        var lineCardIDs: [UUID?]? = nil
        var prEventIDs: [UUID] = []
    }

    /// Lines not yet in a batch, by thread, in the order they were queued.
    private(set) var pending: [String: Pending] = [:]
    /// Batches whose send failed and that wait for their next attempt. At most one per thread.
    private(set) var retrying: [Batch] = []
    /// Batches being sent right now. At most one per thread.
    private(set) var inFlight: [Batch] = []
    /// Batches that failed `maxAttempts` times, oldest first.
    private(set) var deadLetters: [Batch] = []

    var hasPending: Bool { pending.contains { !$0.value.lines.isEmpty } }

    /// When the earliest waiting batch may be sent again; nil when none waits.
    var nextRetryAt: Date? { retrying.compactMap(\.nextAttemptAt).min() }

    /// Every thread something is queued, waiting, in flight or dead-lettered for.
    var threadIDs: Set<String> {
        Set(pending.keys).union((retrying + inFlight + deadLetters).map(\.threadID))
    }

    /// Whether anything for `threadID` still waits to go out or is going out. Dead letters don't count: nothing
    /// sends them until the user asks.
    func hasLive(for threadID: String) -> Bool {
        !(pending[threadID]?.lines.isEmpty ?? true)
            || retrying.contains { $0.threadID == threadID }
            || inFlight.contains { $0.threadID == threadID }
    }

    /// Queues `line` for `threadID`. `prEventIDs` are the `PREventLog` entries the line is about: they are bound
    /// here, so each batch settles exactly the events whose lines it carries, whatever else is queued by then.
    /// `cardID` records optional card provenance so toggling hands-off ON can suppress ONLY that card's queued lines.
    mutating func enqueue(_ line: String, for threadID: String, prEventIDs: [UUID] = [], cardID: UUID? = nil) {
        enqueue([line], for: threadID, prEventIDs: prEventIDs, cardID: cardID)
    }

    mutating func enqueue(_ lines: [String], for threadID: String, prEventIDs: [UUID] = [], cardID: UUID? = nil) {
        guard !lines.isEmpty else { return }
        var entry = pending[threadID, default: Pending()]
        let existingCount = entry.lines.count
        entry.lines += lines
        entry.prEventIDs += prEventIDs
        if cardID != nil || entry.lineCardIDs != nil {
            var ids = Self.alignedCardIDs(entry.lineCardIDs, count: existingCount)
            ids += Array(repeating: cardID, count: lines.count)
            entry.lineCardIDs = ids
        }
        pending[threadID] = entry
    }

    /// Returns a `[UUID?]` of exact length `count`, padding or truncating safely if an older/partial list was loaded.
    static func alignedCardIDs(_ raw: [UUID?]?, count: Int) -> [UUID?] {
        guard let raw else { return Array(repeating: nil, count: count) }
        if raw.count == count { return raw }
        if raw.count < count { return raw + Array(repeating: nil, count: count - raw.count) }
        return Array(raw.prefix(count))
    }

    private static func combinedCardIDs(_ first: [UUID?]?, firstCount: Int, _ second: [UUID?]?, secondCount: Int) -> [UUID?]? {
        guard first != nil || second != nil else { return nil }
        let merged = alignedCardIDs(first, count: firstCount) + alignedCardIDs(second, count: secondCount)
        return merged.contains(where: { $0 != nil }) ? merged : nil
    }

    /// The batches to send now, one per thread, moved to `inFlight`. A thread's new lines go out with its waiting
    /// batch once that batch is due, never ahead of it, so the thread reads its events in the order they happened.
    mutating func takeDue(now: Date) -> [Batch] {
        var due: [Batch] = []
        var waiting: [Batch] = []
        for batch in retrying {
            if let at = batch.nextAttemptAt, at > now { waiting.append(batch) } else { due.append(batch) }
        }
        retrying = waiting
        let busy = Set(waiting.map(\.threadID) + inFlight.map(\.threadID))
        for (thread, fresh) in pending.sorted(by: { $0.key < $1.key }) where !fresh.lines.isEmpty && !busy.contains(thread) {
            pending[thread] = nil
            if let i = due.firstIndex(where: { $0.threadID == thread }) {
                let existingCount = due[i].lines.count
                due[i].lines += fresh.lines
                due[i].lineCardIDs = Self.combinedCardIDs(due[i].lineCardIDs, firstCount: existingCount,
                                                          fresh.lineCardIDs, secondCount: fresh.lines.count)
                due[i].prEventIDs += fresh.prEventIDs
            } else {
                due.append(Batch(id: UUID(), threadID: thread, lines: fresh.lines,
                                 lineCardIDs: fresh.lineCardIDs, prEventIDs: fresh.prEventIDs))
            }
        }
        pending = pending.filter { !$0.value.lines.isEmpty }
        for i in due.indices { due[i].nextAttemptAt = nil }
        inFlight += due
        return due
    }

    /// The send of batch `id` worked: it's done.
    mutating func succeeded(_ id: UUID) {
        inFlight.removeAll { $0.id == id }
    }

    /// The send of batch `id` failed: it waits for its next attempt, or becomes a dead letter after `maxAttempts`.
    @discardableResult
    mutating func failed(_ id: UUID, error: String, now: Date) -> Failure {
        guard let i = inFlight.firstIndex(where: { $0.id == id }) else { return .gone }
        var batch = inFlight.remove(at: i)
        batch.attempts += 1
        batch.failedSends += 1
        batch.firstFailedAt = batch.firstFailedAt ?? now
        batch.lastFailedAt = now
        batch.lastError = error
        if batch.attempts >= Self.maxAttempts {
            batch.nextAttemptAt = nil
            deadLetters.append(batch)
            trimDeadLetters()
            return .deadLettered
        }
        let at = now.addingTimeInterval(Self.retryDelay(afterAttempts: batch.attempts))
        batch.nextAttemptAt = at
        retrying.append(batch)
        return .retry(at: at)
    }

    /// Batch `id` wasn't sent, because its thread can't take a message now (T3 is down or restarting, a Rex pane
    /// is busy or waits on the user): it goes back in line for `deferDelay` and keeps its attempts, so a thread
    /// that is merely busy never becomes a dead letter. Returns when it is tried again, nil if the batch is gone.
    @discardableResult
    mutating func deferred(_ id: UUID, reason: String, now: Date) -> Date? {
        guard let i = inFlight.firstIndex(where: { $0.id == id }) else { return nil }
        var batch = inFlight.remove(at: i)
        batch.deferrals += 1
        batch.lastError = reason
        let at = now.addingTimeInterval(Self.deferDelay)
        batch.nextAttemptAt = at
        retrying.append(batch)
        return at
    }

    /// Puts the dead letters for `threadIDs` back in line with a fresh set of attempts, due now. A thread's dead
    /// letters become one batch, oldest lines first. Returns how many dead letters were revived.
    @discardableResult
    mutating func retryDeadLetters(for threadIDs: Set<String>, now: Date) -> Int {
        let revived = deadLetters.filter { threadIDs.contains($0.threadID) }
        guard !revived.isEmpty else { return 0 }
        deadLetters.removeAll { threadIDs.contains($0.threadID) }
        for dead in revived {
            if let i = retrying.firstIndex(where: { $0.threadID == dead.threadID }) {
                // Older than what waits: its lines go first.
                let existingCount = retrying[i].lines.count
                retrying[i].lines = dead.lines + retrying[i].lines
                retrying[i].lineCardIDs = Self.combinedCardIDs(dead.lineCardIDs, firstCount: dead.lines.count,
                                                               retrying[i].lineCardIDs, secondCount: existingCount)
                retrying[i].prEventIDs = dead.prEventIDs + retrying[i].prEventIDs
                retrying[i].failedSends += dead.failedSends
                retrying[i].attempts = 0
                retrying[i].nextAttemptAt = now
            } else {
                var batch = dead
                batch.attempts = 0
                batch.nextAttemptAt = now
                retrying.append(batch)
            }
        }
        return revived.count
    }

    /// Forgets everything for `threadID` (its board was completed, or its thread was settled). Returns the PR events
    /// that were riding in its batches. A send already in flight still finishes; its result is ignored.
    @discardableResult
    mutating func drop(threadID: String) -> [UUID] {
        let gone = (retrying + inFlight + deadLetters).filter { $0.threadID == threadID }
        let unsent = pending[threadID]?.prEventIDs ?? []
        pending[threadID] = nil
        retrying.removeAll { $0.threadID == threadID }
        inFlight.removeAll { $0.threadID == threadID }
        deadLetters.removeAll { $0.threadID == threadID }
        return gone.flatMap(\.prEventIDs) + unsent
    }

    /// Drops ONLY lines tagged with `cardID` from `pending` and `retrying` (leaving unrelated cards' lines intact).
    /// Returns the number of lines suppressed and any PR event IDs from batches that became completely empty.
    @discardableResult
    mutating func drop(cardID: UUID) -> (removedLines: Int, droppedPREvents: [UUID]) {
        var removed = 0
        var droppedEvents: [UUID] = []

        for thread in Array(pending.keys) {
            guard var entry = pending[thread], let ids = entry.lineCardIDs else { continue }
            let aligned = Self.alignedCardIDs(ids, count: entry.lines.count)
            var keptLines: [String] = []
            var keptIDs: [UUID?] = []
            for (line, cid) in zip(entry.lines, aligned) {
                if cid == cardID {
                    removed += 1
                } else {
                    keptLines.append(line)
                    keptIDs.append(cid)
                }
            }
            if keptLines.isEmpty {
                droppedEvents += entry.prEventIDs
                pending[thread] = nil
            } else if keptLines.count != entry.lines.count {
                entry.lines = keptLines
                entry.lineCardIDs = keptIDs.contains(where: { $0 != nil }) ? keptIDs : nil
                pending[thread] = entry
            }
        }

        var nextRetrying: [Batch] = []
        for var batch in retrying {
            guard let ids = batch.lineCardIDs else {
                nextRetrying.append(batch)
                continue
            }
            let aligned = Self.alignedCardIDs(ids, count: batch.lines.count)
            var keptLines: [String] = []
            var keptIDs: [UUID?] = []
            for (line, cid) in zip(batch.lines, aligned) {
                if cid == cardID {
                    removed += 1
                } else {
                    keptLines.append(line)
                    keptIDs.append(cid)
                }
            }
            if keptLines.isEmpty {
                droppedEvents += batch.prEventIDs
            } else {
                batch.lines = keptLines
                batch.lineCardIDs = keptIDs.contains(where: { $0 != nil }) ? keptIDs : nil
                nextRetrying.append(batch)
            }
        }
        retrying = nextRetrying
        return (removed, droppedEvents)
    }

    /// Re-addresses everything queued, waiting or dead-lettered for thread `old` to thread `new` (a coordinator
    /// handed over to a fresh thread). Order is kept: `old`'s lines go ahead of what `new` already has waiting.
    /// A send already in flight to `old` is left to finish there.
    mutating func move(from old: String, to new: String) {
        guard old != new else { return }
        if let fresh = pending.removeValue(forKey: old) {
            let existing = pending[new] ?? Pending()
            pending[new] = Pending(
                lines: fresh.lines + existing.lines,
                lineCardIDs: Self.combinedCardIDs(fresh.lineCardIDs, firstCount: fresh.lines.count,
                                                  existing.lineCardIDs, secondCount: existing.lines.count),
                prEventIDs: fresh.prEventIDs + existing.prEventIDs
            )
        }
        if let i = retrying.firstIndex(where: { $0.threadID == old }) {
            var moved = retrying.remove(at: i)
            if let j = retrying.firstIndex(where: { $0.threadID == new }) {
                let existingCount = retrying[j].lines.count
                retrying[j].lines = moved.lines + retrying[j].lines
                retrying[j].lineCardIDs = Self.combinedCardIDs(moved.lineCardIDs, firstCount: moved.lines.count,
                                                               retrying[j].lineCardIDs, secondCount: existingCount)
                retrying[j].prEventIDs = moved.prEventIDs + retrying[j].prEventIDs
                retrying[j].failedSends += moved.failedSends
                retrying[j].nextAttemptAt = [retrying[j].nextAttemptAt, moved.nextAttemptAt].compactMap { $0 }.min()
            } else {
                moved.threadID = new
                retrying.append(moved)
            }
        }
        for i in deadLetters.indices where deadLetters[i].threadID == old { deadLetters[i].threadID = new }
    }

    // MARK: On disk

    /// Everything that must outlive the app: unsent lines, waiting batches, dead letters.
    struct Snapshot: Equatable, Codable, Sendable {
        var pending: [String: Pending] = [:]
        var retrying: [Batch] = []
        var deadLetters: [Batch] = []

        var isEmpty: Bool { pending.isEmpty && retrying.isEmpty && deadLetters.isEmpty }
    }

    /// What to save. A batch whose send is in flight is saved as waiting, due at once, with one more failed send:
    /// if Clawban quits before the send answers, the next launch sends it again marked `retriedNote`, because the
    /// thread may already have it.
    var snapshot: Snapshot {
        let interrupted = inFlight.map { batch -> Batch in
            var b = batch
            b.failedSends += 1
            b.nextAttemptAt = nil
            return b
        }
        return Snapshot(pending: pending.filter { !$0.value.lines.isEmpty }, retrying: retrying + interrupted,
                        deadLetters: deadLetters)
    }

    init() {}

    init(snapshot: Snapshot) {
        pending = snapshot.pending
        retrying = snapshot.retrying
        deadLetters = snapshot.deadLetters
        trimDeadLetters()
    }

    /// Reads a saved outbox. nil when there is no file or it can't be read.
    static func load(from url: URL) -> CoordinatorOutbox? {
        guard let data = try? Data(contentsOf: url),
              let snapshot = try? JSONDecoder().decode(Snapshot.self, from: data) else { return nil }
        return CoordinatorOutbox(snapshot: snapshot)
    }

    /// Writes `snapshot` to `url` so that a reader sees the old file or the new one, never half of one: the bytes
    /// go to a new file beside it, readable by the user only (mode 0600), which then takes `url`'s place in one
    /// rename. The lines can quote PR titles and agent replies, so no other account may read them.
    static func save(_ snapshot: Snapshot, to url: URL) throws {
        let fm = FileManager.default
        try fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let data = try encoder.encode(snapshot)
        let temp = url.deletingLastPathComponent()
            .appendingPathComponent(".\(url.lastPathComponent).\(UUID().uuidString).tmp")
        guard fm.createFile(atPath: temp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        guard rename(temp.path, url.path) == 0 else {
            let code = errno
            try? fm.removeItem(at: temp)
            throw POSIXError(POSIXErrorCode(rawValue: code) ?? .EIO)
        }
    }

    /// Adds a dead letter as it would be after `maxAttempts` failed sends (demo data and tests).
    mutating func addDeadLetter(threadID: String, lines: [String], error: String, failedAt: Date) {
        deadLetters.append(Batch(id: UUID(), threadID: threadID, lines: lines, attempts: Self.maxAttempts,
                                 failedSends: Self.maxAttempts,
                                 firstFailedAt: failedAt, lastFailedAt: failedAt, lastError: error))
        trimDeadLetters()
    }

    private mutating func trimDeadLetters() {
        if deadLetters.count > Self.maxDeadLetters {
            deadLetters.removeFirst(deadLetters.count - Self.maxDeadLetters)
        }
    }
}
