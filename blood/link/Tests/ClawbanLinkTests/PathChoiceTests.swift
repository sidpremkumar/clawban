import Testing

@testable import ClawbanLink

@Suite struct PathChoiceTests {
    private func on(_ rtts: [Int]) -> PathChoice {
        var choice = PathChoice()
        rtts.forEach { choice.noteCurrent(rttMs: $0) }
        return choice
    }

    @Test func theLongWayRoundIsNotTaken() {
        #expect(on([42, 38, 55]).shouldMove(to: [190, 185, 186], final: false) == false)
    }

    @Test func aFasterOrEqualDirectPathIs() {
        #expect(on([42, 38, 55]).shouldMove(to: [4, 3, 3], final: false) == true)
        #expect(on([42, 38, 55]).shouldMove(to: [48, 60, 49], final: false) == true)
    }

    @Test func waitsForBothToBeMeasured() {
        #expect(on([42]).shouldMove(to: [4, 3, 3], final: false) == nil)
        #expect(on([42, 38, 55]).shouldMove(to: [4], final: false) == nil)
        // At the end: any answer beats a path that gives none, and none beats nothing.
        #expect(on([]).shouldMove(to: [190], final: true) == true)
        #expect(on([42, 38, 55]).shouldMove(to: [], final: true) == false)
    }

    @Test func aNewPathIsMeasuredAfresh() {
        var choice = on([4, 4, 4])
        choice.pathChanged()
        #expect(choice.currentMs == nil)
    }
}
