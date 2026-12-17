import Foundation

/// Each mission's own mate: started at Start planning, or handed an older mission the first time its tab opens.
/// Until a mission has one (older missions, or a start that failed), everything about it stays with the board's mate.
/// See `MateSession.startMissionMate` for the start itself and docs/missions.md.
@MainActor
enum MissionMates {
    /// Starts a mission's mate: board, mission, store, hand-off. Replaced in tests.
    typealias Starter = (_ boardID: UUID, _ missionID: UUID, _ store: AppStore, _ handoff: Bool) async throws -> MateLink
    /// Sends one message to a coordinator; `automated` is for Clawban's own notes (a Rex pane then fails closed while busy).
    typealias Sender = (_ link: MateLink, _ message: String, _ automated: Bool) async throws -> Void

    /// Missions whose mate is being started right now, so a second tap or tab switch never starts two.
    private(set) static var starting: Set<UUID> = []
    /// When a mission's mate last failed to start; a hand-off isn't tried again before `retryAfter`.
    static var failedAt: [UUID: Date] = [:]
    /// Missions the user was already told (in the Inbox) couldn't get their own mate this session.
    private static var reported: Set<UUID> = []
    static let retryAfter: TimeInterval = 300

    static let defaultSender: Sender = { link, message, automated in
        if link.effectiveRuntime == .rex {
            guard let runtime = MateSession.defaultRexRuntime?() else {
                throw T3Error(message: "Rex runtime is not enabled.")
            }
            try await runtime.sendToCoordinator(link, message: message, automated: automated)
        } else {
            try await T3Client.send(threadID: link.threadID, message: message)
        }
    }

    static let defaultStarter: Starter = { boardID, missionID, store, handoff in
        try await MateSession.startMissionMate(boardID: boardID, missionID: missionID, store: store, handoff: handoff,
                                               send: { link, message in try await defaultSender(link, message, true) })
    }

    /// The mission, still open, needs its own mate handed to it: it is past the proposal and has none (it was started
    /// before mission mates, or its mate couldn't start).
    static func needsHandOff(_ m: Mission) -> Bool {
        m.isOpen && m.phase != .proposed && (m.mate?.isSettled ?? true)
    }

    /// Opening the mission's tab now would hand it to its own mate: it needs one, no start is in flight, and the last
    /// failed try (if any) is older than `retryAfter`.
    static func willHandOff(_ m: Mission, now: Date = .now) -> Bool {
        guard needsHandOff(m), !starting.contains(m.id) else { return false }
        if let failed = failedAt[m.id], now.timeIntervalSince(failed) < retryAfter { return false }
        return true
    }

    /// Starts `missionID`'s mate unless it has one (returned as is). Returns nil when the mission is gone or closed,
    /// another start is in flight, or the start failed: the mission then stays with the board's mate and the user
    /// gets one Inbox note.
    @discardableResult
    static func ensureMate(boardID: UUID, missionID: UUID, store: AppStore, handoff: Bool,
                           start: Starter? = nil, now: Date = .now) async -> MateLink? {
        guard let m = store.board(boardID)?.allMissions.first(where: { $0.id == missionID }) else { return nil }
        if let own = m.mate, !own.isSettled { return own }
        guard m.isOpen, starting.insert(missionID).inserted else { return nil }
        defer { starting.remove(missionID) }
        do {
            let link = try await (start ?? defaultStarter)(boardID, missionID, store, handoff)
            failedAt[missionID] = nil
            return link
        } catch {
            failedAt[missionID] = now
            report(error, mission: m, boardID: boardID, store: store)
            return nil
        }
    }

