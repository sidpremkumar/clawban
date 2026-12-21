import Foundation

/// Parsed details from a T3 missing-workspace / missing-worktree send error.
struct MissingWorkspaceDetails: Equatable, Sendable {
    var threadID: String?
    var branch: String?
    var worktreePath: String?
}

/// Classification of a chat error so the toast can present clear copy and actionable recovery.
enum ChatErrorKind: Equatable, Sendable {
    case missingWorkspace(MissingWorkspaceDetails)
    case missingThread
    case generic

    var isRecoverableSession: Bool {
        switch self {
        case .missingWorkspace, .missingThread: true
        case .generic: false
        }
    }
}

/// Identifies which conversation is displaying the error so recovery replaces the right thread.
enum ChatRecoveryRole: Equatable, Sendable {
    case captain
    case minion
    case missionMate(UUID)
    case cardAgent(UUID)
    case prChat
    case reviewBuddy

    /// Primary recovery button title.
    func primaryActionTitle(hasPendingDraft: Bool) -> String {
        switch self {
        case .captain: hasPendingDraft ? "New Captain & Send" : "Start New Captain"
        case .minion: hasPendingDraft ? "New Minion & Send" : "Start New Minion"
        case .missionMate: hasPendingDraft ? "New Mate & Send" : "Start New Mate"
        case .cardAgent: hasPendingDraft ? "New Agent & Send" : "Start New Agent"
        case .prChat: hasPendingDraft ? "New Chat & Send" : "Start New Chat"
        case .reviewBuddy: hasPendingDraft ? "New Buddy & Send" : "New Buddy Session"
        }
    }

    var supportsThreadSwitch: Bool {
        switch self {
        case .captain, .cardAgent: true
        case .minion, .missionMate, .prChat, .reviewBuddy: false
        }
    }

    var shortName: String {
        switch self {
        case .captain: "captain"
        case .minion: "minion"
        case .missionMate: "mission mate"
        case .cardAgent: "agent"
        case .prChat: "PR chat"
        case .reviewBuddy: "review buddy"
        }
    }

    func recoveredSuccessTitle(sentDraft: Bool) -> String {
        switch self {
        case .captain: sentDraft ? "Started new captain & sent your message" : "Started new captain session"
        case .minion: sentDraft ? "Started new minion & sent your message" : "Started new minion session"
        case .missionMate: sentDraft ? "Started new mission mate & sent your message" : "Started new mission mate"
        case .cardAgent: sentDraft ? "Started new agent with your message" : "Started new agent session"
        case .prChat: sentDraft ? "Started new PR chat & sent your message" : "Started new PR chat"
        case .reviewBuddy: sentDraft ? "Started new buddy session & sent your message" : "Started new buddy session"
        }
    }
}

/// Custom recovery handler supplied by specialized hosts like `PRChatPane`.
struct ChatCustomRecovery {
    var role: ChatRecoveryRole
    /// Launches a fresh thread and sends `draft`/`images` if present. Throws on failure.
    /// Returns `true` if the pending draft was sent as part of recovery.
    var recover: @MainActor (_ draft: String, _ images: [ComposerImage]) async throws -> Bool
}

/// Presentation model built from a chat error, independent of SwiftUI so it can be unit-tested directly.
struct ChatErrorPresentation: Equatable, Sendable {
    var kind: ChatErrorKind
    var tone: ToastTone
    var title: String
    var detail: String
    var rawDetail: String
    var primaryActionTitle: String?
    var showsSwitchThread: Bool
    var isPersistent: Bool
}

/// Pure classification, copy, and coordinator/agent recovery orchestration for chat errors.
enum ChatErrorRecovery {
    /// Classifies a raw T3/Rex chat error into a missing-workspace, missing-thread, or generic error.
    static func classify(_ message: String) -> ChatErrorKind {
        let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
        let lower = trimmed.lowercased()

        let isMissingWorkspace =
            lower.contains("recreate the missing workspace")
            || lower.contains("could not recreate the worktree")
            || lower.contains("couldn't recreate the worktree")
            || (lower.contains("missing workspace") && (lower.contains("thread") || lower.contains("worktree") || lower.contains("not sent")))
            || (lower.contains("worktree") && (lower.contains("does not exist") || lower.contains("no longer exists") || lower.contains("missing")))

        if isMissingWorkspace {
            return .missingWorkspace(parseMissingWorkspace(trimmed))
        }

        let isMissingThread =
            lower.contains("thread not found")
            || lower.contains("no thread")
            || lower.contains("no longer available")
            || (lower.contains("thread") && lower.contains("not found"))
            || (lower.contains("thread") && lower.contains("does not exist"))

        if isMissingThread {
            return .missingThread
        }

        return .generic
    }

    static func parseMissingWorkspace(_ message: String) -> MissingWorkspaceDetails {
        let threadID = firstCapture(
            in: message,
            pattern: #"of thread\s+([A-Za-z0-9:_-]+)"#
        )
        let branch = firstCapture(
            in: message,
            pattern: #"for branch\s+['"]([^'"]+)['"]"#
        )
        let rawPath = firstCapture(
            in: message,
            pattern: #"\bat\s+(/[^\s]+)"#
        )
        let worktreePath = rawPath.map { path -> String in
            var cleaned = path
            while cleaned.hasSuffix(".") || cleaned.hasSuffix(",") || cleaned.hasSuffix(")") {
                cleaned.removeLast()
            }
            return cleaned
        }
        return MissingWorkspaceDetails(threadID: threadID, branch: branch, worktreePath: worktreePath)
    }

