import XCTest
@testable import Clawban

/// Mission mates, part B (docs/missions.md): what reaches a mission's own mate (build notes, checks, card events, PR
/// watches, instruction updates), starting and handing over captains, settling finished ones, Complete/Reopen Board, and
/// missions from before mission mates, which stay with the board's captain until their tab is opened. Fakes only.
@MainActor
final class MissionMateRoutingTests: XCTestCase {
    private var fileURL: URL!

    override func setUp() {
        super.setUp()
        MissionMates.resetForTesting()
        fileURL = FileManager.default.temporaryDirectory.appendingPathComponent("claw-mmroute-\(UUID())/store.json")
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }

    override func tearDown() {
        MissionMates.resetForTesting()
        try? FileManager.default.removeItem(at: fileURL.deletingLastPathComponent())
        super.tearDown()
    }

    final class Sink: @unchecked Sendable {
        private let lock = NSLock()
        private var _sent: [(thread: String, text: String)] = []
        var sent: [(thread: String, text: String)] { lock.withLock { _sent } }
        func add(_ t: String, _ m: String) { lock.withLock { _sent.append((t, m)) } }
        func to(_ t: String) -> [String] { sent.filter { $0.thread == t }.map(\.text) }
    }

    final class Clock: @unchecked Sendable {
        private let lock = NSLock()
        private var _now = Date(timeIntervalSince1970: 2_000_000)
        var now: Date { get { lock.withLock { _now } } set { lock.withLock { _now = newValue } } }
    }

    private static let brief = "**Goal** g\n**Context** c\n**Steps** 1. s\n**Done when**\n- [ ] d\n**Verify** v\n**Out of scope** o\n**Proof** p"
    private let prURL = "https://github.com/o/r/pull/7"

    private func newStore(minion: Bool = false) -> (AppStore, UUID) {
        let store = AppStore(fileURL: fileURL)
        let b = store.addBoard(Board(name: "Trailhead", columns: Board.projectColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        if minion { store.setMinion(MateLink(threadID: "minion-1"), for: b.id) }
        return (store, b.id)
    }

    private func monitor(_ store: AppStore, sink: Sink, clock: Clock) -> AgentMonitor {
        let m = AgentMonitor(store: store)
        m.now = { clock.now }
        m.canMessageThreads = { true }
        m.restartThread = { _ in 0 }
        m.recentTranscript = { _ in [] }
        m.sendToThread = { sink.add($0, $1) }
        m.sendToRexCoordinator = { sink.add("rex:" + $0.threadID, $1) }
        m.postNotification = { _, _, _, _, _ in }
        m.latestRun = { _ in .init(active: false, endedAt: .distantPast) }
        return m
    }

    /// A mission approved into Build with two stage cards; `mate` is its own mate (nil: a mission from before mission mates).
    @discardableResult
    private func building(_ store: AppStore, _ boardID: UUID, mate: MateLink?,
                          autonomy: MissionAutonomy = .pauseEachStage) throws -> Mission {
        var m = Mission(title: "Offline mode", goal: "Saved trails work offline")
        m.phase = .approve
        m.autonomy = autonomy
        m.stages = [MissionStage(title: "Stage 1", brief: Self.brief), MissionStage(title: "Stage 2", brief: Self.brief)]
        m.mate = mate
        store.updateMissions(boardID: boardID) { $0 = [m] }
        let done = try XCTUnwrap(store.approveMission(m.id, boardID: boardID, overridePendingReview: true))
        XCTAssertEqual(done.mission.phase, .build)
        return done.mission
    }

    private func mission(_ store: AppStore, _ boardID: UUID) -> Mission { store.board(boardID)!.allMissions[0] }

    private func stageCard(_ store: AppStore, _ boardID: UUID, _ i: Int) -> Card {
        let m = mission(store, boardID)
        return Missions.card(for: m.stages[i], in: store.cards(in: boardID))!
    }

    private func setPR(_ store: AppStore, _ boardID: UUID, _ i: Int, _ state: String) {
        store.setAgent(CardAgent(threadID: "t-\(i)", status: .completed,
                                 pullRequests: [PullRequestRef(number: 40 + i, url: "https://github.com/o/r/pull/\(40 + i)", state: state)]),
                       for: stageCard(store, boardID, i).id)
    }

    private func details(_ state: String = "open", review: PRReview = .reviewRequired, checks: PRChecks = .pending) -> PRDetails {
        var d = PRDetails(url: prURL, number: 7, title: "Offline cache", state: state, isDraft: false, review: review, checks: checks)
        d.mergeable = .mergeable
        return d
    }

    // MARK: Build notes and checks

    func testBuildNotesGoToTheMissionsMate() async throws {
        let (store, b) = newStore()
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: MateLink(threadID: "mm-1"))
        setPR(store, b, 0, "open")
        await mon.deliverMissionBuildNotes()
        XCTAssertEqual(sink.sent.map(\.thread), ["mm-1"], "The checkpoint goes to the mission's mate, not the board's")
        XCTAssertTrue(sink.sent[0].text.contains("S1"), sink.sent[0].text)
    }

    func testLegacyInBuildMissionsBuildNotesStayWithTheBoardMate() async throws {
        let (store, b) = newStore()
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: nil)
        setPR(store, b, 0, "open")
        await mon.deliverMissionBuildNotes()
        XCTAssertEqual(sink.sent.map(\.thread), ["mate-1"])
    }

