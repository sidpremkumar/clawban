import Foundation

/// Messages of any size over datagrams that may get lost, twice, late or in another order. Each lane keeps its own order, and what a lower
/// lane has goes first, so that a large page never holds up a message.
///
/// It works as QUIC does: each datagram has a number that is never used again, the other side says which came, and what is missing goes out
/// again in a new one. How much may be on its way at once grows until something gets lost. It knows no clock or socket: the caller gives the
/// time in seconds.
///
///     0x01 | number u32 | lane u8 | offset u64 | bytes      a piece of a lane
///     0x02 | newest u32 | count u8 | (from u32, to u32)…    what came, the newest first
///
/// In a lane, each message has its length before it, as a u32. All numbers are big-endian.
struct Lanes {
    static let piece: UInt8 = 0x01, came: UInt8 = 0x02
    /// With all that goes around it, 1,167 bytes: they pass wherever 1,280 do.
    static let most = 1_100
    static let lanes = 3
    /// No message is larger, in either direction.
    static let largest = 32 << 20
    private static let header = 14
    private static let mostAtOnce = 4 << 20

    enum Broken: Error { case tooLarge }

    // MARK: Sending

    private struct Sent { let lane: Int, offset: UInt64, count: Int, at: Double }
    private struct Out {
        /// From `start` on, all that isn't known to have arrived.
        var bytes = Data(), start: UInt64 = 0
        /// Up to here everything was sent once.
        var next: UInt64 = 0
        var again: [(offset: UInt64, count: Int)] = []
        /// Pieces that arrived after one that hasn't, by offset.
        var early: [UInt64: Int] = [:]
        var arrived: UInt64 = 0
        var end: UInt64 { start + UInt64(bytes.count) }

        mutating func arrives(_ offset: UInt64, _ count: Int) {
            guard offset >= arrived else { return }
            early[offset] = count
            while let more = early.removeValue(forKey: arrived) { arrived += UInt64(more) }
            // Moving the rest down costs time, so only when much is gone.
            let gone = Int(arrived - start)
            if gone == bytes.count { bytes = Data() } else if gone > 1 << 20 && gone > bytes.count / 2 { bytes = Data(bytes[(bytes.startIndex + gone)...]) } else { return }
            start = arrived
        }
    }
    private var out = [Out](repeating: Out(), count: Lanes.lanes)
    private var onWay: [UInt32: Sent] = [:]
    private var bytesOnWay = 0
    private var number: UInt32 = 0
    /// Below this every number is settled, one way or the other.
    private var oldest: UInt32 = 0
    private(set) var window = 32 * Lanes.most
    private var slowStart = Int.max
    /// A loss of what was sent before this number was answered already.
    private var easedAt: UInt32 = 0
    private(set) var roundTrip = 0.0
    private var varies = 0.0
    private var tries = 0
    private var lastSent = 0.0
    private var credit = 0.0, creditAt = 0.0
    private(set) var lost = 0, pieces = 0

    /// Bytes that aren't known to have arrived.
    var waiting: Int { out.reduce(0) { $0 + Int($1.end - $1.arrived) } }

    mutating func send(_ message: Data, lane: Int) throws {
        guard message.count <= Self.largest else { throw Broken.tooLarge }
        out[lane].bytes.append(big: UInt32(message.count))
        out[lane].bytes.append(message)
    }

