import Foundation

/// Each mission's own mate: started at Start planning, or handed an older mission the first time its tab opens.
/// Until a mission has one (older missions, or a start that failed), everything about it stays with the board's captain.
/// See `MateSession.startMissionMate` for the start itself and docs/missions.md.
@MainActor
enum MissionMates {
    /// Starts a mission's mate: board, mission, store, hand-off. Replaced in tests.
    typealias Starter = (_ boardID: UUID, _ missionID: UUID, _ store: AppStore, _ handoff: Bool) async throws -> MateLink
    /// Sends one message to a coordinator; `automated` is for Clawban's own notes (a Rex pane then fails closed while busy).
    typealias Sender = (_ link: MateLink, _ message: String, _ automated: Bool) async throws -> Void

    /// Missions whose captain is being started right now, so a second tap or tab switch never starts two.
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
    /// before mission mates, or its captain couldn't start).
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

    /// Starts `missionID`'s captain unless it has one (returned as is). Returns nil when the mission is gone or closed,
    /// another start is in flight, or the start failed: the mission then stays with the board's captain and the user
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
    /// missions, missions that already have a captain, and for `retryAfter` after a failed try.
    @discardableResult
    static func handOffIfNeeded(boardID: UUID, missionID: UUID, store: AppStore, start: Starter? = nil,
                                now: Date = .now) async -> MateLink? {
        guard let m = store.board(boardID)?.allMissions.first(where: { $0.id == missionID }),
              willHandOff(m, now: now) else { return nil }
        return await ensureMate(boardID: boardID, missionID: missionID, store: store, handoff: true, start: start, now: now)
    }

    /// Start planning: the proposal becomes the live mission, gets its own mate (`handoff: false`), and the captain is told
    /// the user started it; the board's captain gets a one-line note (`boardMateNote`) besides the message-board post. If
    /// the captain can't start, the board's captain gets the message instead (`fallback`), as before, and no note.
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
            // The board's captain keeps track of missions: one line, so it knows this one is with its own mate.
            if let boardMate = store.board(boardID)?.mate, boardMate.threadID != link.threadID {
                try? await (sender ?? defaultSender)(boardMate, boardMateNote(started), true)
            }
        } else {
            await fallback(message)
        }
    }

    /// The board captain's one-line note that a mission started planning with its own mate.
    static func boardMateNote(_ m: Mission) -> String {
        "[Clawban] Mission \"\(m.title)\" started planning with its own mate."
    }

    /// Sends a message about one mission (from its cards in the captain panel) to the mission's own mate, else through
    /// `fallback` (the board captain's chat). A failed send to the mission's mate falls back too, so nothing is lost.
    static func send(_ message: String, missionID: UUID?, boardID: UUID, store: AppStore, sender: Sender? = nil,
                     fallback: @escaping (String) async -> Void) async {
        guard let id = missionID, let board = store.board(boardID),
              let m = board.allMissions.first(where: { $0.id == id }), let own = m.mate, !own.isSettled else {
            await fallback(message)
            return
        }
        do { try await (sender ?? defaultSender)(own, message, false) } catch { await fallback(message) }
    }

    /// The user can't do without knowing: the mission stays with the board's captain. One FYI per mission per session.
    private static func report(_ error: Error, mission m: Mission, boardID: UUID, store: AppStore) {
        guard reported.insert(m.id).inserted else { return }
        store.addInboxItem(InboxItem(kind: .fyi, summary: "Couldn't start a captain for mission \"\(m.title)\"",
                                     detail: "\(error.localizedDescription)\n\nThe board's captain keeps the mission for now. "
                                         + "Opening the mission's tab tries again in a few minutes."), to: boardID)
    }

    /// Clears the in-memory state; tests only.
    static func resetForTesting() {
        starting = []
        failedAt = [:]
        reported = []
    }
}

extension MissionMates {
    /// Which conversation a tab of the captain panel's Chat shows (docs/missions.md, "Missions live in the captain chat").
    enum ChatRoute: Equatable {
        /// The Board tab: the board's captain.
        case board
        /// A mission with its own mate: that captain's thread, so the composer talks to it.
        case own(MateLink)
        /// A mission still with the board's captain: one from before mission mates (handed over when its tab opens) or
        /// one whose captain couldn't start. `handingOff` while a hand-off is under way or about to be.
        case boardFallback(handingOff: Bool)