    static func presentation(
        for message: String,
        role: ChatRecoveryRole,
        hasPendingDraft: Bool,
        canStartFreshSession: Bool,
        canSwitchThread: Bool
    ) -> ChatErrorPresentation {
        let raw = message.trimmingCharacters(in: .whitespacesAndNewlines)
        let kind = classify(raw)
        switch kind {
        case .missingWorkspace(let details):
            let branchClause = details.branch.map { " for '\($0)'" } ?? ""
            let detail = canStartFreshSession
                ? "T3 couldn't recreate the worktree\(branchClause), so your message wasn't sent. Start a fresh \(role.shortName) to continue."
                : "T3 couldn't recreate the worktree\(branchClause), so your message wasn't sent."
            return ChatErrorPresentation(
                kind: kind,
                tone: .warning,
                title: "Workspace missing",
                detail: detail,
                rawDetail: raw,
                primaryActionTitle: canStartFreshSession ? role.primaryActionTitle(hasPendingDraft: hasPendingDraft) : nil,
                showsSwitchThread: canSwitchThread && role.supportsThreadSwitch,
                isPersistent: true
            )

        case .missingThread:
            let detail = canStartFreshSession
                ? "T3 can't find this thread anymore. Start a fresh \(role.shortName) to continue."
                : "T3 can't find this thread anymore."
            return ChatErrorPresentation(
                kind: kind,
                tone: .warning,
                title: "Thread unavailable",
                detail: detail,
                rawDetail: raw,
                primaryActionTitle: canStartFreshSession ? role.primaryActionTitle(hasPendingDraft: hasPendingDraft) : nil,
                showsSwitchThread: canSwitchThread && role.supportsThreadSwitch,
                isPersistent: true
            )

        case .generic:
            let (title, detail) = splitGenericMessage(raw)
            return ChatErrorPresentation(
                kind: kind,
                tone: .warning,
                title: title,
                detail: detail,
                rawDetail: raw,
                primaryActionTitle: nil,
                showsSwitchThread: false,
                isPersistent: false
            )
        }
    }

    /// Moves any unsent draft and attachments from `oldChat` to `newChat` without overwriting text already typed in `newChat`.
    @MainActor
    static func transferDraft(from oldChat: MateChat, to newChat: MateChat) {
        guard oldChat !== newChat else { return }
        let draft = oldChat.draft
        let images = oldChat.draftImages
        guard !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !images.isEmpty else { return }
        if newChat.draft.isEmpty && newChat.draftImages.isEmpty {
            newChat.draft = draft
            newChat.draftImages = images
            oldChat.draft = ""
            oldChat.draftImages = []
        }
    }

    /// Replaces a broken Captain, Minion, or Mission Mate session, migrates PR watches and outbox state,
    /// and forwards any unsent draft (or last failed send) to the new thread.
    @MainActor
    static func recoverCoordinator(
        role: SessionRecycler.TargetRole,
        boardID: UUID,
        oldChat: MateChat,
        store: AppStore,
        agents: AgentMonitor,
        startMate: @escaping () async throws -> MateLink,
        chatForLink: ((MateLink) -> MateChat)? = nil
    ) async throws -> (newLink: MateLink, sentDraft: Bool) {
        let pending = oldChat.pendingMessageForRecovery()
        let oldThreadID = oldChat.threadID

        let newLink = try await startMate()

        if newLink.threadID != oldThreadID {
            store.rekeyPRWatches(boardID: boardID, from: oldThreadID, to: newLink.threadID)
            agents.migrateCoordinatorThread(from: oldThreadID, to: newLink.threadID)
        }
        oldChat.clearError()

        guard let pending else {
            return (newLink, false)
        }

        let currentBoard = store.board(boardID)
        let newChat = chatForLink?(newLink) ?? MateChat.forAgent(
            newLink.threadID,
            runtime: newLink.effectiveRuntime,
            rex: newLink.rex,
            workspaceRoot: currentBoard?.rex?.repoPath,
            rexRuntime: agents.rexRuntime
        )
        oldChat.clearPendingMessageAfterRecovery()

        let note: InboxActions.ComposerNote
        if let currentBoard, role != .minion {
            note = InboxActions.composerNote(board: currentBoard, threadID: newLink.threadID, cards: store.cards(in: boardID))
        } else {
            note = InboxActions.ComposerNote()
        }
        let sentAt = Date.now
        let sent = await newChat.send(pending.text, images: pending.images, note: note.text)
        if sent {
            store.markInboxDigested(note.firstTold, boardID: boardID, at: sentAt)
            store.markInboxUserSpoke(note.spokeAbout, boardID: boardID, at: sentAt)
            return (newLink, true)
        } else {
            if newChat.draft.isEmpty && newChat.draftImages.isEmpty {
                newChat.draft = pending.text
                newChat.draftImages = pending.images
            }
            return (newLink, false)
        }
    }

    private static func splitGenericMessage(_ raw: String) -> (title: String, detail: String) {
        let prefixes = [
            "Couldn't change model:",
            "Couldn't stop the agent:",
            "Couldn't steer the message in:",
            "Couldn't send the message now:",
            "Couldn't remove the queued message:",
        ]
        for prefix in prefixes where raw.hasPrefix(prefix) {
            let title = String(prefix.dropLast())
            let detail = raw.dropFirst(prefix.count).trimmingCharacters(in: .whitespacesAndNewlines)
            return (title, detail.isEmpty ? raw : detail)
        }
        return ("Message not sent", raw)
    }

    private static func firstCapture(in text: String, pattern: String) -> String? {
        guard let regex = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else { return nil }
        let range = NSRange(text.startIndex..., in: text)
        guard let match = regex.firstMatch(in: text, range: range),
              match.numberOfRanges > 1,
              let captureRange = Range(match.range(at: 1), in: text) else {
            return nil
        }
        let value = String(text[captureRange]).trimmingCharacters(in: .whitespacesAndNewlines)
        return value.isEmpty ? nil : value
    }
}
