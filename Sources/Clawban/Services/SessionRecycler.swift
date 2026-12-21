import Foundation
import os

/// Digest-gated, atomic coordinator session recycler (S8).
///
/// Enforces:
/// 1. Session-bound digest provenance (`HandoffDigestProvenance`, NEVER `Mission.updatedAt`) written by the live
///    session within 2 hours and containing Goal, Current state, Open items, Next action, and Blockers.
/// 2. Split replacement launch from installation so the old coordinator is never revoked prematurely.
/// 3. Synchronous `@MainActor` cutover swapping `MateLink` with `instructionsVersion` explicitly preserved,
///    moving `CoordinatorOutbox` batches (`move(from:to:)`), and re-keying `PRWatches` and `awaitingReply`.
/// 4. Post-cutover verification that the replacement is still current before settling/revoking the old session.
@MainActor
enum SessionRecycler {
    private static let log = Logger(subsystem: "Clawban", category: "SessionRecycler")

    /// Maximum age of a handoff digest before a fresh one is required (2 hours, matching RecycleGuard).
    nonisolated static let maxDigestAge: TimeInterval = 2 * 3600

    /// Which coordinator link on a board is being recycled.
    enum TargetRole: Equatable, Hashable, Sendable {
        case mate
        case minion
        case missionMate(UUID)

        var label: String {
            switch self {
            case .mate: "captain"
            case .minion: "minion"
            case .missionMate: "mission mate"
            }
        }
    }

    /// Required sections that every handoff digest must include with non-empty content.
    enum RequiredSection: String, CaseIterable, Equatable, Hashable, Sendable {
        case goal
        case currentState
        case openItems
        case nextAction
        case blockers

        var label: String {
            switch self {
            case .goal: "Goal"
            case .currentState: "Current state"
            case .openItems: "Open items"
            case .nextAction: "Next action"
            case .blockers: "Blockers"
            }
        }

        fileprivate var headerAliases: [String] {
            switch self {
            case .goal: ["goal", "objective"]
            case .currentState: ["current state", "state", "status", "where things stand"]
            case .openItems: ["open items", "open work", "in progress", "remaining", "open"]
            case .nextAction: ["next action", "next step", "next steps", "next"]
            case .blockers: ["blockers", "blocked", "risks", "waiting on"]
            }
        }
    }

    /// Result of validating the current session's handoff digest.
    enum DigestStatus: Equatable, Sendable {
        case fresh(provenance: HandoffDigestProvenance, content: String)
        case missing
        case wrongSession(expected: String, found: String, provenance: HandoffDigestProvenance)
        case stale(provenance: HandoffDigestProvenance, ageSeconds: TimeInterval)
        case incomplete(provenance: HandoffDigestProvenance, missingSections: [RequiredSection])

        var isFresh: Bool {
            if case .fresh = self { return true }
            return false
        }

        var provenance: HandoffDigestProvenance? {
            switch self {
            case .fresh(let p, _), .wrongSession(_, _, let p), .stale(let p, _), .incomplete(let p, _):
                return p
            case .missing:
                return nil
            }
        }

        var humanSummary: String {
            switch self {
            case .fresh(let p, _):
                return "Fresh handoff digest from live session \(p.sessionID)"
            case .missing:
                return "No handoff digest written by this session yet."
            case .wrongSession(_, let found, _):
                return "Latest digest was written by an older session (\(found)), not the live session."
            case .stale(_, let age):
                let mins = max(1, Int(age / 60))
                let label = mins >= 120 ? "\(mins / 60)h \(mins % 60)m" : "\(mins)m"
                return "Latest digest is \(label) old (must be within 2h)."
            case .incomplete(_, let missing):
                let names = missing.map(\.label).joined(separator: ", ")
                return "Digest is missing required sections: \(names)."
            }
        }
    }

