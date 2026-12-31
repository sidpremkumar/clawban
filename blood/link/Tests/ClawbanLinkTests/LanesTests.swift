import Foundation
import Testing

@testable import ClawbanLink

/// Two streams and a bad way between them, in made-up time.
struct Way {
    var (a, b) = (Lanes(), Lanes())
    var now = 0.0
    var (loss, twice, delay, shakes) = (0.0, 0.0, 0.02, 0.0)
    /// Bytes a second that fit through, and how many may wait at the narrow place.
    var (fits, queue) = (Double.infinity, 200_000.0)
    var free = 0.0
    var random = Seeded(state: 7)
    private var flying: [(at: Double, toB: Bool, data: Data)] = []
    var (atA, atB): ([(lane: Int, message: Data)], [(lane: Int, message: Data)]) = ([], [])

    struct Seeded: RandomNumberGenerator {
        var state: UInt64
        mutating func next() -> UInt64 {
            state &+= 0x9E37_79B9_7F4A_7C15
            var z = state
            z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
            z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
            return z ^ (z >> 31)
        }
    }

    private mutating func throwIn(_ data: Data, toB: Bool) {
        if Double.random(in: 0..<1, using: &random) < loss { return }
        free = max(free, now)
        if (free - now) * fits > queue { return }
        if fits.isFinite { free += Double(data.count) / fits }
        for _ in 0..<(Double.random(in: 0..<1, using: &random) < twice ? 2 : 1) {
            flying.append((free + delay + Double.random(in: 0...1, using: &random) * shakes, toB, data))
        }
    }

    /// Until `done`, or for `seconds`. How long it took.
    mutating func run(_ seconds: Double, until done: (Way) -> Bool) throws -> Double {
        let start = now
        while now - start < seconds && !done(self) {
            let due = flying.filter { $0.at <= now }.sorted { $0.at < $1.at }
            flying.removeAll { $0.at <= now }
            for one in due { if one.toB { atB += try b.receive(one.data, now) } else { atA += try a.receive(one.data, now) } }
            a.tick(now); b.tick(now)
            if let said = a.answer() { throwIn(said, toB: true) }
            if let said = b.answer() { throwIn(said, toB: false) }
            while let data = a.next(now) { throwIn(data, toB: true) }
            while let data = b.next(now) { throwIn(data, toB: false) }
            now += 0.001
        }
        return now - start
    }
}

private func page(_ count: Int, _ seed: UInt64 = 1) -> Data {
    var random = Way.Seeded(state: seed)
    return Data((0..<count).map { _ in UInt8.random(in: 0...255, using: &random) })
}

@Suite struct LanesTests {
    @Test func keepsSizesAndOrder() throws {
        var way = Way()
        let all = [Data(), Data("a".utf8), page(1_096), page(1_097), page(70_000), Data("end".utf8)]
        for one in all { try way.a.send(one, lane: 1) }
        _ = try way.run(5) { $0.atB.count == all.count }
        #expect(way.atB.map(\.message) == all)
    }

    @Test(arguments: [0.05, 0.2, 0.4]) func arrivesWholeWhenMuchGetsLost(loss: Double) throws {
        var way = Way()
        (way.loss, way.twice, way.shakes) = (loss, 0.1, 0.03)
        let (large, back) = (page(300_000), page(50_000, 2))
        try way.a.send(large, lane: 2)
        for i in 0..<40 { try way.a.send(Data("small \(i)".utf8), lane: 1) }
        try way.b.send(back, lane: 2)
        let took = try way.run(120) { $0.atB.count == 41 && $0.atA.count == 1 && $0.a.waiting == 0 }
        #expect(way.atB.filter { $0.lane == 2 }.map(\.message) == [large])
        #expect(way.atB.filter { $0.lane == 1 }.map(\.message) == (0..<40).map { Data("small \($0)".utf8) })
        #expect(way.atA.map(\.message) == [back])
        #expect(way.a.waiting == 0)
        #expect(took < 60, "it took \(took) s")
    }

    @Test func aSmallMessagePassesALargePage() throws {
        var way = Way()
        way.fits = 250_000
        try way.a.send(page(2_000_000), lane: 2)
        _ = try way.run(1) { _ in false }
        try way.a.send(Data("now".utf8), lane: 1)
        let took = try way.run(5) { !$0.atB.isEmpty }
        #expect(way.atB.map(\.message) == [Data("now".utf8)])
        #expect(took < 1.1, "it took \(took) s")
    }

    @Test func usesMostOfWhatFits() throws {
        var way = Way()
        (way.fits, way.queue, way.delay) = (1_000_000, 60_000, 0.03)
        try way.a.send(page(5_000_000), lane: 2)
        let took = try way.run(60) { $0.atB.count == 1 }
        #expect(way.atB.count == 1)
        #expect(took < 10, "5 s would be perfect, and it took \(took) s")
    }

    @Test func goesOnAfterSilence() throws {
        var way = Way()
        try way.a.send(page(400_000), lane: 2)
        _ = try way.run(0.1) { _ in false }
        way.loss = 1
        _ = try way.run(20) { _ in false }
        way.loss = 0
        let took = try way.run(10) { $0.atB.count == 1 }
        #expect(way.atB.map(\.message) == [page(400_000)])
        #expect(took < 5, "it took \(took) s")
    }

    @Test func anotherPathLosesNothing() throws {
        var way = Way()
        try way.a.send(page(900_000), lane: 2)
        for _ in 0..<5 { _ = try way.run(0.07) { _ in false }; way.a.pathChanged() }
        _ = try way.run(20) { $0.atB.count == 1 }
        #expect(way.atB.map(\.message) == [page(900_000)])
    }

    @Test func refusesNonsense() throws {
        var stream = Lanes()
        #expect(throws: Lanes.Broken.self) { try stream.send(Data(count: Lanes.largest + 1), lane: 1) }
        var random = Way.Seeded(state: 3)
        for _ in 0..<20_000 {
            var data = page(Int.random(in: 0...60, using: &random), random.next())
            if !data.isEmpty { data[0] = UInt8.random(in: 0...3, using: &random) }
            _ = try? stream.receive(data, 0)
            _ = stream.answer()
        }
        var tooLong = Data([Lanes.piece])
        tooLong.append(big: UInt32(0)); tooLong.append(1); tooLong.append(big: UInt64(0)); tooLong.append(big: UInt32.max)
        var fresh = Lanes()
        #expect(throws: Lanes.Broken.self) { try fresh.receive(tooLong, 0) }
    }
}