    /// The next datagram, if one may go now.
    mutating func next(_ now: Double) -> Data? {
        guard bytesOnWay < window, let lane = out.firstIndex(where: { !$0.again.isEmpty || $0.next < $0.end }) else { return nil }
        // Spread over the round trip, so that a small router on the way isn't flooded.
        let rate = Double(window) * 1.25 / max(roundTrip, 0.001)
        credit = min(credit + (now - creditAt) * rate, Double(max(16 * Self.most, Int(rate * 0.01))))
        creditAt = now
        guard roundTrip == 0 || credit > 0 else { return nil }
        let offset: UInt64, count: Int
        if out[lane].again.isEmpty {
            offset = out[lane].next
            count = min(Self.most, Int(out[lane].end - offset))
            out[lane].next += UInt64(count)
        } else {
            (offset, count) = out[lane].again.removeFirst()
        }
        credit -= Double(count)
        var data = Data(capacity: Self.header + count)
        data.append(Self.piece)
        data.append(big: number)
        data.append(UInt8(lane))
        data.append(big: offset)
        let from = out[lane].bytes.startIndex + Int(offset - out[lane].start)
        data.append(out[lane].bytes[from..<from + count])
        onWay[number] = Sent(lane: lane, offset: offset, count: count, at: now)
        bytesOnWay += count
        pieces += 1
        number += 1
        lastSent = now
        return data
    }

    /// When `tick` or `next` may have something to do without anything coming in.
    func wakes(_ now: Double) -> Double? {
        let wants = bytesOnWay < window && out.contains { !$0.again.isEmpty || $0.next < $0.end }
        if wants { return now + 0.002 }
        return onWay.isEmpty ? nil : lastSent + patience
    }

    private var patience: Double { min((roundTrip == 0 ? 0.5 : roundTrip + max(4 * varies, 0.02) + 0.03) * Double(1 << min(tries, 4)), 3) }

    /// Nothing came for long enough: all that is on its way counts as lost.
    mutating func tick(_ now: Double) {
        guard !onWay.isEmpty, now >= lastSent + patience else { return }
        tries += 1
        for number in onWay.keys.sorted() { loses(number) }
        oldest = number
        slowStart = max(window / 2, 8 * Self.most)
        window = 8 * Self.most
        easedAt = number
    }

    /// Another way to the other side: what was learnt about the old one doesn't hold.
    mutating func pathChanged() {
        (window, slowStart, roundTrip, varies, tries) = (32 * Self.most, .max, 0, 0, 0)
        for number in onWay.keys.sorted() { loses(number) }
        oldest = number
    }

    private mutating func loses(_ number: UInt32) {
        guard let sent = onWay.removeValue(forKey: number) else { return }
        bytesOnWay -= sent.count
        lost += 1
        out[sent.lane].again.append((sent.offset, sent.count))
    }

    private mutating func cameThere(_ data: Data, _ now: Double) {
        var at = data.startIndex + 1
        guard let newest = data.big32(&at), at < data.endIndex, newest < number else { return }
        let count = Int(data[at])
        at += 1
        if let sent = onWay[newest] {
            let took = max(now - sent.at, 0.0001)
            varies = roundTrip == 0 ? took / 2 : varies * 0.75 + abs(took - roundTrip) * 0.25
            roundTrip = roundTrip == 0 ? took : roundTrip * 0.875 + took * 0.125
        }
        for _ in 0..<count {
            guard let from = data.big32(&at), let to = data.big32(&at), from <= to, to <= newest else { return }
            guard to >= oldest else { continue }
            for number in max(from, oldest)...to {
                guard let sent = onWay.removeValue(forKey: number) else { continue }
                bytesOnWay -= sent.count
                out[sent.lane].arrives(sent.offset, sent.count)
                window = min(window + (window < slowStart ? sent.count : max(1, Self.most * sent.count / window)), Self.mostAtOnce)
                tries = 0
            }
        }
        // Three newer ones came, or a newer one long after: then it won't.
        var eased = false
        while oldest < newest {
            if let sent = onWay[oldest] {
                guard newest - oldest >= 3 || now - sent.at > roundTrip * 1.25 else { break }
                eased = eased || oldest >= easedAt
                loses(oldest)
            }
            oldest += 1
        }
        if eased {
            window = max(window * 7 / 10, 8 * Self.most)
            (slowStart, easedAt) = (window, number)
        }
    }

    // MARK: Receiving