    /// Called when the user opens a mission's tab: a mission started before mission mates gets its own mate, briefed
    /// from its phase, decisions, notes, plan and stages (`handoff: true`). Does nothing for proposals, closed
    /// missions, missions that already have a mate, and for `retryAfter` after a failed try.
    @discardableResult
    static func handOffIfNeeded(boardID: UUID, missionID: UUID, store: AppStore, start: Starter? = nil,
                                now: Date = .now) async -> MateLink? {
        guard let m = store.board(boardID)?.allMissions.first(where: { $0.id == missionID }),
              willHandOff(m, now: now) else { return nil }
        return await ensureMate(boardID: boardID, missionID: missionID, store: store, handoff: true, start: start, now: now)
    }

    /// Start planning: the proposal becomes the live mission, gets its own mate (`handoff: false`), and the mate is told
    /// the user started it; the board's mate gets a one-line note (`boardMateNote`) besides the message-board post. If
    /// the mate can't start, the board's mate gets the message instead (`fallback`), as before, and no note.
    static func startPlanning(boardID: UUID, missionID: UUID, store: AppStore, autonomy: MissionAutonomy,
                              start: Starter? = nil, sender: Sender? = nil,
                              fallback: @escaping (String) async -> Void) async {
        var started: Mission?
        store.updateMissions(boardID: boardID) { list in
            guard let i = list.firstIndex(where: { $0.id == missionID }), list[i].phase == .proposed else { return }
            list[i].phase = .planning
            list[i].autonomy = autonomy
            list[i].updatedAt = .now
            started = list[i]
        }
        guard let started else { return }
        store.setLiveMission(missionID, boardID: boardID)
        store.updateMatePanel(for: boardID) { $0.select(missionID: missionID); $0.tab = .chat }
        let message = Missions.startedMessage(started)
        if let link = await ensureMate(boardID: boardID, missionID: missionID, store: store, handoff: false, start: start) {
            store.appendMateMessage(MateMessage(from: MateMessage.boardMate, missionID: missionID,
                                                to: MateMessage.missionMate(started.title),
                                                text: "Mission started; it has its own mate."), to: boardID)
            do {
                try await (sender ?? defaultSender)(link, message, false)
            } catch {
                await fallback(message)
            }
            // The board's mate keeps track of missions: one line, so it knows this one is with its own mate.
            if let boardMate = store.board(boardID)?.mate, boardMate.threadID != link.threadID {
                try? await (sender ?? defaultSender)(boardMate, boardMateNote(started), true)
            }
        } else {
            await fallback(message)
        }
    }

    /// The board mate's one-line note that a mission started planning with its own mate.
    static func boardMateNote(_ m: Mission) -> String {
        "[Clawban] Mission \"\(m.title)\" started planning with its own mate."
    }

    /// Sends a message about one mission (from its cards in the mate panel) to the mission's own mate, else through
    /// `fallback` (the board mate's chat). A failed send to the mission's mate falls back too, so nothing is lost.
    static func send(_ message: String, missionID: UUID?, boardID: UUID, store: AppStore, sender: Sender? = nil,
                     fallback: @escaping (String) async -> Void) async {
        guard let id = missionID, let board = store.board(boardID),
              let m = board.allMissions.first(where: { $0.id == id }), let own = m.mate, !own.isSettled else {
            await fallback(message)
            return
        }
        do { try await (sender ?? defaultSender)(own, message, false) } catch { await fallback(message) }
    }

    /// The user can't do without knowing: the mission stays with the board's mate. One FYI per mission per session.
    private static func report(_ error: Error, mission m: Mission, boardID: UUID, store: AppStore) {
        guard reported.insert(m.id).inserted else { return }
        store.addInboxItem(InboxItem(kind: .fyi, summary: "Couldn't start a mate for mission \"\(m.title)\"",
                                     detail: "\(error.localizedDescription)\n\nThe board's mate keeps the mission for now. "
                                         + "Opening the mission's tab tries again in a few minutes."), to: boardID)
    }

    /// Clears the in-memory state; tests only.
    static func resetForTesting() {
        starting = []
        failedAt = [:]
        reported = []
    }
}