    func testASettledMissionMateFallsBackToTheBoardMate() async throws {
        let (store, b) = newStore()
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: MateLink(threadID: "mm-1", settled: true))
        setPR(store, b, 0, "open")
        await mon.deliverMissionBuildNotes()
        XCTAssertEqual(sink.sent.map(\.thread), ["mate-1"])
    }

    func testChecksGoToTheMissionsMateWithoutAMinion() async throws {
        let (store, b) = newStore(minion: false)
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: MateLink(threadID: "mm-1"), autonomy: .runToEnd)
        for i in 0..<2 { setPR(store, b, i, "merged") }
        await mon.deliverMissionBuildNotes()
        await mon.deliverMissionChecks()
        XCTAssertEqual(mission(store, b).phase, .checks)
        XCTAssertEqual(sink.sent.count, 2, "Build merged, then the checks request")
        XCTAssertTrue(sink.sent.allSatisfy { $0.thread == "mm-1" }, "\(sink.sent.map(\.thread))")
        XCTAssertTrue(sink.to("mm-1").contains { $0.contains("clawban_check_result") })
    }

    func testChecksStillGoToTheMinionWhenThereIsOne() async throws {
        let (store, b) = newStore(minion: true)
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: MateLink(threadID: "mm-1"), autonomy: .runToEnd)
        for i in 0..<2 { setPR(store, b, i, "merged") }
        await mon.deliverMissionBuildNotes()
        await mon.deliverMissionChecks()
        XCTAssertEqual(sink.to("minion-1").count, 1)
        XCTAssertTrue(sink.to("minion-1")[0].contains("clawban_check_result"))
        XCTAssertEqual(sink.to("mm-1").count, 1, "The mission's mate hears the build merged")
        XCTAssertTrue(sink.to("mate-1").isEmpty)
    }

    func testLegacyMissionsChecksGoToTheBoardMate() async throws {
        let (store, b) = newStore(minion: false)
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: nil, autonomy: .runToEnd)
        for i in 0..<2 { setPR(store, b, i, "merged") }
        await mon.deliverMissionBuildNotes()
        await mon.deliverMissionChecks()
        XCTAssertEqual(sink.sent.count, 2)
        XCTAssertTrue(sink.sent.allSatisfy { $0.thread == "mate-1" })
    }

    func testARexMissionMateGetsItsNotesThroughTheRexSend() async throws {
        let (store, b) = newStore()
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: MateLink(threadID: "rex-mm", runtime: .rex))
        setPR(store, b, 0, "open")
        await mon.deliverMissionBuildNotes()
        XCTAssertEqual(sink.sent.map(\.thread), ["rex:rex-mm"])
    }

    // MARK: Card events

    func testACardEventOnAStageCardReachesTheMissionsMate() async throws {
        let (store, b) = newStore(minion: true)
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        mon.mateBatchDelay = .milliseconds(1)
        try building(store, b, mate: MateLink(threadID: "mm-1"))
        let card = stageCard(store, b, 0)
        let agent = CardAgent(threadID: "t-0", status: .completed, pullRequests: [PullRequestRef(number: 7, url: prURL, state: "open")])
        store.setAgent(agent, for: card.id)
        let board = try XCTUnwrap(store.board(b))
        XCTAssertEqual(MateNotifications.mateThread(for: card, board: board, agent: agent), "mm-1")
        XCTAssertEqual(MateNotifications.talkerThread(for: card, board: board), "mm-1")
        let other = try XCTUnwrap(store.addCard(title: "Loose", boardID: b, columnID: board.columns[0].id))
        XCTAssertEqual(MateNotifications.mateThread(for: other, board: board, agent: agent), "minion-1", "Not a stage card")
        XCTAssertEqual(MateNotifications.talkerThread(for: other, board: board), "mate-1")

        mon.prDetailsChanged(old: details(), new: details(review: .approved))
        mon.flushMateOutbox()
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertEqual(sink.sent.map(\.thread), ["mm-1"])
        XCTAssertTrue(sink.sent[0].text.contains("Stage 1"), sink.sent[0].text)

        store.updateMissions(boardID: b) { $0[0].phase = .done }
        let after = try XCTUnwrap(store.board(b))
        XCTAssertEqual(MateNotifications.mateThread(for: card, board: after, agent: agent), "minion-1",
                       "A finished mission's cards go back to the board")
    }

    // MARK: PR watches

    func testAPRWatchHeldByAMissionMateIsKeptAndDeliveredToIt() async throws {
        let (store, b) = newStore(minion: true)
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        try building(store, b, mate: MateLink(threadID: "mm-1"))
        let before = details(checks: .passing)
        store.updatePRWatches(boardID: b) {
            $0.append(PRWatch(url: prURL, number: 7, threadID: "mm-1", since: clock.now, why: nil, lastReported: PRWatchSnapshot(before)))
        }
        let after = details(review: .approved, checks: .passing)
        mon.prs.seed([after])
        mon.prDetailsChanged(old: before, new: after)
        await mon.deliverWatchedPRs()
        XCTAssertEqual(store.board(b)?.prWatches.map(\.threadID), ["mm-1"], "A mission mate's watch isn't dropped")

        clock.now += 100
        await mon.deliverWatchedPRs()
        let told = sink.to("mm-1")
        XCTAssertEqual(told.count, 1)
        XCTAssertTrue(told[0].contains("approved, ready to merge"), told[0])
        XCTAssertTrue(told[0].contains("tell them now"), "The coordinator wording, as for the board's captain: \(told[0])")
        XCTAssertTrue(sink.to("minion-1").isEmpty && sink.to("mate-1").isEmpty)
    }

    // MARK: Instruction updates

    func testInstructionUpdatesReachOpenUnsettledMissionMatesOnly() async throws {
        let (store, b) = newStore()
        store.setInstructionsVersion(MateUpdates.currentVersion, threadID: "mate-1", boardID: b)
        var open = Mission(title: "Open", goal: "g")
        open.phase = .planning
        open.mate = MateLink(threadID: "mm-open", instructionsVersion: 17)
        var settled = Mission(title: "Settled", goal: "g")
        settled.phase = .build
        settled.mate = MateLink(threadID: "mm-settled", instructionsVersion: 17, settled: true)
        var done = Mission(title: "Done", goal: "g")
        done.phase = .done
        done.mate = MateLink(threadID: "mm-done", instructionsVersion: 17)
        store.updateMissions(boardID: b) { $0 = [open, settled, done] }
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        await mon.sendInstructionUpdates()
        XCTAssertEqual(sink.sent.map(\.thread), ["mm-open"])
        XCTAssertTrue(sink.sent[0].text.contains("updated"), sink.sent[0].text)
        let missions = store.board(b)!.allMissions
        XCTAssertEqual(missions[0].mate?.instructionsVersion, MateUpdates.currentVersion)
        XCTAssertEqual(missions[1].mate?.instructionsVersion, 17)
        XCTAssertEqual(missions[2].mate?.instructionsVersion, 17)
    }

    // MARK: ensureMate

    final class Starts {
        var handoffs: [Bool] = []
        var fail = false
        struct Down: Error, LocalizedError { var errorDescription: String? { "T3 is down" } }
    }

    private func starter(_ starts: Starts, delay: Duration = .zero) -> MissionMates.Starter {
        { boardID, missionID, store, handoff in
            starts.handoffs.append(handoff)
            if delay > .zero { try await Task.sleep(for: delay) }
            if starts.fail { throw Starts.Down() }
            let link = MateLink(threadID: "mm-new-\(starts.handoffs.count)")
            store.setMissionMate(link, missionID: missionID, boardID: boardID)
            return link
        }
    }

    private func planningMission(_ store: AppStore, _ boardID: UUID, phase: MissionPhase = .planning, mate: MateLink? = nil) -> Mission {
        var m = Mission(title: "Offline mode", goal: "Saved trails work offline")
        m.phase = phase
        m.mate = mate
        store.updateMissions(boardID: boardID) { $0 = [m] }
        return m
    }

    func testEnsureMateStartsOnceUnderConcurrentCalls() async throws {
        let (store, b) = newStore()
        let m = planningMission(store, b)
        let starts = Starts()
        let start = starter(starts, delay: .milliseconds(30))
        async let first = MissionMates.ensureMate(boardID: b, missionID: m.id, store: store, handoff: false, start: start)
        async let second = MissionMates.ensureMate(boardID: b, missionID: m.id, store: store, handoff: false, start: start)
        let results = await [first, second]
        XCTAssertEqual(starts.handoffs.count, 1, "One start, however many taps")
        XCTAssertEqual(results.compactMap { $0?.threadID }, ["mm-new-1"])
        let again = await MissionMates.ensureMate(boardID: b, missionID: m.id, store: store, handoff: false, start: start)
        XCTAssertEqual(again?.threadID, "mm-new-1", "An existing captain is returned as is")
        XCTAssertEqual(starts.handoffs.count, 1)
    }

    func testAFailedStartKeepsTheBoardMateAndTellsTheUserOnce() async throws {
        let (store, b) = newStore()
        let m = planningMission(store, b)
        let starts = Starts()
        starts.fail = true
        let t0 = Date(timeIntervalSince1970: 3_000_000)
        let link = await MissionMates.ensureMate(boardID: b, missionID: m.id, store: store, handoff: true, start: starter(starts), now: t0)
        XCTAssertNil(link)
        XCTAssertNil(mission(store, b).mate)
        XCTAssertEqual(store.board(b)?.mateLink(forMission: m.id)?.threadID, "mate-1", "Events stay with the board's captain")
        XCTAssertEqual(MissionMates.failedAt[m.id], t0)
        let inbox = store.board(b)?.inbox ?? []
        XCTAssertEqual(inbox.count, 1)
        XCTAssertTrue(inbox[0].summary.contains("Offline mode"), inbox[0].summary)
        XCTAssertTrue(inbox[0].detail.contains("T3 is down"))

        _ = await MissionMates.ensureMate(boardID: b, missionID: m.id, store: store, handoff: true, start: starter(starts), now: t0 + 400)
        XCTAssertEqual(starts.handoffs.count, 2)
        XCTAssertEqual(store.board(b)?.inbox?.count, 1, "One FYI per mission per session")
    }

    func testEnsureMateDoesNothingForAClosedOrMissingMission() async {
        let (store, b) = newStore()
        let m = planningMission(store, b, phase: .done)
        let starts = Starts()
        let closed = await MissionMates.ensureMate(boardID: b, missionID: m.id, store: store, handoff: false, start: starter(starts))
        let missing = await MissionMates.ensureMate(boardID: b, missionID: UUID(), store: store, handoff: false, start: starter(starts))
        XCTAssertNil(closed)
        XCTAssertNil(missing)
        XCTAssertTrue(starts.handoffs.isEmpty)
    }

    // MARK: Hand-off

    func testHandOffOnlyForOpenPastProposedMissionsWithoutAMate() {
        func m(_ phase: MissionPhase, _ mate: MateLink? = nil) -> Mission {
            var x = Mission(title: "M", goal: "g")
            x.phase = phase
            x.mate = mate
            return x
        }
        XCTAssertTrue(MissionMates.needsHandOff(m(.planning)))
        XCTAssertTrue(MissionMates.needsHandOff(m(.build)))
        XCTAssertTrue(MissionMates.needsHandOff(m(.checks)))
        XCTAssertTrue(MissionMates.needsHandOff(m(.build, MateLink(threadID: "old", settled: true))), "A settled captain is no captain")
        XCTAssertFalse(MissionMates.needsHandOff(m(.proposed)))
        XCTAssertFalse(MissionMates.needsHandOff(m(.done)))
        XCTAssertFalse(MissionMates.needsHandOff(m(.cancelled)))
        XCTAssertFalse(MissionMates.needsHandOff(m(.build, MateLink(threadID: "mm"))))
    }

    func testHandOffUsesHandoffTrueAndRespectsTheRetryDelay() async throws {
        let (store, b) = newStore()
        let m = planningMission(store, b, phase: .build)
        let starts = Starts()
        starts.fail = true
        let t0 = Date(timeIntervalSince1970: 3_000_000)
        let first = await MissionMates.handOffIfNeeded(boardID: b, missionID: m.id, store: store, start: starter(starts), now: t0)
        XCTAssertNil(first)
        XCTAssertEqual(starts.handoffs, [true])

        XCTAssertFalse(MissionMates.willHandOff(mission(store, b), now: t0 + 60))
        _ = await MissionMates.handOffIfNeeded(boardID: b, missionID: m.id, store: store, start: starter(starts), now: t0 + 60)
        XCTAssertEqual(starts.handoffs.count, 1, "Not again within retryAfter")

        starts.fail = false
        let later = t0 + MissionMates.retryAfter + 1
        XCTAssertTrue(MissionMates.willHandOff(mission(store, b), now: later))
        let link = await MissionMates.handOffIfNeeded(boardID: b, missionID: m.id, store: store, start: starter(starts), now: later)
        XCTAssertEqual(link?.threadID, "mm-new-2")
        XCTAssertEqual(starts.handoffs, [true, true])
        XCTAssertNil(MissionMates.failedAt[m.id])

        _ = await MissionMates.handOffIfNeeded(boardID: b, missionID: m.id, store: store, start: starter(starts), now: later + 1)
        XCTAssertEqual(starts.handoffs.count, 2, "It has its captain now")
    }

    func testNoHandOffForProposalsOrFinishedMissions() async {
        let (store, b) = newStore()
        let starts = Starts()
        for phase in [MissionPhase.proposed, .done, .cancelled] {
            let m = planningMission(store, b, phase: phase)
            let link = await MissionMates.handOffIfNeeded(boardID: b, missionID: m.id, store: store, start: starter(starts))
            XCTAssertNil(link)
        }
        let own = planningMission(store, b, phase: .build, mate: MateLink(threadID: "mm"))
        _ = await MissionMates.handOffIfNeeded(boardID: b, missionID: own.id, store: store, start: starter(starts))
        XCTAssertTrue(starts.handoffs.isEmpty)
    }

    // MARK: Start planning

    final class Sends { var items: [(thread: String, text: String, automated: Bool)] = []; var fallback: [String] = [] }

    private func sender(_ sends: Sends) -> MissionMates.Sender {
        { link, message, automated in sends.items.append((link.threadID, message, automated)) }
    }

    func testStartPlanningStartsTheMissionsMateAndTellsBoth() async throws {
        let (store, b) = newStore()
        let m = planningMission(store, b, phase: .proposed)
        let starts = Starts(), sends = Sends()
        await MissionMates.startPlanning(boardID: b, missionID: m.id, store: store, autonomy: .runToEnd,
                                         start: starter(starts), sender: sender(sends),
                                         fallback: { sends.fallback.append($0) })
        let now = mission(store, b)
        XCTAssertEqual(now.phase, .planning)
        XCTAssertEqual(now.autonomy, .runToEnd)
        XCTAssertEqual(store.board(b)?.liveMissionID, m.id)
        XCTAssertEqual(starts.handoffs, [false])
        XCTAssertEqual(sends.items.count, 2)
        XCTAssertEqual(sends.items[0].thread, "mm-new-1")
        XCTAssertEqual(sends.items[0].text, Missions.startedMessage(now))
        XCTAssertFalse(sends.items[0].automated)
        XCTAssertEqual(sends.items[1].thread, "mate-1")
        XCTAssertEqual(sends.items[1].text, "[Clawban] Mission \"Offline mode\" started planning with its own mate.")
        XCTAssertTrue(sends.items[1].automated)
        XCTAssertTrue(sends.fallback.isEmpty)
        XCTAssertEqual(store.board(b)?.mateMessages?.last?.to, MateMessage.missionMate("Offline mode"))
    }

    func testStartPlanningFallsBackToTheBoardMateWithoutTheNote() async throws {
        let (store, b) = newStore()
        let m = planningMission(store, b, phase: .proposed)
        let starts = Starts(), sends = Sends()
        starts.fail = true
        await MissionMates.startPlanning(boardID: b, missionID: m.id, store: store, autonomy: .pauseEachStage,
                                         start: starter(starts), sender: sender(sends),
                                         fallback: { sends.fallback.append($0) })
        XCTAssertEqual(mission(store, b).phase, .planning)
        XCTAssertEqual(starts.handoffs, [false])
        XCTAssertTrue(sends.items.isEmpty, "No note: the board's captain runs the mission itself")
        XCTAssertEqual(sends.fallback, [Missions.startedMessage(mission(store, b))])
        XCTAssertNil(store.board(b)?.mateMessages)
    }

    func testStartPlanningOnlyFromAProposal() async {
        let (store, b) = newStore()
        let m = planningMission(store, b, phase: .planning)
        let starts = Starts(), sends = Sends()
        await MissionMates.startPlanning(boardID: b, missionID: m.id, store: store, autonomy: .runToEnd,
                                         start: starter(starts), sender: sender(sends),
                                         fallback: { sends.fallback.append($0) })
        XCTAssertTrue(starts.handoffs.isEmpty && sends.items.isEmpty && sends.fallback.isEmpty)
    }

    // MARK: Settling finished missions' mates

    func testFinishedMissionMatesSettleAfterTheDelayAndWhenNothingIsQueued() async throws {
        let (store, b) = newStore()
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        let settled = Sink()
        mon.settleThread = { id, on in settled.add(id, on ? "settle" : "unsettle") }
        mon.canSettle = { true }
        mon.mateBatchDelay = .seconds(3600)
        try building(store, b, mate: MateLink(threadID: "mm-1"))
        let card = stageCard(store, b, 0)
        store.setAgent(CardAgent(threadID: "t-0", status: .completed, pullRequests: [PullRequestRef(number: 7, url: prURL, state: "open")]),
                       for: card.id)
        mon.prDetailsChanged(old: details(), new: details(review: .approved))  // queued for mm-1, not yet sent
        let t0 = clock.now
        store.updateMissions(boardID: b) { $0[0].phase = .done; $0[0].updatedAt = t0 }

        clock.now = t0 + 100
        await mon.settleFinishedMissionMates()
        XCTAssertTrue(settled.sent.isEmpty, "Too soon")

        clock.now = t0 + mon.missionMateSettleDelay + 1
        await mon.settleFinishedMissionMates()
        XCTAssertTrue(settled.sent.isEmpty, "Something is still queued for it")
        XCTAssertFalse(mission(store, b).mate!.isSettled)

        mon.flushMateOutbox()
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertEqual(sink.to("mm-1").count, 1)
        await mon.settleFinishedMissionMates()
        XCTAssertEqual(settled.sent.map(\.thread), ["mm-1"])
        XCTAssertTrue(mission(store, b).mate!.isSettled)
        XCTAssertEqual(store.board(b)?.mateLink(forMission: mission(store, b).id)?.threadID, "mate-1")

        await mon.settleFinishedMissionMates()
        XCTAssertEqual(settled.sent.count, 1, "Once")
    }

    func testOpenMissionMatesAreNeverSettledByThePoll() async throws {
        let (store, b) = newStore()
        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        let settled = Sink()
        mon.settleThread = { id, _ in settled.add(id, "") }
        mon.canSettle = { true }
        _ = planningMission(store, b, phase: .build, mate: MateLink(threadID: "mm-1"))
        clock.now += 100_000
        await mon.settleFinishedMissionMates()
        XCTAssertTrue(settled.sent.isEmpty)
    }

    // MARK: Focus message

    func testFocusGoesToTheBoardMateOnlyWhileItRunsTheMission() {
        var board = Board(name: "B", columns: Board.personalColumns())
        board.mate = MateLink(threadID: "mate-1")
        var legacy = Mission(title: "Old", goal: "g")
        legacy.phase = .build
        var own = Mission(title: "New", goal: "g")
        own.phase = .planning
        own.mate = MateLink(threadID: "mm-1")
        var finished = Mission(title: "Settled", goal: "g")
        finished.phase = .build
        finished.mate = MateLink(threadID: "mm-2", settled: true)
        board.missions = [legacy, own, finished]
        XCTAssertTrue(AppStore.focusGoesToBoardMate(legacy, board: board))
        XCTAssertFalse(AppStore.focusGoesToBoardMate(legacy, board: board, switched: false), "No switch, no message")
        XCTAssertFalse(AppStore.focusGoesToBoardMate(own, board: board), "It has its own mate")
        XCTAssertTrue(AppStore.focusGoesToBoardMate(finished, board: board), "Its captain is settled: back with the board's captain")
    }

    // MARK: Complete and reopen board

    func testCompletingABoardSettlesItsOpenMissionsMatesAndReopeningUnsettlesThem() async throws {
        let (store, b) = newStore(minion: true)
        var open = Mission(title: "Open", goal: "g")
        open.phase = .build
        open.mate = MateLink(threadID: "mm-open")
        var later = Mission(title: "Finishes later", goal: "g")
        later.phase = .planning
        later.mate = MateLink(threadID: "mm-later")
        var rex = Mission(title: "Rex", goal: "g")
        rex.phase = .planning
        rex.mate = MateLink(threadID: "mm-rex", runtime: .rex)
        var done = Mission(title: "Done", goal: "g")
        done.phase = .done
        done.mate = MateLink(threadID: "mm-done")
        var settledOne = Mission(title: "Settled", goal: "g")
        settledOne.phase = .build
        settledOne.mate = MateLink(threadID: "mm-settled", settled: true)
        store.updateMissions(boardID: b) { $0 = [open, later, rex, done, settledOne] }

        let plan = BoardCompletion.plan(board: store.board(b)!, cards: [])
        XCTAssertEqual(plan.coordinatorThreads, ["mate-1", "minion-1"])
        XCTAssertEqual(plan.missionMateThreads, ["mm-open", "mm-later"])
        let text = BoardCompletion.completeMessage(plan)
        XCTAssertTrue(text.contains("Settles 4 T3 threads (the captain and minion and 2 missions' mates)"), text)

        let sink = Sink(), clock = Clock()
        let mon = monitor(store, sink: sink, clock: clock)
        let calls = Sink()
        mon.settleThread = { id, on in calls.add(on ? id : "unsettle:\(id)", "") }
        mon.canSettle = { true }
        let error = await mon.completeBoard(b)
        XCTAssertNil(error)
        XCTAssertEqual(calls.sent.map(\.thread), ["mate-1", "minion-1", "mm-open", "mm-later"])

        store.updateMissions(boardID: b) { $0[1].phase = .done }
        let before = calls.sent.count
        let reopenError = await mon.reopenBoard(b)
        XCTAssertNil(reopenError)
        XCTAssertEqual(calls.sent.dropFirst(before).map(\.thread), ["unsettle:mate-1", "unsettle:minion-1", "unsettle:mm-open"],
                       "Only missions still open get their captains back")
        XCTAssertFalse(store.board(b)!.isCompleted)
    }

    func testOneMissionMateInTheCompletionMessage() {
        let plan = BoardCompletion.Plan(coordinatorThreads: ["m"], missionMateThreads: ["mm"])
        XCTAssertTrue(BoardCompletion.completeMessage(plan).contains("Settles 2 T3 threads (the captain and 1 mission's mate)"),
                      BoardCompletion.completeMessage(plan))
    }

    // MARK: Missions from before mission mates

    /// A mission the way a build from before mission mates saved it: encoded by the store's own encoder, then every
    /// `mate` key stripped (dc52555's `Mission` had none). It goes on the board under test, which is not the first
    /// board in the file (a fresh store seeds "Chores" first), through the real store load.
    private func writeLegacyMission(_ mission: Mission, toBoard boardID: UUID) throws {
        var root = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: fileURL)) as? [String: Any])
        var boards = try XCTUnwrap(root["boards"] as? [[String: Any]])
        let i = try XCTUnwrap(boards.firstIndex { ($0["id"] as? String) == boardID.uuidString })
        XCTAssertGreaterThan(i, 0, "The board under test is not the first board in the file")
        var encoded = try XCTUnwrap(JSONSerialization.jsonObject(with: AppStore.encoder.encode(mission)) as? [String: Any])
        encoded.removeValue(forKey: "mate")
        boards[i]["missions"] = [encoded]
        boards[i]["liveMissionID"] = mission.id.uuidString
        root["boards"] = boards
        try JSONSerialization.data(withJSONObject: root).write(to: fileURL)
    }

    private func legacyMission() -> Mission {
        var m = Mission(title: "Offline mode", goal: "Saved trails work offline")
        m.phase = .build
        m.autonomy = .runToEnd
        m.plan = "Cache tiles, then sync."
        m.notes = "Started before mission mates"
        m.agentDefaults = ["opus"]
        m.canvasID = "canvas-1"
        m.decisions = [MissionDecision(number: 1, question: "Cache size?", answer: "50 MB",
                                       answeredAt: Date(timeIntervalSince1970: 1_793_000_000))]
        m.stages = [MissionStage(title: "Stage 1", brief: Self.brief), MissionStage(title: "Stage 2", brief: Self.brief)]
        m.createdAt = Date(timeIntervalSince1970: 1_792_900_000)
        m.updatedAt = Date(timeIntervalSince1970: 1_793_000_000)
        return m
    }

    /// Regression: the legacy-store test once put its mission on `boards[0]`, the seeded "Chores" board, so the board
    /// under test loaded with no missions. Old missions decode on their own, hand-written as dc52555 wrote them.
    func testHandWrittenLegacyMissionDecodesWithoutAMate() throws {
        let json = #"""
        {"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline mode","goal":"Saved trails work offline",
         "phase":"build","autonomy":"pause_each_stage","agentDefaults":[],"questions":[],"checks":[],"syncToLinear":false,
         "decisions":[{"number":1,"question":"Cache size?","answer":"50 MB","answeredAt":"2026-11-02T10:00:00Z"}],
         "stages":[{"id":"7F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Stage 1","brief":"b"}],
         "createdAt":"2026-11-01T09:00:00Z","updatedAt":"2026-11-02T10:00:00Z"}
        """#
        let m = try AppStore.decoder.decode(Mission.self, from: Data(json.utf8))
        XCTAssertEqual(m.phase, .build)
        XCTAssertEqual(m.autonomy, .pauseEachStage)
        XCTAssertEqual(m.decisions.first?.answer, "50 MB")
        XCTAssertEqual(m.stages.map(\.title), ["Stage 1"])
        XCTAssertNil(m.mate)
        XCTAssertTrue(MissionMates.needsHandOff(m))
        // The bare minimum an early build wrote still loads, as a proposed mission.
        let bare = try AppStore.decoder.decode(Mission.self, from: Data(#"{"title":"t","goal":"g"}"#.utf8))
        XCTAssertEqual(bare.phase, .proposed)
        XCTAssertNil(bare.mate)
    }

    func testLegacyStoreWithAnInBuildMissionDecodesAndRoutesToTheBoardMate() async throws {
        let (store, b) = newStore()
        store.saveNow()
        let original = legacyMission()
        try writeLegacyMission(original, toBoard: b)

        let reloaded = AppStore(fileURL: fileURL)
        let board = try XCTUnwrap(reloaded.board(b))
        let m = try XCTUnwrap(board.allMissions.first)
        XCTAssertEqual(m, original, "Every field survives the load")
        XCTAssertEqual(m.phase, .build)
        XCTAssertEqual(m.stages.map(\.title), ["Stage 1", "Stage 2"])
        XCTAssertEqual(board.liveMissionID, m.id)
        XCTAssertNil(m.mate)
        XCTAssertTrue(reloaded.boards.filter { $0.id != b }.allSatisfy { $0.allMissions.isEmpty })
        XCTAssertEqual(board.mateLink(for: m)?.threadID, "mate-1")
        XCTAssertEqual(board.mateLink(forMission: m.id)?.threadID, "mate-1")
        XCTAssertTrue(MissionMates.needsHandOff(m), "It is handed to its own mate when its tab opens")
        XCTAssertTrue(MissionMates.willHandOff(m))
        XCTAssertTrue(AppStore.focusGoesToBoardMate(m, board: board))
        var card = Card(boardID: board.id, columnID: board.columns[0].id, title: "Stage 1")
        card.missionID = m.id
        XCTAssertNil(board.missionMate(forCard: card))
        XCTAssertEqual(MateNotifications.talkerThread(for: card, board: board), "mate-1")
        XCTAssertEqual(MateNotifications.mateThread(for: card, board: board, agent: CardAgent(threadID: "t-1", status: .completed)), "mate-1")
        XCTAssertEqual(BoardCompletion.plan(board: board, cards: []).missionMateThreads, [])

        // Until the hand-off, routing stays with the board's captain; after it, with the mission's own.
        let starts = Starts()
        let link = await MissionMates.handOffIfNeeded(boardID: b, missionID: m.id, store: reloaded, start: starter(starts))
        XCTAssertEqual(starts.handoffs, [true])
        XCTAssertEqual(reloaded.board(b)?.mateLink(forMission: m.id)?.threadID, link?.threadID)
        XCTAssertEqual(link?.threadID, "mm-new-1")
    }
}