    /// Outcome of a manual "Recycle with Digest" attempt.
    enum RecycleOutcome: Equatable, Sendable {
        case waitingForFreshDigest(reason: DigestStatus, promptSentAt: Date)
        case recycled(oldThreadID: String, newThreadID: String, oldThreadSettled: Bool, provenance: HandoffDigestProvenance)
        case abortedStaleCurrentSession(expectedOldThreadID: String, actualThreadID: String?)
    }

    /// Injectable I/O dependencies so unit tests and `-demo` mode exercise the full recycle state machine
    /// without launching real T3/Rex processes.
    struct Dependencies {
        var digestsDirectory: URL
        var now: @MainActor () -> Date
        var sendPrompt: @MainActor (_ link: MateLink, _ message: String) async throws -> Void
        /// Launches a replacement T3 thread WITHOUT installing it on `store` or settling the old thread.
        var launchT3: @MainActor (_ projectID: String, _ title: String, _ prompt: String, _ model: T3ModelChoice?) async throws -> (id: String, link: String?)
        /// Launches a replacement Rex coordinator WITHOUT revoking the old coordinator.
        var launchRex: @MainActor (_ role: MCPCallerRole, _ board: Board, _ prompt: String, _ windowLabel: String?) async throws -> MateLink
        /// Settles an old T3 thread after verified cutover.
        var settleT3: @MainActor (_ threadID: String) async throws -> Void
        /// Revokes an old Rex coordinator after verified cutover.
        var revokeRex: @MainActor (_ link: MateLink) -> Void
        /// Optional hook run after atomic cutover and immediately before verifying replacement currency (tests).
        var beforeSettleVerify: (@MainActor () async -> Void)?

        static func live(agents: AgentMonitor, digestsDirectory: URL = SessionRecycler.digestsDirectory) -> Dependencies {
            Dependencies(
                digestsDirectory: digestsDirectory,
                now: { agents.now() },
                sendPrompt: { link, message in
                    try await agents.sendToCoordinator(link, message)
                },
                launchT3: { projectID, title, prompt, model in
                    try await T3Client.startThread(projectID: projectID, title: title, prompt: prompt,
                                                   baseBranch: nil, branch: nil, model: model)
                },
                launchRex: { role, board, prompt, windowLabel in
                    guard let runtime = agents.rexRuntime ?? MateSession.defaultRexRuntime?() else {
                        throw T3Error(message: "Enable Rex Runtime in Settings before recycling a Rex coordinator.")
                    }
                    return try await runtime.startCoordinator(role: role, board: board, prompt: prompt,
                                                              windowLabel: windowLabel)
                },
                settleT3: { threadID in
                    guard agents.canSettle() else {
                        throw T3Error(message: "Clawban isn't connected to T3 to settle the old thread.")
                    }
                    try await agents.settleThread(threadID, true)
                },
                revokeRex: { link in
                    agents.rexRuntime?.revokeCoordinator(link)
                },
                beforeSettleVerify: nil
            )
        }
    }

    // MARK: - Digest file paths & parsing

