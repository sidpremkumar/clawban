import AppKit
import SwiftUI
import XCTest
@testable import Clawban

@MainActor
final class ChatErrorRecoveryAndToastTests: XCTestCase {
    private var tempDir: URL!

    override func setUp() {
        super.setUp()
        tempDir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-toast-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: tempDir)
        super.tearDown()
    }

    private func makeStore() -> AppStore {
        AppStore(fileURL: tempDir.appendingPathComponent("store-\(UUID().uuidString).json"))
    }

    // MARK: - Error Classification & Parsing

    func testClassifiesExactMissingWorkspaceErrorAndParsesBranchAndPath() {
        let raw = "Couldn't recreate the missing workspace of thread mcp:171c983f-55a4-4d6a-9b34-5dfa807b0a4c, "
            + "so the message was not sent. Could not recreate the worktree for branch 't3/manage-clawban-board' "
            + "at /Users/tanner/.t3/worktrees/web-app/t3-34dc9efc-58c0d098b752cbef."

        let kind = ChatErrorRecovery.classify(raw)
        XCTAssertEqual(
            kind,
            .missingWorkspace(MissingWorkspaceDetails(
                threadID: "mcp:171c983f-55a4-4d6a-9b34-5dfa807b0a4c",
                branch: "t3/manage-clawban-board",
                worktreePath: "/Users/tanner/.t3/worktrees/web-app/t3-34dc9efc-58c0d098b752cbef"
            ))
        )
        XCTAssertTrue(kind.isRecoverableSession)
    }

    func testClassifiesMissingThreadAndGenericErrors() {
        XCTAssertEqual(ChatErrorRecovery.classify("Thread mcp:abc not found"), .missingThread)
        XCTAssertEqual(ChatErrorRecovery.classify("That thread is no longer available."), .missingThread)
        XCTAssertEqual(ChatErrorRecovery.classify("T3 isn't running."), .generic)
        XCTAssertFalse(ChatErrorRecovery.classify("T3 isn't running.").isRecoverableSession)
    }

    func testPresentationAdaptsToRoleAndPendingDraft() {
        let raw = "Couldn't recreate the missing workspace of thread mcp:123, so the message was not sent. "
            + "Could not recreate the worktree for branch 't3/manage-clawban-board' at /tmp/wt."

        let captainWithDraft = ChatErrorRecovery.presentation(
            for: raw,
            role: .captain,
            hasPendingDraft: true,
            canStartFreshSession: true,
            canSwitchThread: true
        )
        XCTAssertEqual(captainWithDraft.title, "Workspace missing")
        XCTAssertTrue(captainWithDraft.detail.contains("t3/manage-clawban-board"))
        XCTAssertEqual(captainWithDraft.primaryActionTitle, "New Captain & Send")
        XCTAssertTrue(captainWithDraft.showsSwitchThread)
        XCTAssertTrue(captainWithDraft.isPersistent)

        let missionNoDraft = ChatErrorRecovery.presentation(
            for: raw,
            role: .missionMate(UUID()),
            hasPendingDraft: false,
            canStartFreshSession: true,
            canSwitchThread: false
        )
        XCTAssertEqual(missionNoDraft.primaryActionTitle, "Start New Mate")
        XCTAssertFalse(missionNoDraft.showsSwitchThread)
        XCTAssertTrue(missionNoDraft.isPersistent)

        let generic = ChatErrorRecovery.presentation(
            for: "Couldn't change model: Unknown model slug",
            role: .captain,
            hasPendingDraft: false,
            canStartFreshSession: true,
            canSwitchThread: true
        )
        XCTAssertEqual(generic.kind, .generic)
        XCTAssertEqual(generic.title, "Couldn't change model")
        XCTAssertEqual(generic.detail, "Unknown model slug")
        XCTAssertNil(generic.primaryActionTitle)
        XCTAssertFalse(generic.showsSwitchThread)
        XCTAssertFalse(generic.isPersistent)
    }

    // MARK: - ToastCenter Behavior

    func testToastCenterDeduplicatesCapsAndRunsActions() async {
        let center = ToastCenter()

        let id1 = center.show(ToastItem(dedupKey: "chat-error:t1", tone: .warning, title: "First", duration: nil))
        let id1Again = center.show(ToastItem(dedupKey: "chat-error:t1", tone: .warning, title: "Updated", duration: nil))
        XCTAssertEqual(id1, id1Again)
        XCTAssertEqual(center.items.count, 1)
        XCTAssertEqual(center.items[0].title, "Updated")

        // Cap at maxVisible (3)
        _ = center.show(ToastItem(tone: .info, title: "Two", duration: nil))
        _ = center.show(ToastItem(tone: .info, title: "Three", duration: nil))
        _ = center.show(ToastItem(tone: .info, title: "Four", duration: nil))
        XCTAssertEqual(center.items.count, ToastCenter.maxVisible)
        XCTAssertEqual(center.items.map(\.title), ["Two", "Three", "Four"])

        // Action returning false keeps toast open; returning true dismisses it
        var keepRuns = 0
        let keepAction = ToastAction(title: "Keep") {
            keepRuns += 1
            return false
        }
        var dismissRuns = 0
        let dismissAction = ToastAction(title: "Fix") {
            dismissRuns += 1
            return true
        }
        let targetID = center.show(ToastItem(
            dedupKey: "actionable",
            tone: .warning,
            title: "Broken",
            actions: [keepAction, dismissAction],
            duration: nil
        ))
        await center.runAction(keepAction, for: targetID)
        XCTAssertEqual(keepRuns, 1)
        XCTAssertTrue(center.items.contains { $0.id == targetID })
        XCTAssertNil(center.runningActions[targetID])

        await center.runAction(dismissAction, for: targetID)
        XCTAssertEqual(dismissRuns, 1)
        XCTAssertFalse(center.items.contains { $0.id == targetID })
    }

    func testToastCenterDismissByDedupKeyAndAutoDismiss() async throws {
        let center = ToastCenter()
        _ = center.show(ToastItem(dedupKey: "k1", tone: .info, title: "Manual", duration: nil))
        center.dismiss(dedupKey: "k1")
        XCTAssertTrue(center.items.isEmpty)

        _ = center.show(ToastItem(tone: .success, title: "Fast", duration: .milliseconds(40)))
        XCTAssertEqual(center.items.count, 1)
        try await Task.sleep(for: .milliseconds(120))
        XCTAssertTrue(center.items.isEmpty)
    }

    // MARK: - MateChat Error Events & Recovery Orchestration

    func testMateChatRepeatedSendErrorsEmitDistinctEventsAndTrackFailedMessage() async {
        let chat = MateChat(threadID: "mcp:dead-wt")
        chat.t3Sender = { _, _ in
            throw T3Error(message: "Couldn't recreate the missing workspace of thread mcp:dead-wt, so the message was not sent.")
        }

        let ok1 = await chat.send("Check PR #42", images: [])
        XCTAssertFalse(ok1)
        let firstEvent = chat.lastErrorEvent
        XCTAssertEqual(firstEvent?.source, .send)
        XCTAssertEqual(chat.pendingMessageForRecovery()?.text, "Check PR #42")

        let ok2 = await chat.send("Check PR #42", images: [])
        XCTAssertFalse(ok2)
        let secondEvent = chat.lastErrorEvent
        XCTAssertNotNil(firstEvent)
        XCTAssertNotNil(secondEvent)
        XCTAssertNotEqual(firstEvent?.id, secondEvent?.id, "Repeated identical send errors must still trigger a new toast event")

        chat.t3Sender = { _, _ in }
        let ok3 = await chat.send("Now works", images: [])
        XCTAssertTrue(ok3)
        XCTAssertNil(chat.error)
        XCTAssertNil(chat.lastErrorEvent)
        XCTAssertNil(chat.lastFailedSend)
    }

    func testCoordinatorRecoveryMigratesWatchesAndForwardsPendingDraft() async throws {
        let store = makeStore()
        var board = Board(name: "Web App", columns: Board.personalColumns())
        board.t3 = T3Link(projectID: "p-1", projectTitle: "web-app", workspaceRoot: "/tmp/web-app")
        board.mate = MateLink(threadID: "mcp:old-captain", link: "t3://thread/old", startedAt: .now)
        board.watchedPRs = [PRWatch(url: "https://github.com/o/r/pull/10", number: 10, threadID: "mcp:old-captain", since: .now)]
        board = store.addBoard(board)

        let agents = AgentMonitor(store: store)
        let oldChat = MateChat(threadID: "mcp:old-captain")
        oldChat.draft = "Please check PR #10"
        oldChat.recordError(
            "Couldn't recreate the missing workspace of thread mcp:old-captain, so the message was not sent.",
            source: .send
        )

        var sentToNew: [(String, String)] = []
        let newChat = MateChat(threadID: "mcp:new-captain")
        newChat.t3Sender = { tid, msg in sentToNew.append((tid, msg)) }

        let result = try await ChatErrorRecovery.recoverCoordinator(
            role: .mate,
            boardID: board.id,
            oldChat: oldChat,
            store: store,
            agents: agents,
            startMate: {
                let link = MateLink(threadID: "mcp:new-captain", link: "t3://thread/new", startedAt: .now)
                store.setMate(link, for: board.id)
                return link
            },
            chatForLink: { _ in newChat }
        )

        XCTAssertEqual(result.newLink.threadID, "mcp:new-captain")
        XCTAssertTrue(result.sentDraft)
        XCTAssertEqual(store.board(board.id)?.mate?.threadID, "mcp:new-captain")
        XCTAssertEqual(store.board(board.id)?.prWatches.first?.threadID, "mcp:new-captain")
        XCTAssertNil(oldChat.error)
        XCTAssertTrue(oldChat.draft.isEmpty)
        XCTAssertEqual(sentToNew.count, 1)
        XCTAssertEqual(sentToNew[0].0, "mcp:new-captain")
        XCTAssertTrue(sentToNew[0].1.contains("Please check PR #10"))
    }

    func testCoordinatorRecoveryPreservesDraftIfSendOnNewThreadFails() async throws {
        let store = makeStore()
        var board = Board(name: "Web App", columns: Board.personalColumns())
        board.mate = MateLink(threadID: "mcp:old-captain", startedAt: .now)
        board = store.addBoard(board)

        let agents = AgentMonitor(store: store)
        let oldChat = MateChat(threadID: "mcp:old-captain")
        oldChat.draft = "Keep this message safe"

        let newChat = MateChat(threadID: "mcp:new-captain")
        newChat.t3Sender = { _, _ in throw T3Error(message: "Temporary glitch") }

        let result = try await ChatErrorRecovery.recoverCoordinator(
            role: .mate,
            boardID: board.id,
            oldChat: oldChat,
            store: store,
            agents: agents,
            startMate: { MateLink(threadID: "mcp:new-captain", startedAt: .now) },
            chatForLink: { _ in newChat }
        )

        XCTAssertFalse(result.sentDraft)
        XCTAssertEqual(newChat.draft, "Keep this message safe", "Unsent draft must never be lost if follow-up send fails")
        XCTAssertTrue(oldChat.draft.isEmpty)
    }

    func testTransferDraftMovesTextWhenDestinationIsEmpty() {
        let oldChat = MateChat(threadID: "old")
        oldChat.draft = "Unsent note"
        let newChat = MateChat(threadID: "new")

        ChatErrorRecovery.transferDraft(from: oldChat, to: newChat)
        XCTAssertEqual(newChat.draft, "Unsent note")
        XCTAssertTrue(oldChat.draft.isEmpty)
    }

    // MARK: - SwiftUI Layout Smoke Test

    func testToastOverlayLayoutsCleanlyUnderUIZoom() {
        let center = ToastCenter()
        _ = center.show(ToastItem(
            dedupKey: "chat-error:demo",
            tone: .warning,
            title: "Workspace missing",
            detail: "T3 couldn't recreate the worktree for 't3/manage-clawban-board', so your message wasn't sent.",
            rawDetail: "Raw error text",
            actions: [
                ToastAction(title: "New Captain & Send", systemImage: "arrow.clockwise", tier: .primary, tint: Theme.amber) { true },
                ToastAction(title: "Switch Thread…", tier: .secondary) { false },
            ],
            iconActions: [
                ToastIconAction(systemImage: "arrow.up.forward.square", help: "Open in T3 Code") {},
            ],
            duration: nil
        ))

        let view = UIZoomContainer {
            ZStack {
                Color.clear.frame(width: 600, height: 300)
            }
            .overlay(alignment: .topTrailing) {
                ToastOverlay(center: center)
            }
        }
        let host = NSHostingView(rootView: view)
        host.layoutSubtreeIfNeeded()
        XCTAssertGreaterThan(host.fittingSize.width, 0)
        XCTAssertGreaterThan(host.fittingSize.height, 0)
    }
}