        /// The mission mate's link, when the tab shows its own mate.
        var missionMate: MateLink? {
            if case .own(let link) = self { return link }
            return nil
        }

        /// The small note in the mission's header while it is on the board's captain; nil otherwise.
        var note: String? {
            guard case .boardFallback(let handingOff) = self else { return nil }
            return handingOff ? "handing off…" : "with board captain"
        }
    }

    /// The conversation for the selected tab: `mission` nil is the Board tab. A mission with an unsettled captain shows it;
    /// otherwise the board's captain, "handing off" while a start is in flight or one was never tried (opening the tab
    /// starts it), and "with board captain" after a failed try (until the tab is opened again after `retryAfter`).
    static func chatRoute(for mission: Mission?, now: Date = .now) -> ChatRoute {
        guard let m = mission else { return .board }
        if let own = m.mate, !own.isSettled { return .own(own) }
        let handingOff = starting.contains(m.id) || (willHandOff(m, now: now) && failedAt[m.id] == nil)
        return .boardFallback(handingOff: handingOff)
    }
}

/// The user's side of a board's message board (`Board.mateMessages`): who they can write to, and sending it. The captain and mates
/// post with `clawban_post_to_board` and `clawban_tell_mission_mate`; the user writes from the Crew section.
@MainActor
enum MateBoardPost {
    struct Recipient: Identifiable, Hashable {
        /// "board", or the mission's id.
        var id: String
        /// What the picker shows.
        var label: String
        /// Who the message is to on the board (`MateMessage.boardMate` or `MateMessage.missionMate(title)`).
        var to: String
        var missionID: UUID?
        var link: MateLink
    }

    static let boardID = "board"

    /// The board's captain (when it has one), then each open mission that has its own mate (not settled), in board order.
    static func recipients(board: Board) -> [Recipient] {
        var out: [Recipient] = []
        if let mate = board.mate {
            out.append(Recipient(id: boardID, label: "Board captain", to: MateMessage.boardMate, missionID: nil, link: mate))
        }
        for m in board.allMissions where m.isOpen {
            guard let own = m.mate, !own.isSettled else { continue }
            out.append(Recipient(id: m.id.uuidString, label: m.title, to: MateMessage.missionMate(m.title),
                                 missionID: m.id, link: own))
        }
        return out
    }

    /// What the captain receives, so it knows the user wrote it on the message board and how to answer.
    static func deliveredText(_ body: String, to r: Recipient) -> String {
        let how = r.missionID == nil
            ? "Answer in your chat; reach a mission's mate with clawban_tell_mission_mate."
            : "Answer in your chat; tell the board's captain with clawban_post_to_board if it concerns it."
        return "[Message board] From the user: \(body)\n(They wrote this on the board's message board. \(how))"
    }

    /// Records the user's message on the board, then sends it to the recipient's thread. Returns an error to show, or
    /// nil (also for blank text, which is neither saved nor sent). The message stays on the board when the send fails.
    @discardableResult
    static func send(_ text: String, to r: Recipient, boardID: UUID, store: AppStore,
                     sender: MissionMates.Sender? = nil) async -> String? {
        let body = String(text.trimmingCharacters(in: .whitespacesAndNewlines).prefix(MateMessage.textLimit))
        guard !body.isEmpty else { return nil }
        store.appendMateMessage(MateMessage(from: MateMessage.user, missionID: r.missionID, to: r.to, text: body), to: boardID)
        do {
            try await (sender ?? MissionMates.defaultSender)(r.link, deliveredText(body, to: r), false)
            return nil
        } catch {
            return "Saved on the board, but couldn't reach \(r.missionID == nil ? "the board's captain" : "\"\(r.label)\"'s captain"): "
                + error.localizedDescription
        }
    }

    /// A shorter name for a row: "mission mate: Offline mode" reads "mission mate" when the row is tagged with the mission.
    static func shortName(_ who: String?, tagged: Bool) -> String {
        guard let who else { return "everyone" }
        if tagged, who.hasPrefix("mission mate: ") { return "mission mate" }
        return who
    }
}