    nonisolated static var digestsDirectory: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Clawban/digests", isDirectory: true)
    }

    nonisolated static func digestFileURL(for boardID: UUID, directory: URL = digestsDirectory) -> URL {
        directory.appendingPathComponent("\(boardID.uuidString).md")
    }

    /// Reads an optional `Session: <id>` provenance header from a markdown digest file.
    nonisolated static func parseSessionHeader(in markdown: String) -> String? {
        for rawLine in markdown.split(separator: "\n", maxSplits: 16, omittingEmptySubsequences: false) {
            let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            let stripped = line.replacingOccurrences(of: "**", with: "")
                .replacingOccurrences(of: "`", with: "")
            let lower = stripped.lowercased()
            let prefixes = ["session:", "session_id:", "session id:", "digest_session_id:"]
            for prefix in prefixes where lower.hasPrefix(prefix) {
                let value = stripped.dropFirst(prefix.count).trimmingCharacters(in: .whitespacesAndNewlines)
                if !value.isEmpty { return value }
            }
        }
        return nil
    }

    /// Strips HTML tags into plain lines so HTML canvases can be checked for required handoff digest sections.
    nonisolated static func stripHTML(_ html: String) -> String {
        let withNewlines = html
            .replacingOccurrences(of: "(?i)<(br|/p|/div|/h[1-6]|/li|/tr)\\b[^>]*>", with: "\n", options: .regularExpression)
            .replacingOccurrences(of: "(?i)<(h[1-6]|li|p|div)\\b[^>]*>", with: "\n", options: .regularExpression)
        let stripped = withNewlines.replacingOccurrences(of: "<[^>]+>", with: " ", options: .regularExpression)
        return stripped
            .replacingOccurrences(of: "&amp;", with: "&")
            .replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">")
            .replacingOccurrences(of: "&nbsp;", with: " ")
    }

    /// Returns any required handoff digest sections missing (or empty) in `text`.
    nonisolated static func missingSections(in rawText: String) -> [RequiredSection] {
        let lines = rawText.components(separatedBy: .newlines)
        var present: Set<RequiredSection> = []

        for (index, rawLine) in lines.enumerated() {
            let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { continue }
            guard let (section, inlineRemainder) = matchSectionHeading(trimmed) else { continue }
            if !inlineRemainder.isEmpty {
                present.insert(section)
                continue
            }
            // Look ahead for non-empty content before the next heading.
            var cursor = index + 1
            while cursor < lines.count {
                let next = lines[cursor].trimmingCharacters(in: .whitespacesAndNewlines)
                if next.isEmpty { cursor += 1; continue }
                if matchSectionHeading(next) != nil || next.hasPrefix("#") { break }
                present.insert(section)
                break
            }
        }

        return RequiredSection.allCases.filter { !present.contains($0) }
    }

    nonisolated private static func matchSectionHeading(_ line: String) -> (RequiredSection, String)? {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        let isExplicitHeading = trimmed.hasPrefix("#") || trimmed.hasPrefix("**") || trimmed.hasPrefix("__")
        var cleaned = trimmed
        // Strip leading markdown heading markers (`#`), list bullets (`-`, `*`), and bold/italic markers.
        while cleaned.hasPrefix("#") || cleaned.hasPrefix("-") || cleaned.hasPrefix("*") || cleaned.hasPrefix("•") {
            cleaned.removeFirst()
            cleaned = cleaned.trimmingCharacters(in: .whitespaces)
        }
        cleaned = cleaned.replacingOccurrences(of: "**", with: "")
            .replacingOccurrences(of: "__", with: "")
            .trimmingCharacters(in: .whitespaces)
        let lower = cleaned.lowercased()

        for section in RequiredSection.allCases {
            for alias in section.headerAliases {
                if lower.hasPrefix(alias + ":") {
                    let remainder = cleaned.dropFirst(alias.count + 1).trimmingCharacters(in: .whitespacesAndNewlines)
                    return (section, remainder)
                }
                if lower.hasPrefix(alias + " —") || lower.hasPrefix(alias + " -") {
                    let remainder = cleaned.dropFirst(alias.count + 2).trimmingCharacters(in: .whitespacesAndNewlines)
                    return (section, remainder)
                }
                if lower == alias || lower == alias + ":" {
                    // Unformatted plain lines (e.g. body text "In progress") only match canonical section names,
                    // whereas markdown headings / bold labels match all aliases.
                    if isExplicitHeading || lower == section.label.lowercased() {
                        return (section, "")
                    }
                }
            }
        }
        return nil
    }

    // MARK: - Live link & provenance inspection

    static func liveLink(on board: Board, role: TargetRole) -> MateLink? {
        switch role {
        case .mate:
            return board.mate
        case .minion:
            return board.minion
        case .missionMate(let missionID):
            return board.allMissions.first(where: { $0.id == missionID })?.mate
        }
    }

    static func storedProvenance(on board: Board, role: TargetRole) -> HandoffDigestProvenance? {
        switch role {
        case .mate:
            return board.handoffDigest
        case .minion:
            return board.minionHandoffDigest
        case .missionMate(let missionID):
            return board.allMissions.first(where: { $0.id == missionID })?.handoffDigest
        }
    }

    /// Evaluates whether the live session for `role` has a fresh, complete, session-bound handoff digest.
    /// Explicitly ignores `Mission.updatedAt`; checks only `HandoffDigestProvenance` and the board digest file
    /// (`~/Library/Application Support/Clawban/digests/<boardID>.md`) with session-bound provenance.
    static func checkDigest(
        board: Board,
        role: TargetRole,
        liveLink: MateLink,
        store: AppStore,
        now: Date = .now,
        digestsDirectory: URL = digestsDirectory
    ) -> DigestStatus {
        let candidate = resolveCandidateDigest(
            board: board,
            role: role,
            liveLink: liveLink,
            store: store,
            digestsDirectory: digestsDirectory
        )
        guard let (provenance, content) = candidate else {
            return .missing
        }

        // 1. Session-bound provenance check (never satisfied by another/older session).
        guard provenance.sessionID == liveLink.threadID else {
            return .wrongSession(expected: liveLink.threadID, found: provenance.sessionID, provenance: provenance)
        }

        // 2. Freshness check (within 2h).
        let age = now.timeIntervalSince(provenance.writtenAt)
        if age > maxDigestAge || age < -300 {
            return .stale(provenance: provenance, ageSeconds: max(0, age))
        }

        // 3. Required sections check (goal, current state, open items, next action, blockers).
        let missing = missingSections(in: content)
        if !missing.isEmpty {
            return .incomplete(provenance: provenance, missingSections: missing)
        }

        return .fresh(provenance: provenance, content: content)
    }

    private static func resolveCandidateDigest(
        board: Board,
        role: TargetRole,
        liveLink: MateLink,
        store: AppStore,
        digestsDirectory: URL
    ) -> (HandoffDigestProvenance, String)? {
        var candidates: [(HandoffDigestProvenance, String)] = []

        if let stored = storedProvenance(on: board, role: role),
           let text = loadDigestContent(for: stored.pathOrCanvasID, board: board, store: store, digestsDirectory: digestsDirectory) {
            candidates.append((stored, text))
        }

        // Also inspect the board digest markdown file on disk (`digests/<boardID>.md`).
        let fileURL = digestFileURL(for: board.id, directory: digestsDirectory)
        if let attrs = try? FileManager.default.attributesOfItem(atPath: fileURL.path),
           let mtime = attrs[.modificationDate] as? Date,
           let raw = try? String(contentsOf: fileURL, encoding: .utf8),
           !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            if let headerSession = parseSessionHeader(in: raw) {
                let prov = HandoffDigestProvenance(sessionID: headerSession, writtenAt: mtime, pathOrCanvasID: fileURL.path)
                candidates.append((prov, raw))
            } else if let stored = storedProvenance(on: board, role: role), stored.pathOrCanvasID == fileURL.path {
                let prov = HandoffDigestProvenance(sessionID: stored.sessionID, writtenAt: max(stored.writtenAt, mtime), pathOrCanvasID: fileURL.path)
                candidates.append((prov, raw))
            } else {
                // Disk file with no session header cannot prove live-session provenance.
                let prov = HandoffDigestProvenance(sessionID: "unattributed-file", writtenAt: mtime, pathOrCanvasID: fileURL.path)
                candidates.append((prov, raw))
            }
        }

        guard !candidates.isEmpty else { return nil }
        // Prefer candidates bound to the live session (newest first), otherwise newest candidate for clear diagnostics.
        let matchingLive = candidates.filter { $0.0.sessionID == liveLink.threadID }
        if let bestLive = matchingLive.max(by: { $0.0.writtenAt < $1.0.writtenAt }) {
            return bestLive
        }
        return candidates.max(by: { $0.0.writtenAt < $1.0.writtenAt })
    }

    private static func loadDigestContent(
        for pathOrCanvasID: String,
        board: Board,
        store: AppStore,
        digestsDirectory: URL
    ) -> String? {
        if pathOrCanvasID.hasPrefix("mission-notes:") {
            let rawID = String(pathOrCanvasID.dropFirst("mission-notes:".count))
            guard let missionID = UUID(uuidString: rawID),
                  let notes = board.allMissions.first(where: { $0.id == missionID })?.notes,
                  !notes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
            return notes
        }
        if pathOrCanvasID.hasPrefix("canvas:") {
            let canvasID = String(pathOrCanvasID.dropFirst("canvas:".count))
            guard let html = store.canvasHTML(id: canvasID), !html.isEmpty else { return nil }
            return stripHTML(html)
        }
        if board.boardCanvases.contains(where: { $0.id == pathOrCanvasID }),
           let html = store.canvasHTML(id: pathOrCanvasID), !html.isEmpty {
            return stripHTML(html)
        }
        // Board digest file path.
        let expectedPath = digestFileURL(for: board.id, directory: digestsDirectory).standardizedFileURL.path
        let candidatePath = URL(fileURLWithPath: pathOrCanvasID).standardizedFileURL.path
        guard candidatePath == expectedPath || candidatePath.hasPrefix(digestsDirectory.standardizedFileURL.path + "/"),
              let raw = try? String(contentsOfFile: candidatePath, encoding: .utf8),
              !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return nil
        }
        return raw
    }

    // MARK: - Prompts

    /// One-line prompt sent to the live coordinator when its digest is missing, stale, or incomplete.
    static func digestRequestPrompt(
        board: Board,
        role: TargetRole,
        liveLink: MateLink,
        digestsDirectory: URL = digestsDirectory
    ) -> String {
        let digestPath = digestFileURL(for: board.id, directory: digestsDirectory).path
        switch role {
        case .missionMate(let missionID):
            let title = board.allMissions.first(where: { $0.id == missionID })?.title ?? "this mission"
            return "[Clawban] Context is high and you're queued for recycle: write a fresh handoff digest for \"\(title)\" in mission notes (`clawban_update_mission`), your mission canvas (`clawban_canvas_publish`), or `\(digestPath)` (with `Session: \(liveLink.threadID)`) covering Goal, Current state, Open items, Next action, and Blockers."
        case .mate, .minion:
            return "[Clawban] Context is high and you're queued for recycle: write a fresh handoff digest to `\(digestPath)` (include `Session: \(liveLink.threadID)`) or update the board canvas (`clawban_canvas_publish`) covering Goal, Current state, Open items, Next action, and Blockers."
        }
    }

    /// Replacement coordinator prompt seeded with the handoff digest/canvas and active mission decisions/notes.
    static func replacementPrompt(
        board: Board,
        role: TargetRole,
        provenance: HandoffDigestProvenance,
        digestContent: String,
        cards: [Card]
    ) -> String {
        let basePrompt: String
        switch role {
        case .mate:
            basePrompt = MateSession.prompt(for: board, role: board.minion == nil ? .mate : .mateWithMinion)
        case .minion:
            basePrompt = MateSession.prompt(for: board, role: .minion)
        case .missionMate(let missionID):
            if let mission = board.allMissions.first(where: { $0.id == missionID }) {
                basePrompt = MateSession.missionMatePrompt(for: board, mission: mission, cards: cards, handoff: true)
            } else {
                basePrompt = MateSession.prompt(for: board)
            }
        }

        var handoffLines: [String] = []
        handoffLines.append("## Session Recycle Handoff")
        handoffLines.append("Read and continue from the handoff digest/canvas (`\(provenance.pathOrCanvasID)`), written by session `\(provenance.sessionID)` at \(provenance.writtenAt.formatted(.iso8601)).")
        let clippedDigest = digestContent.trimmingCharacters(in: .whitespacesAndNewlines)
        if !clippedDigest.isEmpty {
            let maxDigestChars = 4000
            let body = clippedDigest.count > maxDigestChars
                ? String(clippedDigest.prefix(maxDigestChars)) + "\n… (truncated; read full source at \(provenance.pathOrCanvasID))"
                : clippedDigest
            handoffLines.append("\n### Handoff Digest\n\(body)")
        }

        // Include open mission decisions & working notes so recycled coordinators never re-ask settled decisions.
        let relevantMissions: [Mission]
        switch role {
        case .missionMate(let id):
            relevantMissions = board.allMissions.filter { $0.id == id }
        case .mate, .minion:
            relevantMissions = board.allMissions.filter(\.isOpen)
        }
        let missionContext = relevantMissions.compactMap { m -> String? in
            var parts: [String] = []
            if !m.decisions.isEmpty {
                let dLines = m.decisions.map { "- \($0.tag): \($0.question) -> \($0.answer)" }.joined(separator: "\n")
                parts.append("Decisions:\n\(dLines)")
            }
            if let notes = m.notes?.trimmingCharacters(in: .whitespacesAndNewlines), !notes.isEmpty {
                parts.append("Notes:\n\(notes)")
            }
            guard !parts.isEmpty else { return nil }
            return "#### Mission: \(m.title) (\(m.phase.label))\n" + parts.joined(separator: "\n")
        }
        if !missionContext.isEmpty {
            handoffLines.append("\n### Active Mission Decisions & Notes\n" + missionContext.joined(separator: "\n\n"))
        }

        return basePrompt + "\n\n" + handoffLines.joined(separator: "\n")
    }

    // MARK: - Atomic digest-gated recycle

    /// Executes one manual "Recycle with Digest" pass:
    /// - If the live session lacks a fresh, complete, session-bound digest: sends a one-line prompt asking for one
    ///   and returns `.waitingForFreshDigest`.
    /// - If fresh: (a) launches replacement without revoking the old session, (b) atomically installs `MateLink`
    ///   preserving `instructionsVersion = MateUpdates.currentVersion`, (c) migrates `CoordinatorOutbox` via
    ///   `move(from:to:)`, re-keys `PRWatches` and `awaitingReply`, and (d) verifies the replacement is still current
    ///   before settling/revoking the old thread.
    @discardableResult
    static func recycle(
        boardID: UUID,
        role: TargetRole,
        store: AppStore,
        agents: AgentMonitor,
        dependencies: Dependencies? = nil
    ) async throws -> RecycleOutcome {
        let deps = dependencies ?? Dependencies.live(agents: agents)
        guard let board = store.board(boardID) else {
            throw T3Error(message: "That board no longer exists.")
        }
        guard let oldLink = liveLink(on: board, role: role) else {
            throw T3Error(message: "This board has no active \(role.label) session to recycle.")
        }

        let checkTime = deps.now()
        let status = checkDigest(
            board: board,
            role: role,
            liveLink: oldLink,
            store: store,
            now: checkTime,
            digestsDirectory: deps.digestsDirectory
        )

        guard case .fresh(let provenance, let digestContent) = status else {
            let prompt = digestRequestPrompt(board: board, role: role, liveLink: oldLink, digestsDirectory: deps.digestsDirectory)
            try await deps.sendPrompt(oldLink, prompt)
            return .waitingForFreshDigest(reason: status, promptSentAt: deps.now())
        }

        // Persist synced provenance if it came from a disk digest file with valid Session header.
        if storedProvenance(on: board, role: role) != provenance {
            store.setHandoffDigest(provenance, for: boardID, role: role)
        }

        // (a) Launch replacement thread/pane WITHOUT revoking or settling the old coordinator prematurely.
        let seedPrompt = replacementPrompt(
            board: board,
            role: role,
            provenance: provenance,
            digestContent: digestContent,
            cards: store.cards(in: boardID)
        )
        let preservedVersion = max(oldLink.instructionsVersion ?? MateUpdates.currentVersion, MateUpdates.currentVersion)
        var newLink: MateLink
        if board.rex != nil || oldLink.effectiveRuntime == .rex {
            let mcpRole: MCPCallerRole = role == .minion ? .minion : .mate
            let windowLabel: String?
            if case .missionMate(let missionID) = role,
               let mission = board.allMissions.first(where: { $0.id == missionID }) {
                windowLabel = MateSession.missionWindowLabel(mission)
            } else {
                windowLabel = nil
            }
            newLink = try await deps.launchRex(mcpRole, board, seedPrompt, windowLabel)
            newLink.instructionsVersion = preservedVersion
        } else {
            guard let t3 = board.t3 else {
                throw T3Error(message: "Link the board to a T3 Code project in Board Settings first.")
            }
            let title: String
            let modelRole: T3ThreadRole
            switch role {
            case .mate:
                title = MateTitle.title(board: board)
                modelRole = .mate
            case .minion:
                title = "\(MateSession.minionMarker): \(board.name)"
                modelRole = .minion
            case .missionMate(let missionID):
                let mission = board.allMissions.first(where: { $0.id == missionID })
                title = mission.map { MateSession.missionMateTitle($0, board: board) } ?? MateTitle.title(board: board)
                modelRole = .mate
            }
            let launched = try await deps.launchT3(
                t3.projectID,
                title,
                seedPrompt,
                T3Client.configuredModel(for: modelRole, board: board)
            )
            newLink = MateLink(
                threadID: launched.id,
                link: launched.link,
                startedAt: deps.now(),
                instructionsVersion: preservedVersion
            )
        }

        // Re-verify `oldLink` is still installed before swapping (guards against concurrent manual thread switch during launch).
        guard let preSwapBoard = store.board(boardID),
              liveLink(on: preSwapBoard, role: role)?.threadID == oldLink.threadID else {
            let actual = store.board(boardID).flatMap { liveLink(on: $0, role: role)?.threadID }
            Self.log.notice("Aborted recycle cutover for board \(boardID.uuidString, privacy: .public): coordinator changed from \(oldLink.threadID, privacy: .public) to \(actual ?? "nil", privacy: .public)")
            return .abortedStaleCurrentSession(expectedOldThreadID: oldLink.threadID, actualThreadID: actual)
        }

        // (b) + (c) Synchronous atomic cutover on @MainActor (zero suspension points between MateLink swap,
        // instructionsVersion preservation, PRWatches re-key, CoordinatorOutbox.move, and awaitingReply re-key).
        newLink.instructionsVersion = preservedVersion
        store.batch {
            switch role {
            case .mate:
                store.setMate(newLink, for: boardID)
            case .minion:
                store.setMinion(newLink, for: boardID)
            case .missionMate(let missionID):
                store.setMissionMate(newLink, missionID: missionID, boardID: boardID)
            }
            store.rekeyPRWatches(boardID: boardID, from: oldLink.threadID, to: newLink.threadID)
        }
        agents.migrateCoordinatorThread(from: oldLink.threadID, to: newLink.threadID)

        if let beforeVerify = deps.beforeSettleVerify {
            await beforeVerify()
        }

        // (d) Verify the replacement is STILL current before settling/revoking the old thread.
        guard let postSwapBoard = store.board(boardID),
              liveLink(on: postSwapBoard, role: role)?.threadID == newLink.threadID else {
            Self.log.notice("Skipped settling old session \(oldLink.threadID, privacy: .public): replacement \(newLink.threadID, privacy: .public) is no longer current")
            return .recycled(
                oldThreadID: oldLink.threadID,
                newThreadID: newLink.threadID,
                oldThreadSettled: false,
                provenance: provenance
            )
        }

        var settled = false
        if oldLink.effectiveRuntime == .rex {
            deps.revokeRex(oldLink)
            settled = true
        } else {
            do {
                try await deps.settleT3(oldLink.threadID)
                settled = true
            } catch {
                Self.log.error("Replacement \(newLink.threadID, privacy: .public) is live, but settling old thread \(oldLink.threadID, privacy: .public) failed: \(error.localizedDescription, privacy: .public)")
                settled = false
            }
        }

        return .recycled(
            oldThreadID: oldLink.threadID,
            newThreadID: newLink.threadID,
            oldThreadSettled: settled,
            provenance: provenance
        )
    }
}