    private struct In { var next: UInt64 = 0, early: [UInt64: Data] = [:], bytes = Data(), held = 0 }
    private var into = [In](repeating: In(), count: Lanes.lanes)
    /// Which numbers came, the newest first.
    private var ranges: [(from: UInt32, to: UInt32)] = []
    private var owes = false

    /// Takes a datagram, and gives the messages that are whole now.
    mutating func receive(_ data: Data, _ now: Double) throws -> [(lane: Int, message: Data)] {
        if data.first == Self.came { cameThere(data, now); return [] }
        var at = data.startIndex + 1
        guard data.first == Self.piece, let number = data.big32(&at), at < data.endIndex else { return [] }
        let lane = Int(data[at])
        at += 1
        guard lane < Self.lanes, let offset = data.big64(&at) else { return [] }
        let bytes = Data(data[at...])
        // More than the other side ever has on its way isn't from this program. It isn't acknowledged either.
        guard offset < into[lane].next + UInt64(2 * Self.mostAtOnce), into[lane].held < 2 * Self.mostAtOnce, !bytes.isEmpty else { return [] }
        owes = true
        notes(number)
        guard offset >= into[lane].next else { return [] }
        if offset > into[lane].next {
            if into[lane].early.updateValue(bytes, forKey: offset) == nil { into[lane].held += bytes.count }
            return []
        }
        into[lane].bytes.append(bytes)
        into[lane].next += UInt64(bytes.count)
        while let more = into[lane].early.removeValue(forKey: into[lane].next) {
            into[lane].held -= more.count
            into[lane].bytes.append(more)
            into[lane].next += UInt64(more.count)
        }
        var (all, used): ([(Int, Data)], Int) = ([], 0)
        let have = into[lane].bytes
        while true {
            var start = have.startIndex + used
            guard let count = have.big32(&start) else { break }
            guard count <= Self.largest else { throw Broken.tooLarge }
            guard have.endIndex - start >= Int(count) else { break }
            all.append((lane, Data(have[start..<start + Int(count)])))
            used += 4 + Int(count)
        }
        if used > 0 { into[lane].bytes = Data(have[(have.startIndex + used)...]) }
        return all
    }

    private mutating func notes(_ number: UInt32) {
        let at = ranges.firstIndex { $0.to < number || ($0.from <= number && number <= $0.to) } ?? ranges.count
        if at < ranges.count, ranges[at].from <= number, number <= ranges[at].to { return }
        ranges.insert((number, number), at: at)
        if at > 0, ranges[at - 1].from == number + 1 {
            ranges[at - 1].from = number
            ranges.remove(at: at)
            if at < ranges.count, ranges[at].to + 1 == number { ranges[at - 1].from = ranges[at].from; ranges.remove(at: at) }
        } else if at + 1 < ranges.count, ranges[at + 1].to + 1 == number {
            ranges[at].from = ranges[at + 1].from
            ranges.remove(at: at + 1)
        }
        // Older ones were said many times by now. If all of that got lost, a piece comes twice.
        if ranges.count > 64 { ranges.removeLast() }
    }

    /// What came, for the other side, if it hasn't been told.
    mutating func answer() -> Data? {
        guard owes, let newest = ranges.first?.to else { return nil }
        owes = false
        var data = Data([Self.came])
        data.append(big: newest)
        data.append(UInt8(ranges.count))
        for range in ranges {
            data.append(big: range.from)
            data.append(big: range.to)
        }
        return data
    }
}

extension Data {
    mutating func append<T: FixedWidthInteger>(big value: T) { Swift.withUnsafeBytes(of: value.bigEndian) { append(contentsOf: $0) } }

    private func big<T: FixedWidthInteger>(_ at: inout Index) -> T? {
        let size = MemoryLayout<T>.size
        guard at >= startIndex, endIndex - at >= size else { return nil }
        defer { at += size }
        return self[at..<at + size].reduce(T(0)) { $0 << 8 | T($1) }
    }
    func big32(_ at: inout Index) -> UInt32? { big(&at) }
    func big64(_ at: inout Index) -> UInt64? { big(&at) }
}
