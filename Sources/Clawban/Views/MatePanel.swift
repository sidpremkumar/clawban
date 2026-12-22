import SwiftUI
import UniformTypeIdentifiers

/// Live state of one captain thread, shared by the chat panel and the status chip.
///
/// The transcript comes from T3's turn items (see `MateTranscript`), read incrementally; the thread's link
/// and PRs come from `t3 thread show`.
@MainActor
@Observable
final class MateChat {
    private static var cache: [String: MateChat] = [:]
    private static var cacheOrder: [String] = []
    private static let maxCachedChats = 24

    static func forThread(_ id: String) -> MateChat {
        forAgent(id, runtime: .t3)
    }

    static func forAgent(
        _ id: String,
        runtime: AgentRuntimeKind,
        rex: RexAgentRef? = nil,
        workspaceRoot: String? = nil,
        rexRuntime: RexRuntime? = nil,
        transcriptSource: (any MateTranscriptSource)? = nil,
        rexSender: (@Sendable (String) async throws -> Void)? = nil
    ) -> MateChat {
        let key = "\(runtime.rawValue):\(id)"
        if let existing = cache[key] {
            if let idx = cacheOrder.firstIndex(of: key) {
                cacheOrder.remove(at: idx)
            }
            cacheOrder.append(key)
            if runtime == .rex {
                existing.updateRexContext(rex: rex, workspaceRoot: workspaceRoot, rexRuntime: rexRuntime)
            }
            return existing
        }
        let chat = MateChat(
            threadID: id,
            runtime: runtime,
            rex: rex,
            workspaceRoot: workspaceRoot,
            rexRuntime: rexRuntime,
            transcriptSource: transcriptSource,
            rexSender: rexSender
        )
        cache[key] = chat
        cacheOrder.append(key)
        evictIdleCachedChatsIfNeeded()
        return chat
    }

    private static func evictIdleCachedChatsIfNeeded() {
        guard cache.count > maxCachedChats else { return }
        var i = 0
        while cache.count > maxCachedChats && i < cacheOrder.count {
            let key = cacheOrder[i]
            if let chat = cache[key],
               chat.draft.isEmpty, chat.draftImages.isEmpty, chat.queue.isEmpty, !chat.isActive {
                cache.removeValue(forKey: key)
                cacheOrder.remove(at: i)
            } else {
                i += 1
            }
        }
    }

    /// A message typed here, shown until T3 has it: in its queue (`t3Queue`) or recorded in the transcript.
    struct PendingSend: Equatable, Identifiable {
        var id = UUID()
        var text: String
        var images: [ComposerImage]
        /// What went to T3 (the text plus any image paths), to find it in T3's queue.
        var message = ""
        /// Highest ordinal before sending; the send is shown until a newer user message appears.
        var afterOrdinal: Int
        /// True once T3 accepted it.
        var delivered = false
    }

    let threadID: String
    let runtime: AgentRuntimeKind
    @ObservationIgnored private var rexRef: RexAgentRef?
    @ObservationIgnored private var rexWorkspaceRoot: String?
    @ObservationIgnored private var rexRuntime: RexRuntime?
    @ObservationIgnored private var rexTranscriptSource: (any MateTranscriptSource)?
    @ObservationIgnored private var rexSender: (@Sendable (String) async throws -> Void)?
    private struct ConfirmedRexSend {
        var item: TranscriptItem
        var afterOrdinal: Int
        var captureTextAtSend: String?
    }
    @ObservationIgnored private var confirmedRexSends: [ConfirmedRexSend] = []
    @ObservationIgnored private var lastRexSourceItems: [TranscriptItem] = []
    private(set) var snapshot: T3ThreadSnapshot?
    private(set) var rexStatus: AgentStatus?
    private(set) var rexCLI: RexCLIProvider?
    private(set) var rexModel: String?
    /// The thread's active model and options (thinking/reasoning level, etc.), read from T3's state DB.
    private(set) var modelSelection: T3ThreadModelSelection?
    /// Provider-reported model metadata from the active provider thread, used when an option isn't explicitly set.
    private(set) var reportedModelSelection: T3ThreadModelSelection?
    private(set) var isUpdatingModel = false
    /// Test hook overriding `T3Server.setModelSelection` so unit tests never touch a real T3 server.
    @ObservationIgnored var modelSelectionUpdater: (@Sendable (T3ThreadModelSelection, String?, String) async throws -> Void)?
    /// Test hooks overriding `T3Client.send` and `T3Server.sendNow` so unit tests never touch a real T3 server.
    @ObservationIgnored var t3Sender: (@Sendable (String, String) async throws -> Void)?
    @ObservationIgnored var t3SteerSender: (@Sendable (String, String) async throws -> Void)?
    /// A source-tagged error event so views can surface each user-triggered failure as a toast even when the same
    /// message repeats, while keeping background refresh polls from re-popping dismissed toasts.
    struct ErrorEvent: Equatable, Sendable {
        enum Source: Equatable, Sendable {
            case send
            case steer
            case modelChange
            case stop
            case queueAction
            case refresh
        }

        var id = UUID()
        var message: String
        var source: Source
    }

    private(set) var items: [TranscriptItem] = []
    private(set) var runState: MateRunState = .idle
    private(set) var error: String?
    private(set) var lastErrorEvent: ErrorEvent?
    /// Last message that failed to send, kept for one-click recovery even when sent outside the composer.
    private(set) var lastFailedSend: (text: String, images: [ComposerImage])?
    private(set) var loaded = false
    /// Messages typed here that T3 doesn't show yet, as optimistic bubbles in send order.
    private(set) var queue: [PendingSend] = []
    /// T3's own queue for the thread: every message waiting for the agent, whoever sent it (the user here or in T3,
    /// Clawban's event messages, a captain or minion). Read from T3's database on every poll.
    private(set) var t3Queue: [T3QueuedRuns.Run] = []
    /// The run a steer goes into; nil while the thread is idle.
    private(set) var activeRunID: String?
    private(set) var isStopping = false
    /// Queued runs being steered, sent now or removed, so their buttons don't fire twice.
    private(set) var pushing: Set<String> = []
    /// Half-typed composer draft, kept on the cached thread model so switching tabs doesn't need hidden chat views alive.
    var draft = ""
    var draftImages: [ComposerImage] = []
    /// The request set aside with "Write a message instead"; a new request shows its form again.
    var setAsideRequestID: String?
    @ObservationIgnored private var sendChain: Task<Void, Never>?
    var isSending: Bool { queue.contains { !$0.delivered } }
    /// Set when T3's state database can't be read; the transcript then falls back to `t3 thread show` text.
    private(set) var usingCLIFallback = false
    @ObservationIgnored private var refreshing = false
    @ObservationIgnored private var polling = false
    @ObservationIgnored private lazy var reader = T3TurnItemReader(threadID: threadID)

    init(
        threadID: String,
        items: [TranscriptItem] = [],
        runtime: AgentRuntimeKind = .t3,
        rex: RexAgentRef? = nil,
        workspaceRoot: String? = nil,
        rexRuntime: RexRuntime? = nil,
        transcriptSource: (any MateTranscriptSource)? = nil,
        rexSender: (@Sendable (String) async throws -> Void)? = nil
    ) {
        self.threadID = threadID
        self.items = items
        self.runtime = runtime
        self.rexRef = rex
        self.rexCLI = rex?.cli
        self.rexModel = rex?.model
        self.rexWorkspaceRoot = workspaceRoot
        self.rexRuntime = rexRuntime
        self.rexTranscriptSource = transcriptSource
        self.rexSender = rexSender
        if runtime == .rex, self.rexTranscriptSource == nil {
            self.rexTranscriptSource = Self.makeRexTranscriptSource(rex: rex, workspaceRoot: workspaceRoot, rexRuntime: rexRuntime)
        }
    }

    /// Records a chat error and bumps `lastErrorEvent` so the UI surfaces it in a toast.
    func recordError(_ message: String, source: ErrorEvent.Source) {
        error = message
        lastErrorEvent = ErrorEvent(message: message, source: source)
    }

    /// Clears the current chat error and its event (called on recovery or a successful user action).
    func clearError() {
        error = nil
        lastErrorEvent = nil
        lastFailedSend = nil
    }

    /// Returns the unsent draft (or last failed send if the draft is empty) to forward after session recovery.
    func pendingMessageForRecovery() -> (text: String, images: [ComposerImage])? {
        if !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !draftImages.isEmpty {
            return (draft, draftImages)
        }
        if let failed = lastFailedSend,
           !failed.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !failed.images.isEmpty {
            return failed
        }
        return nil
    }

    /// Clears the composer draft and failed-send cache once recovery forwards them to a replacement session.
    func clearPendingMessageAfterRecovery() {
        draft = ""
        draftImages = []
        lastFailedSend = nil
    }

    /// Shows `items` without reading T3 (tests).
    func load(_ items: [TranscriptItem]) {
        self.items = items
        loaded = true
    }

    private func updateRexContext(rex: RexAgentRef?, workspaceRoot: String?, rexRuntime: RexRuntime?) {
        var changed = false
        if let rex, rex != self.rexRef {
            self.rexRef = rex
            self.rexCLI = rex.cli
            self.rexModel = rex.model
            changed = true
        }
        if let workspaceRoot, workspaceRoot != self.rexWorkspaceRoot { self.rexWorkspaceRoot = workspaceRoot; changed = true }
        if self.rexRuntime !== rexRuntime { self.rexRuntime = rexRuntime; changed = true }
        if changed || self.rexTranscriptSource == nil {
            self.rexTranscriptSource = Self.makeRexTranscriptSource(rex: self.rexRef, workspaceRoot: self.rexWorkspaceRoot, rexRuntime: self.rexRuntime)
        }
    }

    private static func makeRexTranscriptSource(
        rex: RexAgentRef?,
        workspaceRoot: String?,
        rexRuntime: RexRuntime?
    ) -> (any MateTranscriptSource)? {
        guard let rex else { return nil }
        let root = workspaceRoot ?? FileManager.default.homeDirectoryForCurrentUser.path
        let telemetry = rexRuntime?.telemetry
        let client = rexRuntime?.rexClient ?? RexClient()
        let agentID = rex.agentID
        let blockID = rex.blockID
        return RexTranscriptReader(
            workspaceRoot: root,
            sessionID: rex.sessionID,
            blockID: blockID,
            cli: rex.cli,
            transcriptPathProvider: {
                telemetry?.readHookSnapshot(agentID: agentID, blockID: blockID)?.transcriptPath
            },
            captureProvider: { sid, bid in
                try await client.capture(sessionID: sid, blockID: bid)
            }
        )
    }

    var status: AgentStatus? { runtime == .rex ? rexStatus : snapshot?.status }
    var isActive: Bool { runState.isActive || status?.isActive == true || isSending }
    var needsInput: Bool {
        if runtime == .rex {
            return runState == .waitingForInput || rexStatus == .waiting
        }
        return runState == .waitingForInput || snapshot.map { $0.status == .waiting || $0.pendingRequestCount > 0 } ?? false
    }

    /// `-demo` threads are made up: their chats are staged (`DemoData`) instead of read from T3.
    private var isStagedDemo: Bool { ClawbanApp.isDemo && runtime == .t3 }

    /// Refreshes the thread's (or Rex pane's) state. Also loads the transcript the first time.
    func refresh() async {
        guard !refreshing else { return }
        refreshing = true
        defer { refreshing = false }
        if runtime == .rex {
            await refreshRex()
            if !loaded { await pollTranscript() }
            return
        }
        if isStagedDemo { return }
        do {
            let r = try await T3Client.conversation(threadID: threadID, messages: usingCLIFallback ? 30 : 0)
            snapshot = r.snapshot
            if modelSelection == nil, let sel = r.snapshot.modelSelection { modelSelection = sel }
            if usingCLIFallback { applyCLIMessages(r.messages) }
            if lastErrorEvent?.source == .refresh || (lastErrorEvent == nil && error?.hasPrefix("T3:") == true) {
                clearError()
            }
        } catch {
            recordError(error.localizedDescription, source: .refresh)
        }
        await refreshModelSelection()
        if !loaded { await pollTranscript() }
    }

    private func refreshRex() async {
        guard let rex = rexRef else { return }
        if ClawbanApp.isDemoRex && rex.sessionID.hasPrefix("session:de") {
            rexStatus = .completed
            runState = .done
            if lastErrorEvent?.source == .refresh { clearError() }
            return
        }
        guard let rexRuntime else {
            recordError("Rex runtime is disabled in Settings.", source: .refresh)
            return
        }
        let synthetic = CardAgent(threadID: threadID, status: rexStatus ?? .running,
                                  worktreePath: rexWorkspaceRoot, runtime: .rex, rex: rex)
        do {
            let snap = try await rexRuntime.snapshot(for: synthetic)
            rexStatus = snap.status
            let mapped: MateRunState = switch snap.status {
            case .running, .starting: .running
            case .waiting: .waitingForInput
            case .failed: .failed(snap.failure)
            case .interrupted, .cancelled: .interrupted
            case .completed: .done
            default: .idle
            }
            if mapped != runState { runState = mapped }
            if lastErrorEvent?.source == .refresh { clearError() }
        } catch {
            recordError(error.localizedDescription, source: .refresh)
        }
    }

    /// Reads turn items changed since the last poll and merges them in place.
    func pollTranscript() async {
        if runtime == .rex {
            guard !polling else { return }
            polling = true
            defer { polling = false }
            if ClawbanApp.isDemoRex, rexRef?.sessionID.hasPrefix("session:de") == true {
                if lastRexSourceItems.isEmpty {
                    lastRexSourceItems = [
                        TranscriptItem(id: "demo-rex-1", ordinal: 1, status: .completed, streaming: false, updatedAt: "",
                                       kind: .message(isUser: false, text: "Watching 7 Rex cards across demo-rex-repo. 1 card is waiting for your approval in Rex, and PR #101 is approved and ready to merge.", images: [], fromAgent: true))
                    ]
                    applyRexTranscript(sourceItems: lastRexSourceItems)
                }
                loaded = true
                return
            }
            if let source = rexTranscriptSource {
                let updated = await source.readUpdates()
                if !updated.isEmpty {
                    lastRexSourceItems = updated
                }
                applyRexTranscript(sourceItems: lastRexSourceItems)
            }
            loaded = true
            return
        }
        if isStagedDemo {
            if modelSelection == nil {
                modelSelection = T3ThreadModelSelection(provider: "claudeAgent", model: "claude-opus-5-5",
                                                        options: [.init(id: "effort", value: .string("high"))])
            }
            let store = Navigator.store
            if let boardID = store?.data.boards.first(where: { $0.mate?.threadID == threadID })?.id {
                if !loaded { load(DemoData.mateTranscript(boardID: boardID)) }
            } else if let card = store?.data.cards.first(where: { $0.agent?.threadID == threadID }) {
                let staged = DemoData.agentTranscript(card)
                if staged != items || !loaded { load(staged) }
                let run = card.agent?.status == .running ? "running" : "completed"
                let state = MateTranscript.runState(latestRunStatus: run, items: staged)
                if state != runState { runState = state }
            }
            loaded = true
            return
        }
        guard !polling, !usingCLIFallback else { return }
        polling = true
        defer { polling = false }
        do {
            let batch = try await reader.read()
            if !batch.items.isEmpty {
                var copy = items
                if MateTranscript.mergeItems(batch.items, into: &copy) { items = copy }
            }
            let state = MateTranscript.runState(latestRunStatus: batch.latestRunStatus, items: items)
            if state != runState { runState = state }
            await refreshQueue()
            await refreshModelSelection()
            dropRecorded()
        } catch {
            usingCLIFallback = true
            let r = try? await T3Client.conversation(threadID: threadID, messages: 30)
            if let r {
                snapshot = r.snapshot
                if modelSelection == nil, let sel = r.snapshot.modelSelection { modelSelection = sel }
                applyCLIMessages(r.messages)
            }
        }
        loaded = true
    }

    private func applyRexTranscript(sourceItems: [TranscriptItem]) {
        // Drop confirmed optimistic sends once either:
        // (a) a capture item (`rex-capture-*`) changed since send (and contains the sent text or reflects a newer capture), or
        // (b) a JSONL item with `ordinal > afterOrdinal` contains the sent text (works even when capped at 300 items).
        confirmedRexSends.removeAll { pending in
            guard case .message(_, let sentText, _, _) = pending.item.kind, !sentText.isEmpty else {
                return true
            }
            if let captureItem = sourceItems.first(where: { $0.id.hasPrefix("rex-capture-") }),
               case .message(_, let captureText, _, _) = captureItem.kind {
                if captureText != pending.captureTextAtSend && captureText.contains(sentText) {
                    return true
                }
            }
            return sourceItems.contains { item in
                guard item.ordinal > pending.afterOrdinal, !item.id.hasPrefix("rex-capture-") else { return false }
                if case .message(_, let txt, _, _) = item.kind {
                    return txt.contains(sentText)
                }
                return false
            }
        }
        var merged = sourceItems
        var nextOrd = (merged.last?.ordinal ?? 0) + 1
        for pending in confirmedRexSends {
            var copy = pending.item
            copy.ordinal = nextOrd
            nextOrd += 1
            merged.append(copy)
        }
        if merged != items {
            items = merged
        }
    }

    private func applyCLIMessages(_ messages: [T3Message]) {
        let mapped = messages.enumerated().map { i, m in
            let (text, images) = m.isUser ? MateTranscript.extractPathImages(m.text) : (m.text, [])
            return TranscriptItem(id: "cli:\(i)", ordinal: i, status: .completed, streaming: false, updatedAt: "",
                                  kind: .message(isUser: m.isUser, text: text, images: images, fromAgent: false))
        }
        if mapped != items { items = mapped }
        runState = snapshot.map { s in
            s.status.isActive ? .running : s.status == .waiting ? .waitingForInput
                : s.status == .failed ? .failed(nil) : s.status == .completed ? .done : .idle
        } ?? .idle
        loaded = true
    }

    /// Reads T3's queue for the thread.
    func refreshQueue() async {
        guard !ClawbanApp.isTesting else { return }
        let thread = threadID
        let snap = await Task.detached { T3QueuedRuns.snapshot(threadID: thread) }.value
        if snap.queued != t3Queue { t3Queue = snap.queued }
        if snap.activeRunID != activeRunID { activeRunID = snap.activeRunID }
    }

    /// Shows T3's queue as it is (tests).
    func loadQueue(_ runs: [T3QueuedRuns.Run], activeRunID: String?) {
        t3Queue = runs
        self.activeRunID = activeRunID
    }

    /// Reads the thread's active model and options from T3's state database.
    func refreshModelSelection() async {
        guard runtime == .t3, !ClawbanApp.isTesting, !isStagedDemo, !usingCLIFallback else { return }
        let thread = threadID
        let state = await Task.detached { T3ThreadState.modelSelection(threadID: thread) }.value
        guard !isUpdatingModel else { return }
        if let state {
            if state.selection != modelSelection { modelSelection = state.selection }
            if state.reported != reportedModelSelection { reportedModelSelection = state.reported }
        } else if modelSelection == nil, let fallback = snapshot?.modelSelection {
            modelSelection = fallback
        }
    }

    /// Sets the thread's active model selection without reading T3 (tests).
    func loadModelSelection(_ selection: T3ThreadModelSelection?, reported: T3ThreadModelSelection? = nil) {
        modelSelection = selection
        reportedModelSelection = reported
    }

    /// Changes the thread's model and/or thinking level on T3. Reverts and shows `error` if T3 rejects it.
    func setModelSelection(_ next: T3ThreadModelSelection) async {
        guard runtime == .t3, !isUpdatingModel, next != modelSelection else { return }
        let previous = modelSelection
        modelSelection = next
        if isStagedDemo { return }
        isUpdatingModel = true
        var succeeded = false
        do {
            if let updater = modelSelectionUpdater {
                try await updater(next, previous?.provider, threadID)
            } else {
                if !T3Server.hasToken { try await T3Server.connect() }
                try await T3Server.setModelSelection(next, currentProvider: previous?.provider, threadID: threadID)
            }
            clearError()
            succeeded = true
        } catch {
            modelSelection = previous
            recordError("Couldn't change model: \(error.localizedDescription)", source: .modelChange)
        }
        isUpdatingModel = false
        if succeeded {
            await refreshModelSelection()
        }
    }

    /// Removes local sends T3 now shows: one in T3's queue, or recorded as a user message (the n-th new user message
    /// belongs to the n-th send).
    private func dropRecorded() {
        var unclaimed = t3Queue
        queue.removeAll { entry in
            guard entry.delivered, let i = unclaimed.firstIndex(where: { Self.sameText($0.text, entry.message) }) else { return false }
            unclaimed.remove(at: i)
            return true
        }
        guard let base = queue.first?.afterOrdinal else { return }
        let recorded = items.filter { $0.ordinal > base && $0.isUserMessage }
        let n = min(recorded.count, queue.prefix { $0.delivered }.count)
        guard n > 0 else { return }
        queue.removeFirst(n)
        // The rest only wait for user messages after the ones just matched.
        for i in queue.indices { queue[i].afterOrdinal = recorded[n - 1].ordinal }
    }

    static func sameText(_ a: String?, _ b: String) -> Bool {
        let want = b.trimmingCharacters(in: .whitespacesAndNewlines)
        return !want.isEmpty && a?.trimmingCharacters(in: .whitespacesAndNewlines) == want
    }

    /// Takes a queued message back before the agent gets to it (T3's "Cancel" on a queued message).
    func cancelQueued(_ run: T3QueuedRuns.Run) async {
        await act(on: run, failure: "Couldn't remove the queued message") {
            try await T3Server.cancelQueued(runID: run.runID, threadID: $0)
        }
    }

    /// Stops the agent's running turn (T3's Stop button). Queued messages stay queued. Unsupported on Rex.
    func stop() async {
        guard runtime == .t3, !isStopping else { return }
        isStopping = true
        defer { isStopping = false }
        do {
            if !T3Server.hasToken { try await T3Server.connect() }
            try await T3Server.stop(threadID: threadID)
            clearError()
        } catch {
            recordError("Couldn't stop the agent: \(error.localizedDescription)", source: .stop)
        }
        await pollTranscript()
    }

    /// Pushes a queued message through now: into the running turn (`.steer`), or in place of it (`.interrupt`).
    func push(_ how: T3QueuedRuns.Push, _ queued: T3QueuedRuns.Run) async {
        await act(on: queued, failure: how == .steer ? "Couldn't steer the message in" : "Couldn't send the message now") {
            try await T3Server.push(how, runID: queued.runID, threadID: $0)
        }
    }

    private func act(on run: T3QueuedRuns.Run, failure: String, _ body: (String) async throws -> Void) async {
        guard !pushing.contains(run.runID) else { return }
        pushing.insert(run.runID)
        defer { pushing.remove(run.runID) }
        do {
            if !T3Server.hasToken { try await T3Server.connect() }
            try await body(threadID)
            clearError()
        } catch {
            recordError("\(failure): \(error.localizedDescription)", source: .queueAction)
        }
        await pollTranscript()
    }

    /// The question, approval or secret request the agent is blocked on, if it can be answered here.
    var pendingRequest: T3PendingRequest? {
        guard runtime == .t3 else { return nil }
        return MateTranscript.pendingRequest(items)
    }

    /// Answers the pending request, connecting Clawban to T3 first if it isn't. Returns once T3 records the answer.
    func respond(_ request: T3PendingRequest, _ response: T3RequestResponse) async throws {
        guard runtime == .t3 else { return }
        try await T3RequestResponder.current.send(response, to: request, threadID: threadID)
        for _ in 0..<20 where pendingRequest?.id == request.id {
            await pollTranscript()
            try? await Task.sleep(for: .milliseconds(250))
        }
    }

    /// Sends a message. On Rex, exit 0 confirms immediately without leaving a T3 queued entry.
    /// On T3, queues as the next turn while busy unless `steer` is true (sends via `T3Server.sendNow` to steer the
    /// running turn right away). Returns false on failure so the caller restores the draft.
    @discardableResult
    func send(_ text: String, images: [ComposerImage], note: String = "", steer: Bool = false) async -> Bool {
        let typed = MateAttachments.messageText(text, images: images)
        guard !typed.isEmpty else { return false }
        let message = typed + note
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let entry = PendingSend(text: trimmed, images: images, message: message,
                                afterOrdinal: queue.first?.afterOrdinal ?? items.last?.ordinal ?? -1)
        queue.append(entry)

        if runtime == .rex {
            let previous = sendChain
            let task = Task { @MainActor () -> Bool in
                await previous?.value
                do {
                    if let customSender = rexSender {
                        try await customSender(message)
                    } else {
                        guard let rex = rexRef, let rexRuntime else {
                            throw T3Error(message: "Rex runtime is disabled in Settings.")
                        }
                        let link = MateLink(threadID: threadID, link: nil, startedAt: .now, runtime: .rex, rex: rex)
                        try await rexRuntime.sendToCoordinator(link, message: message, automated: false)
                    }
                    // Confirm immediately on exit 0 (never leave a T3-style queued item, and preserve across
                    // transcript polls until JSONL / capture catches up).
                    clearError()
                    queue.removeAll { $0.id == entry.id }
                    let nextOrd = (items.last?.ordinal ?? 0) + 1
                    let sentImages = images.map {
                        TranscriptImage(id: $0.id.uuidString, name: $0.url.lastPathComponent, url: $0.url, sentAsPath: true)
                    }
                    let sentItem = TranscriptItem(
                        id: "rex-sent:\(entry.id.uuidString)",
                        ordinal: nextOrd,
                        status: .completed,
                        streaming: false,
                        updatedAt: "",
                        kind: .message(isUser: true, text: trimmed, images: sentImages, fromAgent: false)
                    )
                    let maxSourceOrdinal = lastRexSourceItems.map(\.ordinal).max() ?? 0
                    let captureText: String? = lastRexSourceItems.first(where: { $0.id.hasPrefix("rex-capture-") }).flatMap { item in
                        if case .message(_, let txt, _, _) = item.kind { return txt }
                        return nil
                    }
                    confirmedRexSends.append(ConfirmedRexSend(
                        item: sentItem,
                        afterOrdinal: maxSourceOrdinal,
                        captureTextAtSend: captureText
                    ))
                    applyRexTranscript(sourceItems: lastRexSourceItems)
                    return true
                } catch {
                    lastFailedSend = (trimmed, images)
                    recordError(error.localizedDescription, source: .send)
                    queue.removeAll { $0.id == entry.id }
                    return false
                }
            }
            sendChain = Task { _ = await task.value }
            let ok = await task.value
            if ok { await pollTranscript() }
            return ok
        }

        // One send at a time, so quick successive messages keep their order.
        let previous = sendChain
        let customSend = t3Sender
        let customSteer = t3SteerSender
        let task = Task { @MainActor () -> Bool in
            await previous?.value
            do {
                if steer {
                    if let customSteer {
                        try await customSteer(threadID, message)
                    } else {
                        if !T3Server.hasToken { try await T3Server.connect() }
                        try await T3Server.sendNow(threadID: threadID, message: message)
                    }
                } else if let customSend {
                    try await customSend(threadID, message)
                } else {
                    try await T3Client.send(threadID: threadID, message: message)
                }
                clearError()
                if let i = queue.firstIndex(where: { $0.id == entry.id }) { queue[i].delivered = true }
                return true
            } catch {
                lastFailedSend = (trimmed, images)
                recordError(error.localizedDescription, source: steer ? .steer : .send)
                queue.removeAll { $0.id == entry.id }
                return false
            }
        }
        sendChain = Task { _ = await task.value }
        let ok = await task.value
        guard ok else { return false }
        if ClawbanApp.isTesting && (customSend != nil || customSteer != nil) { return true }
        // Poll quickly until T3 records the message so the optimistic bubble hands over cleanly.
        for _ in 0..<20 where queue.contains(where: { $0.id == entry.id }) {
            await pollTranscript()
            if usingCLIFallback { await refresh(); break }
            try? await Task.sleep(for: .milliseconds(250))
        }
        return true
    }
}

extension AppStore {
    /// Picking a mission's tab (or its row in the Shipping Yard) makes it the board's live one. A mission started before
    /// mission mates is handed to its own mate the first time its tab opens (`MissionMates.handOffIfNeeded`). The
    /// board's captain is told about the switch only while it still runs the mission itself (so it saves where the old one
    /// stands and reads the new one); a mission with its own mate needs no focus message. The board's general chat
    /// (nil) changes nothing for the captain. A board filter follows the pick (the Board chat clears it).
    func switchMission(_ id: UUID?, board: Board, chat: MateChat) {
        updateMatePanel(for: board.id) { $0.select(missionID: id) }
        guard let id, let m = board.allMissions.first(where: { $0.id == id }) else { return }
        let old = board.allMissions.first { $0.id == board.liveMissionID }
        let switched = id != board.liveMissionID
        if switched { setLiveMission(id, boardID: board.id) }
        let focus = Self.focusGoesToBoardMate(m, board: board, switched: switched) ? Missions.focusMessage(m, from: old) : nil
        let boardID = board.id
        if MissionMates.willHandOff(m) {
            // The board's captain hears about the switch only if the hand-off fails and it keeps the mission.
            Task {
                let handed = await MissionMates.handOffIfNeeded(boardID: boardID, missionID: id, store: self)
                if handed == nil, let focus { _ = await chat.send(focus, images: []) }
            }
        } else if let focus {
            Task { _ = await chat.send(focus, images: []) }
        }
    }

    /// Whether switching to `m` may send the board's captain `Missions.focusMessage`: only when the live mission changed
    /// and the board's captain still runs `m` (it has no mate of its own).
    static func focusGoesToBoardMate(_ m: Mission, board: Board, switched: Bool = true) -> Bool {
        switched && board.mateLink(for: m)?.threadID == board.mate?.threadID
    }
}

extension TranscriptItem {
    var isUserMessage: Bool {
        if case .message(true, _, _, _) = kind { return true }
        return false
    }
}

/// The toolbar's Captain button: names the panel it opens and says what the captain is doing.
struct MateToolbarLabel: View {
    @Environment(AgentMonitor.self) private var agents
    var board: Board

    var body: some View {
        let chat = board.mate.map { m in
            MateChat.forAgent(m.threadID, runtime: m.effectiveRuntime, rex: m.rex,
                              workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
        }
        let needsInput = chat?.needsInput == true
        Label {
            Text(needsInput ? "Captain needs you" : "Captain")
        } icon: {
            if chat?.isActive == true, !needsInput {
                Spinner(color: Theme.amber, size: 12)
            } else {
                Image(systemName: board.mate == nil ? "sailboat" : "sailboat.fill")
            }
        }
        .labelStyle(.titleAndIcon)
        // nil keeps the toolbar's own color, which dims with the window and changes when the panel is open.
        .foregroundColor(needsInput ? Theme.amber : nil)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(needsInput ? "Captain, needs you" : chat?.isActive == true ? "Captain, working" : "Captain")
    }
}

/// Slow background check of the captain's thread for the toolbar button; the open panel polls faster.
struct MateStatusPolling: ViewModifier {
    @Environment(AgentMonitor.self) private var agents
    var mateLink: MateLink?
    var workspaceRoot: String?

    init(mateLink: MateLink?, workspaceRoot: String? = nil) {
        self.mateLink = mateLink
        self.workspaceRoot = workspaceRoot
    }

    init(threadID: String?) {
        self.mateLink = threadID.map { MateLink(threadID: $0) }
        self.workspaceRoot = nil
    }

    func body(content: Content) -> some View {
        let pollID = mateLink.map { "\($0.effectiveRuntime.rawValue):\($0.threadID)" }
        content.task(id: pollID) {
            guard let mateLink else { return }
            let chat = MateChat.forAgent(mateLink.threadID, runtime: mateLink.effectiveRuntime, rex: mateLink.rex,
                                         workspaceRoot: workspaceRoot, rexRuntime: agents.rexRuntime)
            while !Task.isCancelled {
                await chat.refresh()
                await chat.pollTranscript()
                try? await Task.sleep(for: .seconds(15))
            }
        }
    }
}

/// The captain panel with its leading divider, which drags to resize it. Its own view, so a drag
/// re-evaluates only this (and the board's room for it), not the board's canvas. The width is the board's own.
struct MatePanelColumn: View {
    @Environment(AppStore.self) private var store
    var board: Board
    @Binding var editingBoard: Board?
    var layout: CardPanelLayout

    private static let size = PanelWidth.mate
    /// The width while the divider is dragged; saved as the board's width when the drag ends.
    @State private var liveWidth: CGFloat?
    @State private var dragStartWidth: CGFloat?
    /// Tracks the resize cursor so it is pushed and popped exactly once, hover or drag.
    @State private var hovering = false
    @State private var cursorPushed = false

    /// Capped by the board area (canvas plus this panel), so a width saved in a bigger window still fits.
    private var width: CGFloat {
        liveWidth ?? Self.size.clamp(store.matePanelWidth(for: board.id), available: layout.safe.width)
    }

    var body: some View {
        // The `GeometryReader` keeps the panel's contents out of the board's layout: the board's overlay asks for this
        // column's size to place it, and through a plain stack that measured the whole chat transcript each time.
        GeometryReader { geo in
            HStack(spacing: 0) {
                Rectangle().fill(Theme.hairlineStrong).frame(width: 1)
                MatePanel(board: board, editingBoard: $editingBoard)
                    .id(board.id)
                    .frame(width: width)
            }
            .frame(height: geo.size.height)
        }
        .frame(width: width + 1)
        .overlay(alignment: .leading) { resizeHandle }
    }

    /// A hit area a few points wider than the 1-pt divider, straddling it.
    private var resizeHandle: some View {
        Color.clear
            .frame(width: 9)
            .contentShape(Rectangle())
            .offset(x: -4)
            .onHover { inside in
                hovering = inside
                syncCursor()
            }
            .onDisappear {
                hovering = false
                if dragStartWidth != nil { PerfTimings.dragEnded() }
                dragStartWidth = nil
                syncCursor()
            }
            .gesture(
                DragGesture(minimumDistance: 1, coordinateSpace: .global)
                    .onChanged { value in
                        let start = dragStartWidth ?? width
                        if dragStartWidth == nil { dragStartWidth = start; syncCursor(); PerfTimings.dragBegan() }
                        liveWidth = Self.size.dragged(from: start, translation: value.translation.width,
                                                      available: layout.safe.width)
                    }
                    .onEnded { _ in
                        PerfTimings.dragEnded()
                        if let w = liveWidth { store.setMatePanelWidth(w, for: board.id) }
                        liveWidth = nil
                        dragStartWidth = nil
                        syncCursor()
                    })
    }

    /// The left-right resize cursor shows while the pointer is over the divider or a drag is under way.
    private func syncCursor() {
        let want = hovering || dragStartWidth != nil
        if want && !cursorPushed { NSCursor.resizeLeftRight.push(); cursorPushed = true }
        else if !want && cursorPushed { NSCursor.pop(); cursorPushed = false }
    }
}

struct MatePanel: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @Environment(\.uiTextScale) private var textScale
    var board: Board
    @Binding var editingBoard: Board?
    @State private var starting = false
    @State private var startError: String?
    @State private var pickingThread = false
    @State private var startingMinion = false

    static let statusSublineBaseHeight: CGFloat = 24

    static func statusSublineHeight(scale: Double = 1) -> CGFloat {
        UIZoom.scaled(statusSublineBaseHeight, by: scale)
    }

    /// Healthy single-captain boards render a single-row 36pt header; show the slim 24pt mono subline only when a
    /// minion or warning/critical telemetry is active.
    static func showsStatusSubline(
        hasMinion: Bool,
        hasObligations: Bool,
        hasContextWarning: Bool
    ) -> Bool {
        hasMinion || hasObligations || hasContextWarning
    }

    /// The board's saved tab; Minion reads as Chat while the board has no minion.
    private var tab: Tab {
        let saved = store.matePanel(for: board.id).tab
        return saved == .minion && board.minion == nil ? .chat : saved
    }
    private var tabBinding: Binding<Tab> {
        Binding(get: { tab }, set: { t in store.updateMatePanel(for: board.id) { $0.tab = t } })
    }
    private var tabs: [Tab] { board.minion == nil ? [.chat, .inbox, .canvas] : [.chat, .minion, .inbox, .canvas] }

    /// The tab's name; Inbox carries how many items and agents wait on the user.
    private func tabLabel(_ t: Tab, needs: Int) -> String {
        t == .inbox && needs > 0 ? "Inbox · \(needs)" : t.rawValue
    }

    typealias Tab = MatePanelTab

    /// The mission the chat is on: the one the user picked, while it is still open.
    private var selectedMission: Mission? {
        guard let id = store.matePanel(for: board.id).missionID else { return nil }
        return board.allMissions.first { $0.id == id && $0.isOpen && $0.phase != .proposed }
    }

    private func switchMission(_ id: UUID?, chat: MateChat) { store.switchMission(id, board: board, chat: chat) }

    private func showCanvas() {
        withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.tab = .canvas } }
    }

    private func openMates() {
        withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.matesOpen = true; $0.agentCardID = nil } }
    }

    private func chat(for link: MateLink) -> MateChat {
        MateChat.forAgent(link.threadID, runtime: link.effectiveRuntime, rex: link.rex,
                          workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
    }

    private func close() {
        withAnimation(Theme.springy) { store.updateMatePanel(for: board.id) { $0.isOpen = false } }
    }

    var body: some View {
        Group {
            if let card = store.agentChatCard(for: board.id), let agent = card.agent {
                AgentChatPane(board: board, card: card, agent: agent, close: close)
            } else {
                matePane
            }
        }
        .background(Theme.column)
        .modifier(MateThreadPolling(boardID: board.id, mateLink: board.mate, workspaceRoot: board.rex?.repoPath, updateMateLink: true))
        .modifier(MateThreadPolling(boardID: board.id, mateLink: board.minion, workspaceRoot: board.rex?.repoPath, updateMateLink: false))
    }

    private var matePane: some View {
        let activeCoord = activeCoordinatorForContextPill
        let activeCoordChat = activeCoord.map { chat(for: $0.link) }
        return VStack(spacing: 0) {
            header
            if let m = board.mate, showsStatusSubline {
                statusSubline(mate: m)
            }
            if let m = board.mate {
                // Only mount the active tab: keeping hidden conversations and their web views alive in a ZStack
                // doubles layout churn when Settings or themes update.
                // Draft text/images live on `MateChat`, so half-typed messages still survive tab switches.
                switch tab {
                case .chat:
                    let c = chat(for: m)
                    MissionTabs(board: board, selected: selectedMission?.id,
                                matesOpen: store.matePanel(for: board.id).matesOpen,
                                select: { switchMission($0, chat: c) }, openMates: openMates,
                                boardSend: { text in Task { _ = await c.send(text, images: []) } })
                    MissionChatArea(board: board, mate: m, mission: selectedMission, openCanvas: showCanvas)
                case .minion:
                    if let minion = board.minion {
                        MateConversation(board: board, chat: chat(for: minion),
                                         openCanvas: showCanvas,
                                         who: "minion")
                            .id(minion.threadID)
                    }
                case .inbox:
                    InboxPage(board: board, showChat: {
                        withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.tab = .chat } }
                    })
                case .canvas:
                    let opened = store.matePanel(for: board.id).canvasID
                    MateCanvasSurface(board: board, preferredID: opened).id(opened ?? "").background(Theme.column)
                }
            } else {
                emptyState
            }
        }
        .task(id: board.inbox) {
            agents.refreshObligations()
        }
        .onChange(of: activeCoordChat?.runState) { oldState, newState in
            if oldState == .running, let newState, newState != .running, let tid = activeCoord?.link.threadID {
                Task { await agents.refreshContextPressure(force: true, turnCompletedThreads: [tid]) }
            }
        }
        .sheet(isPresented: $pickingThread) {
            if board.rex != nil || board.mate?.effectiveRuntime == .rex {
                RexMatePicker(board: board) { link in
                    if let oldMate = store.board(board.id)?.mate, oldMate.effectiveRuntime == .rex {
                        agents.rexRuntime?.revokeCoordinator(oldMate)
                    }
                    store.setMate(link, for: board.id)
                }
            } else {
                ThreadPicker(board: board) { t in
                    store.setMate(MateLink(threadID: t.id, link: t.link, startedAt: .now), for: board.id)
                }
            }
        }
    }

    // MARK: Header

    private var activeCoordinatorForContextPill: (role: SessionRecycler.TargetRole, link: MateLink)? {
        if tab == .minion, let minion = board.minion {
            return (.minion, minion)
        }
        if tab == .chat, let mission = selectedMission, let own = mission.mate, !own.isSettled {
            return (.missionMate(mission.id), own)
        }
        if let m = board.mate {
            return (.mate, m)
        }
        return nil
    }

    private var hasOpenObligations: Bool {
        !(agents.obligationsByBoard[board.id] ?? []).isEmpty
    }

    private var hasContextWarning: Bool {
        guard let active = activeCoordinatorForContextPill,
              let health = agents.contextHealthByThread[active.link.threadID] else { return false }
        return !health.isHealthy
    }

    private var showsStatusSubline: Bool {
        Self.showsStatusSubline(
            hasMinion: board.minion != nil,
            hasObligations: hasOpenObligations,
            hasContextWarning: hasContextWarning
        )
    }

    private var header: some View {
        WorkspaceHeader {
            if let m = board.mate {
                HStack(spacing: 8) {
                    if !showsStatusSubline {
                        MateHeaderStatusDot(board: board, chat: chat(for: m))
                    }
                    MatePanelTabPicker(board: board, tabs: tabs, selection: tabBinding)
                }
            } else {
                HStack(spacing: 6) {
                    Image(systemName: "sailboat.fill")
                        .dsFont(.body, weight: .semibold)
                        .foregroundStyle(Theme.textDim)
                    ChatSwitcher(board: board, title: "Captain")
                }
            }
        } trailing: {
            HStack(spacing: 2) {
                if let m = board.mate, !showsStatusSubline {
                    yardButton
                    openMateButton(m)
                    mateMenu(m)
                }
                closeButton
            }
        }
    }

    private func statusSubline(mate m: MateLink) -> some View {
        let captainChat = chat(for: m)
        return VStack(spacing: 0) {
            HStack(spacing: 6) {
                HStack(spacing: 5) {
                    MateStatusDot(chat: captainChat)
                    ChatSwitcher(board: board, title: "Captain", role: .mono)
                        .fixedSize()
                }
                .help(MateStatusDot.helpText(for: captainChat))
                if let minion = board.minion {
                    let minionChat = chat(for: minion)
                    Text("·")
                        .dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                    HStack(spacing: 4) {
                        Image(systemName: "cpu")
                            .dsFont(.micro)
                            .foregroundStyle(Theme.textDim)
                        Text("Minion")
                            .dsFont(.mono)
                            .foregroundStyle(Theme.textDim)
                            .lineLimit(1)
                            .fixedSize()
                        MateStatusDot(chat: minionChat)
                    }
                    .help(MateStatusDot.helpText(for: minionChat, role: "Minion") + " — runs the board day to day")
                }
                ObligationsPill(boardID: board.id, autoRefresh: false)
                if let active = activeCoordinatorForContextPill {
                    ContextPressurePill(
                        boardID: board.id,
                        targetRole: active.role,
                        mateLink: active.link,
                        chat: chat(for: active.link),
                        autoRefresh: false
                    )
                }
                Spacer(minLength: 4)
                HStack(spacing: 2) {
                    yardButton
                    openMateButton(m)
                    mateMenu(m)
                }
                .fixedSize()
            }
            .padding(.horizontal, 12)
            .frame(minHeight: Self.statusSublineHeight(scale: textScale))
            .background(Theme.toolbar)

            Rectangle()
                .fill(Theme.hairline)
                .frame(height: 1)
        }
    }

    private var yardButton: some View {
        Button {
            withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.fullView = true } }
        } label: {
            Image(systemName: ShippingYard.symbol)
                .dsFont(.meta, weight: .semibold)
        }
        .buttonStyle(ActionButtonStyle(tier: .icon))
        .help(ShippingYard.help + ". Esc returns to the board")
        .accessibilityLabel(ShippingYard.title)
    }

    private func openMateButton(_ m: MateLink) -> some View {
        let c = chat(for: m)
        return AgentOpenIconButton(runtime: m.effectiveRuntime) {
            let fallback = c.snapshot?.link
            Task { @MainActor in _ = await AgentOpener.open(mate: m, fallbackLink: fallback, store: store) }
        }
        .disabled(!AgentOpener.canOpen(mate: m, fallbackLink: c.snapshot?.link))
    }

    private func mateMenu(_ m: MateLink) -> some View {
        let groups = store.agentChats(for: board.id)
        return Menu {
            if !groups.isEmpty {
                Menu("Switch to Agent Chat") {
                    AgentChatMenuItems(board: board, groups: groups, includeCaptain: false)
                }
                Divider()
            }
            Button((board.rex != nil || m.effectiveRuntime == .rex) ? "Use Another Rex Pane…" : "Use Another Thread…") {
                pickingThread = true
            }
            Button("Start New Captain Session") { Task { await startMate() } }
                .disabled(!board.hasAgentWorkspace)
            Divider()
            if board.minion == nil {
                Button("Start Minion (runs the board for the captain)") { Task { await startMinion() } }
                    .disabled(!board.hasAgentWorkspace || startingMinion)
            } else if let minion = board.minion {
                Button {
                    let mc = chat(for: minion)
                    let fallback = mc.snapshot?.link
                    Task { @MainActor in _ = await AgentOpener.open(mate: minion, fallbackLink: fallback, store: store) }
                } label: {
                    AgentOpenMenuLabel(runtime: minion.effectiveRuntime,
                                       text: minion.effectiveRuntime == .rex ? "Open Minion in Rex" : "Open Minion in T3")
                }
                Button("Remove Minion") {
                    if minion.effectiveRuntime == .rex {
                        agents.rexRuntime?.revokeCoordinator(minion)
                    }
                    store.setMinion(nil, for: board.id)
                    store.updateMatePanel(for: board.id) { if $0.tab == .minion { $0.tab = .chat } }
                }
            }
            Divider()
            Button("Copy Board Link") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(DeepLink.board(board.id).string, forType: .string)
            }
            Divider()
            Button("Remove Captain", role: .destructive) {
                if m.effectiveRuntime == .rex {
                    agents.rexRuntime?.revokeCoordinator(m)
                }
                store.setMate(nil, for: board.id)
            }
        } label: {
            Image(systemName: "ellipsis")
                .dsFont(.meta, weight: .semibold)
        }
        .menuStyle(.button)
        .buttonStyle(ActionButtonStyle(tier: .icon))
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Captain options")
        .accessibilityLabel("Captain options")
    }

    private var closeButton: some View {
        Button(action: close) {
            Image(systemName: "xmark")
                .dsFont(.micro, weight: .bold)
        }
        .buttonStyle(ActionButtonStyle(tier: .icon))
        .help("Close")
        .accessibilityLabel("Close")
    }

    // MARK: No captain yet

    @ViewBuilder
    private var emptyState: some View {
        VStack(spacing: 14) {
            Spacer()
            Image(systemName: "sailboat").uiFont(size: 30).foregroundStyle(Theme.amberText.opacity(0.85))
            Text("No captain for this board").dsFont(.title).foregroundStyle(Theme.text)
            if !board.hasAgentWorkspace {
                Text(RuntimeRegistry.rexEnabled()
                     ? "A captain is a Rex pane or T3 Code thread that plans and coordinates this board through Clawban's MCP tools. "
                       + "Link the board to a repository or T3 project first."
                     : "A captain is a T3 Code thread that plans and coordinates this board through Clawban's MCP tools. "
                       + "Link the board to a T3 Code project first.")
                    .multilineTextAlignment(.center).dsFont(.body).foregroundStyle(Theme.textDim)
                Button("Board Settings…") { editingBoard = board }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
            } else if let rex = board.rex {
                Text("Start two Rex panes in \(rex.repoTitle): a captain you talk to, and a minion that "
                     + "runs the board (plans work into cards, keeps Linear in sync, starts and steers agents) and "
                     + "brings the captain only what needs you.")
                    .multilineTextAlignment(.center).dsFont(.body).foregroundStyle(Theme.textDim)
                Button {
                    Task { await startMate() }
                } label: {
                    HStack(spacing: 6) {
                        if starting { Spinner(color: Theme.onColor(Theme.amber), size: 10) } else { Image(systemName: "sparkles") }
                        Text(starting ? "Starting…" : "Start captain session")
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .primary, tint: Theme.amber))
                .disabled(starting)
                .shimmer(starting, cornerRadius: DS.Radius.md)
                Button("Use existing Rex pane…") { pickingThread = true }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
            } else if let t3 = board.t3 {
                Text("Start two T3 Code threads in \(t3.projectTitle): a captain you talk to, and a minion that "
                     + "runs the board (plans work into cards, keeps Linear in sync, starts and steers agents) and "
                     + "brings the captain only what needs you.")
                    .multilineTextAlignment(.center).dsFont(.body).foregroundStyle(Theme.textDim)
                Button {
                    Task { await startMate() }
                } label: {
                    HStack(spacing: 6) {
                        if starting { Spinner(color: Theme.onColor(Theme.amber), size: 10) } else { Image(systemName: "sparkles") }
                        Text(starting ? "Starting…" : "Start captain session")
                    }
                }
                .buttonStyle(ActionButtonStyle(tier: .primary, tint: Theme.amber))
                .disabled(starting)
                .shimmer(starting, cornerRadius: DS.Radius.md)
                Button("Use existing thread…") { pickingThread = true }
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
            }
            if let startError {
                Label(startError, systemImage: "exclamationmark.octagon.fill")
                    .dsFont(.meta).foregroundStyle(Theme.redText).multilineTextAlignment(.center)
            }
            Spacer()
        }
        .padding(24)
        .frame(maxWidth: .infinity)
    }

    private func startMinion() async {
        startingMinion = true
        startError = nil
        defer { startingMinion = false }
        do {
            _ = try await MateSession.startMinion(boardID: board.id, store: store, rexRuntime: agents.rexRuntime)
        } catch {
            store.notice = "Couldn't start the minion: " + error.localizedDescription
        }
    }

    private func startMate() async {
        starting = true
        startError = nil
        defer { starting = false }
        do {
            let started = try await MateSession.startWithMinion(boardID: board.id, store: store, rexRuntime: agents.rexRuntime)
            if let e = started.minionError {
                store.notice = "Started the captain without a minion. Couldn't start the minion: " + e.localizedDescription
            }
        } catch {
            startError = error.localizedDescription
        }
    }
}

/// Quiet flat status dot for a captain or minion in the 36pt header, 24pt mono subline, or `MateStatusChip`.
struct MateStatusDot: View {
    var chat: MateChat
    var showHealthyDot: Bool = true

    var body: some View {
        Group {
            if chat.needsInput {
                PulseDot(color: Theme.amber, size: 6)
            } else if chat.isActive {
                Spinner(color: Theme.blue, size: 9)
            } else if let s = chat.status, s.isFinishedBadly {
                StatusDot(color: Theme.red, size: 6)
            } else if showHealthyDot {
                StatusDot(color: Theme.green.opacity(0.85), size: 6)
            }
        }
        .accessibilityHidden(true)
    }

    @MainActor
    static func compactStatusText(for chat: MateChat) -> String? {
        if chat.needsInput { return "needs you" }
        if chat.isActive { return chat.isSending ? "sending" : "working" }
        if let s = chat.status, s.isFinishedBadly {
            return s.rawValue.replacingOccurrences(of: "_", with: " ")
        }
        return nil
    }

    @MainActor
    static func statusLabel(for chat: MateChat) -> String? {
        if let compact = compactStatusText(for: chat) { return compact }
        guard let s = chat.status else { return nil }
        return s == .unknown ? "…" : s.rawValue.replacingOccurrences(of: "_", with: " ")
    }

    @MainActor
    static func statusTextColor(for chat: MateChat) -> Color {
        if chat.needsInput { return Theme.amberText }
        if chat.isActive { return Theme.blue }
        if let s = chat.status, s.isFinishedBadly { return Theme.redText }
        return Theme.textDim
    }

    @MainActor
    static func helpText(for chat: MateChat, role: String = "Captain") -> String {
        if let label = statusLabel(for: chat), label != "…" { return "\(role): \(label)" }
        return "\(role) ready"
    }
}

/// Inline status dot in single-row `WorkspaceHeader`; turns into a quiet chat switcher when card agents exist.
private struct MateHeaderStatusDot: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var chat: MateChat

    var body: some View {
        let groups = store.agentChats(for: board.id)
        if groups.isEmpty {
            MateStatusDot(chat: chat)
                .help(MateStatusDot.helpText(for: chat))
                .accessibilityLabel(MateStatusDot.helpText(for: chat))
        } else {
            Menu {
                AgentChatMenuItems(board: board, groups: groups)
            } label: {
                MateStatusDot(chat: chat)
            }
            .menuStyle(.button)
            .buttonStyle(ActionButtonStyle(tier: .icon))
            .menuIndicator(.hidden)
            .help(MateStatusDot.helpText(for: chat) + " — click to switch to an agent chat")
            .accessibilityLabel("Switch chat")
        }
    }
}

struct MateStatusChip: View {
    var chat: MateChat

    var body: some View {
        HStack(spacing: 4) {
            MateStatusDot(chat: chat, showHealthyDot: false)
            if let label = MateStatusDot.statusLabel(for: chat) {
                Text(label).foregroundStyle(MateStatusDot.statusTextColor(for: chat))
            }
        }
        .dsFont(.meta)
        .lineLimit(1)
        .fixedSize()
    }
}

// MARK: Thread Polling

/// Keeps a captain or minion thread's transcript and header status chip updated while the panel is open,
/// independent of which tab is currently mounted.
struct MateThreadPolling: ViewModifier {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var boardID: UUID
    var mateLink: MateLink?
    var workspaceRoot: String?
    var updateMateLink: Bool
    /// A hidden (kept-alive) panel doesn't poll; it catches up when it's shown.
    @Environment(\.canvasActive) private var panelActive

    func body(content: Content) -> some View {
        let pollID = panelActive ? mateLink.map { "\($0.effectiveRuntime.rawValue):\($0.threadID)" } : nil
        content
            // Transcript: fast while a run is active, slow when idle.
            .task(id: pollID) {
                guard let mateLink else { return }
                let chat = MateChat.forAgent(mateLink.threadID, runtime: mateLink.effectiveRuntime, rex: mateLink.rex,
                                             workspaceRoot: workspaceRoot, rexRuntime: agents.rexRuntime)
                while !Task.isCancelled {
                    await chat.pollTranscript()
                    let fast = chat.isActive || chat.needsInput
                    try? await Task.sleep(for: .milliseconds(fast ? 400 : 3000))
                }
            }
            // Thread/pane state through CLI, less often.
            .task(id: pollID.map { "cli-\($0)" }) {
                guard let mateLink else { return }
                let chat = MateChat.forAgent(mateLink.threadID, runtime: mateLink.effectiveRuntime, rex: mateLink.rex,
                                             workspaceRoot: workspaceRoot, rexRuntime: agents.rexRuntime)
                while !Task.isCancelled {
                    await chat.refresh()
                    if updateMateLink, mateLink.effectiveRuntime == .t3, let link = chat.snapshot?.link,
                       let m = store.board(boardID)?.mate, m.threadID == chat.threadID, m.link != link {
                        store.setMate(MateLink(threadID: m.threadID, link: link, startedAt: m.startedAt), for: boardID)
                    }
                    try? await Task.sleep(for: .seconds(chat.isActive ? 5 : 15))
                }
            }
    }
}

// MARK: Scroll Pinning

/// Non-observable coalescer so scheduling a deferred `scrollTo` never mutates view `@State`.
@MainActor
private final class ScrollToBottomCoalescer {
    private var task: Task<Void, Never>?

    func schedule(_ action: @escaping @MainActor () -> Void) {
        guard task == nil else { return }
        task = Task { @MainActor [weak self] in
            await Task.yield()
            self?.task = nil
            guard !Task.isCancelled else { return }
            action()
        }
    }

    func cancel() {
        task?.cancel()
        task = nil
    }
}

// MARK: Conversation

/// How tall the parts docked under the transcript may get, so that all of them fit in the panel together.
enum ChatDockHeights {
    /// What the form needs besides its question list (header, buttons, padding), plus the tray's collapsed bar.
    static let formChrome: CGFloat = 130

    static func tray(panel: CGFloat, hasForm: Bool) -> CGFloat {
        hasForm ? max(panel - formChrome, 0) * 0.3 : panel * 0.45
    }

    static func form(panel: CGFloat) -> CGFloat { max(panel - formChrome, 0) * 0.6 }
}

/// The `/word` being typed in the chat composer.
struct T3SlashToken: Equatable {
    var range: NSRange
    var query: String
}

struct MateConversation: View {
    var board: Board
    var chat: MateChat
    /// Shows the panel's Canvas tab.
    var openCanvas: () -> Void = {}
    /// Who the composer talks to ("captain", "minion" or "agent").
    var who = "captain"
    /// The card whose agent this chat is with, when it isn't the captain or minion.
    var agentCard: Card?
    /// A mission's own mate, when this chat is with it (`who` is then "mission mate").
    var mateLink: MateLink?
    /// Mission ID when `who == "mission mate"`, so workspace recovery can hand off to a fresh mission mate.
    var missionID: UUID? = nil
    /// Optional recovery override for specialized hosts such as `PRChatPane`.
    var customRecovery: ChatCustomRecovery? = nil
    /// Inside `MissionWorkbenchView` the live canvas is already pinned on the left, so show a 1-line pill instead of
    /// duplicating a 340 pt web view in the transcript.
    var compactCanvases = false
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @State private var focusRequest = 0
    @State private var pinToBottomRequest = 0
    @State private var preview: PreviewTarget?
    @State private var dropTargeted = false
    @State private var textDropTargeted = false
    @State private var panelHeight: CGFloat = 600
    @State private var pickingCaptainThread = false
    @State private var switchingCardThread = false
    @State private var lastShownErrorID: UUID?
    @State private var lastShownRefreshMessage: String?

    private var toastDedupKey: String { "chat-error:\(chat.threadID)" }

    private var recoveryRole: ChatRecoveryRole {
        if let customRecovery { return customRecovery.role }
        if let agentCard { return .cardAgent(agentCard.id) }
        if who == "minion" { return .minion }
        if who == "mission mate", let missionID { return .missionMate(missionID) }
        return .captain
    }

    private var canStartFreshSession: Bool {
        if customRecovery != nil { return board.t3 != nil }
        if let agentCard {
            return AppStore.effectiveT3(agentCard, board) != nil || AppStore.effectiveRex(agentCard, board) != nil
        }
        return board.hasAgentWorkspace
    }

    private var canSwitchThread: Bool {
        switch recoveryRole {
        case .captain: board.hasAgentWorkspace
        case .cardAgent: agentCard != nil && chat.runtime == .t3
        case .minion, .missionMate, .prChat, .reviewBuddy: false
        }
    }

    private var hasPendingDraft: Bool {
        chat.pendingMessageForRecovery() != nil
    }

    private var targetMate: MateLink? {
        if let agentCard { return agentCard.agent?.chatLink }
        if let mateLink { return mateLink }
        return who == "minion" ? board.minion : board.mate
    }

    private var threadLink: String? {
        chat.snapshot?.link ?? targetMate?.link
    }

    private var openInRuntime: (() -> Void)? {
        guard let target = targetMate, AgentOpener.canOpen(mate: target, fallbackLink: threadLink) else { return nil }
        let fallback = threadLink
        let store = store
        return {
            Task { @MainActor in _ = await AgentOpener.open(mate: target, fallbackLink: fallback, store: store) }
        }
    }

    var body: some View {
        let pending = chat.pendingRequest
        let form = pending?.id == chat.setAsideRequestID ? nil : pending
        VStack(spacing: 0) {
            MateTranscriptView(
                board: board,
                chat: chat,
                openCanvas: openCanvas,
                who: who,
                compactCanvases: compactCanvases,
                pinToBottomRequest: pinToBottomRequest,
                onPreview: { preview = $0 }
            )
            .modifier(ChatLinkScope(boardID: board.id))
            // The form has its own header, so the bar would only repeat it.
            if form == nil {
                RunStateBar(state: chat.runState, sending: chat.isSending, queued: chat.runtime == .rex ? 0 : chat.t3Queue.count,
                            answerLabel: pending != nil ? "Answer" : (chat.runtime == .rex ? "Open in Rex" : "Answer in T3"),
                            answerRuntime: pending != nil ? nil : chat.runtime,
                            onAnswer: pending != nil ? { chat.setAsideRequestID = nil } : openInRuntime)
            }
            if who == "captain" {
                BoardInboxTray(board: board, maxHeight: ChatDockHeights.tray(panel: panelHeight, hasForm: form != nil))
                    .modifier(ChatLinkScope(boardID: board.id))
            }
            Rectangle().fill(Theme.hairline).frame(height: 1)
            if let form {
                RequestForm(request: form, who: who, maxHeight: ChatDockHeights.form(panel: panelHeight),
                            send: {
                                try await chat.respond(form, $0)
                                if let id = agentCard?.id { Task { await agents.refresh(cardID: id) } }
                            }, openInT3: openInRuntime,
                            writeMessage: { chat.setAsideRequestID = form.id; focusRequest += 1 })
                    .id(form.id)
            } else {
                MateComposerSection(
                    board: board,
                    chat: chat,
                    who: who,
                    agentCard: agentCard,
                    focusRequest: $focusRequest,
                    textDropTargeted: $textDropTargeted,
                    onPreview: { preview = $0 },
                    onSent: { pinToBottomRequest += 1 }
                )
            }
        }
        .overlay {
            if dropTargeted || textDropTargeted {
                RoundedRectangle(cornerRadius: DS.Radius.lg)
                    .strokeBorder(Theme.focusRing, style: StrokeStyle(lineWidth: 1.5, dash: [6]))
                    .background(Theme.selectionFill, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
                    .overlay(
                        Label("Drop files to attach", systemImage: "paperclip")
                            .dsFont(.body, weight: .medium)
                            .foregroundStyle(Theme.text)
                    )
                    .padding(6)
                    .allowsHitTesting(false)
            }
        }
        .onDrop(of: MateAttachments.dropContentTypes, isTargeted: $dropTargeted) { providers in
            handleDrop(providers)
        }
        // Measure the height the panel gives, not what the content takes: the docked parts are sized from it, so
        // content that overflows would raise its own limit and push the form's buttons off the window.
        .frame(minHeight: 0, maxHeight: .infinity, alignment: .bottom)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { panelHeight = $0 }
        .sheet(item: $preview) { p in ImagePreviewSheet(url: p.url, name: p.name) }
        .sheet(isPresented: $pickingCaptainThread) {
            if board.rex != nil || board.mate?.effectiveRuntime == .rex {
                RexMatePicker(board: board) { link in
                    let newChat = MateChat.forAgent(link.threadID, runtime: link.effectiveRuntime, rex: link.rex,
                                                    workspaceRoot: board.rex?.repoPath, rexRuntime: agents.rexRuntime)
                    ChatErrorRecovery.transferDraft(from: chat, to: newChat)
                    if let oldMate = store.board(board.id)?.mate, oldMate.effectiveRuntime == .rex {
                        agents.rexRuntime?.revokeCoordinator(oldMate)
                    }
                    chat.clearError()
                    store.toasts.dismiss(dedupKey: toastDedupKey)
                    store.setMate(link, for: board.id)
                }
            } else {
                ThreadPicker(board: board) { t in
                    let newChat = MateChat.forThread(t.id)
                    ChatErrorRecovery.transferDraft(from: chat, to: newChat)
                    chat.clearError()
                    store.toasts.dismiss(dedupKey: toastDedupKey)
                    store.setMate(MateLink(threadID: t.id, link: t.link, startedAt: .now), for: board.id)
                }
            }
        }
        .sheet(isPresented: $switchingCardThread) {
            if let card = agentCard {
                ThreadSwitchSheet(cardID: card.id)
            }
        }
        .onAppear {
            if let event = chat.lastErrorEvent { presentErrorToast(event) }
        }
        .onChange(of: chat.lastErrorEvent) { _, event in
            if let event { presentErrorToast(event) }
        }
        .onChange(of: chat.error) { _, error in
            if error == nil {
                lastShownRefreshMessage = nil
                store.toasts.dismiss(dedupKey: toastDedupKey)
            }
        }
        .onChange(of: chat.threadID) { oldID, _ in
            store.toasts.dismiss(dedupKey: "chat-error:\(oldID)")
            lastShownErrorID = nil
            lastShownRefreshMessage = nil
        }
        .onChange(of: agentCard?.agent?.threadID) { oldID, newID in
            guard let oldID, let newID, oldID != newID else { return }
            let oldChat = MateChat.forAgent(oldID, runtime: chat.runtime)
            let newChat = MateChat.forAgent(newID, runtime: agentCard?.agent?.effectiveRuntime ?? .t3)
            ChatErrorRecovery.transferDraft(from: oldChat, to: newChat)
            oldChat.clearError()
            store.toasts.dismiss(dedupKey: "chat-error:\(oldID)")
        }
    }

    private func presentErrorToast(_ event: MateChat.ErrorEvent) {
        guard event.id != lastShownErrorID else { return }
        if event.source == .refresh {
            guard event.message != lastShownRefreshMessage else { return }
            lastShownRefreshMessage = event.message
        }
        lastShownErrorID = event.id

        let role = recoveryRole
        let pres = ChatErrorRecovery.presentation(
            for: event.message,
            role: role,
            hasPendingDraft: hasPendingDraft,
            canStartFreshSession: canStartFreshSession,
            canSwitchThread: canSwitchThread
        )

        var actions: [ToastAction] = []
        if let primaryTitle = pres.primaryActionTitle {
            actions.append(ToastAction(
                title: primaryTitle,
                systemImage: "arrow.clockwise",
                tier: .primary,
                tint: Theme.amber
            ) {
                await recoverSession(role: role)
            })
        }
        if pres.showsSwitchThread {
            actions.append(ToastAction(title: "Switch Thread…", tier: .secondary) {
                switch role {
                case .captain: pickingCaptainThread = true
                case .cardAgent: switchingCardThread = true
                default: break
                }
                return false
            })
        }

        var iconActions: [ToastIconAction] = []
        if let openInRuntime {
            iconActions.append(ToastIconAction(
                systemImage: "arrow.up.forward.square",
                help: chat.runtime == .rex ? "Open in Rex" : "Open in T3 Code",
                handler: openInRuntime
            ))
        }

        store.toasts.show(ToastItem(
            dedupKey: toastDedupKey,
            tone: pres.tone,
            title: pres.title,
            detail: pres.detail,
            rawDetail: pres.rawDetail,
            actions: actions,
            iconActions: iconActions,
            duration: pres.isPersistent ? nil : .seconds(6)
        ))
    }

    private func recoverSession(role: ChatRecoveryRole) async -> Bool {
        let boardID = board.id
        let oldChat = chat
        let oldThreadID = oldChat.threadID
        do {
            let sentDraft: Bool
            if let customRecovery {
                let pending = oldChat.pendingMessageForRecovery()
                sentDraft = try await customRecovery.recover(pending?.text ?? "", pending?.images ?? [])
                oldChat.clearError()
                if sentDraft {
                    oldChat.clearPendingMessageAfterRecovery()
                }
            } else {
                switch role {
                case .captain:
                    let result = try await ChatErrorRecovery.recoverCoordinator(
                        role: .mate,
                        boardID: boardID,
                        oldChat: oldChat,
                        store: store,
                        agents: agents,
                        startMate: {
                            try await MateSession.start(boardID: boardID, store: store, rexRuntime: agents.rexRuntime)
                        }
                    )
                    sentDraft = result.sentDraft
                case .minion:
                    let result = try await ChatErrorRecovery.recoverCoordinator(
                        role: .minion,
                        boardID: boardID,
                        oldChat: oldChat,
                        store: store,
                        agents: agents,
                        startMate: {
                            try await MateSession.startMinion(boardID: boardID, store: store, rexRuntime: agents.rexRuntime)
                        }
                    )
                    sentDraft = result.sentDraft
                case .missionMate(let targetMissionID):
                    let result = try await ChatErrorRecovery.recoverCoordinator(
                        role: .missionMate(targetMissionID),
                        boardID: boardID,
                        oldChat: oldChat,
                        store: store,
                        agents: agents,
                        startMate: {
                            try await MateSession.startMissionMate(
                                boardID: boardID,
                                missionID: targetMissionID,
                                store: store,
                                handoff: true,
                                rexRuntime: agents.rexRuntime
                            )
                        }
                    )
                    sentDraft = result.sentDraft
                case .cardAgent(let cardID):
                    let pending = oldChat.pendingMessageForRecovery()
                    let extra = pending.map { MateAttachments.messageText($0.text, images: $0.images) } ?? ""
                    if let refusal = await agents.startAgent(cardID: cardID, extraInstructions: extra, allowReplacingLiveAgent: true) {
                        throw T3Error(message: refusal)
                    }
                    guard let updatedThread = store.card(cardID)?.agent?.threadID, updatedThread != oldThreadID else {
                        throw T3Error(message: agents.lastError ?? "Couldn't start a new agent thread for this card.")
                    }
                    oldChat.clearError()
                    oldChat.clearPendingMessageAfterRecovery()
                    sentDraft = !extra.isEmpty
                case .prChat, .reviewBuddy:
                    return false
                }
            }

            store.toasts.show(ToastItem(
                dedupKey: "chat-recovered:\(boardID.uuidString)",
                tone: .success,
                title: role.recoveredSuccessTitle(sentDraft: sentDraft),
                duration: .seconds(3.5)
            ))
            return true
        } catch {
            store.toasts.show(ToastItem(
                dedupKey: "chat-recovery-failed:\(oldThreadID)",
                tone: .error,
                title: "Couldn't start new \(role.shortName)",
                detail: error.localizedDescription,
                rawDetail: error.localizedDescription,
                duration: .seconds(6)
            ))
            return false
        }
    }

    private func handleDrop(_ providers: [NSItemProvider]) -> Bool {
        MateAttachments.loadDropped(providers) { chat.draftImages.append($0) }
    }
}

/// Segmented tab bar for `MatePanel`, isolated so `boardSignal` updates only re-render the badge.
private struct MatePanelTabPicker: View {
    @Environment(AppStore.self) private var store
    var board: Board
    var tabs: [MatePanelTab]
    var selection: Binding<MatePanelTab>

    private func label(_ t: MatePanelTab, needs: Int) -> String {
        t == .inbox && needs > 0 ? "Inbox · \(needs)" : t.rawValue
    }

    var body: some View {
        let waitingCount = store.summary(for: board.id).needingUserIDs.reduce(into: 0) { count, id in
            if let a = store.card(id)?.agent, a.needsInput, !a.isSettled { count += 1 }
        }
        let needs = board.inboxNeedsUserCount + waitingCount
        Picker("", selection: selection) {
            ForEach(tabs, id: \.self) { Text(label($0, needs: needs)).tag($0) }
        }
        .labelsHidden()
        .pickerStyle(.segmented)
        .controlSize(.small)
        .fixedSize()
    }
}

/// Isolated transcript scroll view so composer keystrokes and hover state never re-evaluate transcript rows.
private struct MateTranscriptView: View {
    var board: Board
    var chat: MateChat
    var openCanvas: () -> Void
    var who: String
    var compactCanvases: Bool
    var pinToBottomRequest: Int
    var onPreview: (PreviewTarget) -> Void

    @Environment(AppStore.self) private var store
    @State private var pinnedToBottom = true
    @State private var window = TranscriptWindow()
    @State private var scrollCoalescer = ScrollToBottomCoalescer()

    /// A ⌘-clicked part of a page in this transcript: quote it in this chat's composer, not another one.
    private func askHere(_ quote: String) {
        store.mateMentionRequest = MateMentionRequest(quote: quote, chat: ObjectIdentifier(chat))
    }

    private func setPinned(_ pinned: Bool) {
        pinnedToBottom = pinned
        if pinned {
            window.release()
        } else {
            window.hold(in: chat.items)
            scrollCoalescer.cancel()
        }
    }

    /// Builds earlier items above the ones shown, keeping the item that was first where the user is reading.
    private func showEarlier(_ proxy: ScrollViewProxy) {
        setPinned(false)
        guard let first = window.showEarlier(in: chat.items) else { return }
        let items = chat.items
        let boardCanvasIDs = Set(board.boardCanvases.map(\.id))
        let inline = MateTranscript.inlineCanvases(items).filter { boardCanvasIDs.contains($0.value) }
        let start = window.start(in: items)
        let rendered = TranscriptBlock.group(items[start...], standalone: Set(inline.keys))
        // The item may be folded into a block with earlier ones now: scroll to the block.
        let block = rendered.first { $0.contains(first) }?.id ?? first
        scrollCoalescer.schedule { proxy.scrollTo(block, anchor: .top) }
    }

    private func scheduleScrollToBottom(_ proxy: ScrollViewProxy) {
        scrollCoalescer.schedule {
            guard pinnedToBottom else { return }
            proxy.scrollTo("bottom", anchor: .bottom)
        }
    }

    /// A plain stack over a window of the items, never a `LazyVStack`: with short tool rows next to tall web cards,
    /// the lazy stack's prefetch kept re-arming its own layout transaction and held the main thread at 100% CPU.
    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if !chat.loaded {
                        ForEach(0..<3, id: \.self) { i in
                            RoundedRectangle(cornerRadius: DS.Radius.lg).fill(Theme.card)
                                .frame(width: [220, 280, 160][i], height: 44)
                                .frame(maxWidth: .infinity, alignment: i == 1 ? .trailing : .leading)
                                .shimmer(cornerRadius: DS.Radius.lg)
                        }
                    } else if chat.items.isEmpty && chat.queue.isEmpty && chat.t3Queue.isEmpty {
                        Text(chat.status == .missing
                             ? (chat.runtime == .rex ? "Rex can't find this pane any more." : "T3 can't find this thread any more.")
                             : "No messages yet.")
                            .dsFont(.body).foregroundStyle(Theme.textDim)
                            .frame(maxWidth: .infinity).padding(.top, 30)
                    }
                    let items = chat.items
                    let hidden = window.start(in: items)
                    let boardCanvasIDs = Set(board.boardCanvases.map(\.id))
                    // Over all items: an older call must not show the canvas just because the latest one is hidden.
                    let inline = boardCanvasIDs.isEmpty
                        ? [:]
                        : MateTranscript.inlineCanvases(items).filter { boardCanvasIDs.contains($0.value) }
                    let renderedBlocks = TranscriptBlock.group(items[hidden...], standalone: Set(inline.keys))
                    if hidden > 0 {
                        Button { showEarlier(proxy) } label: {
                            Label("Show earlier messages (\(hidden) hidden)", systemImage: "chevron.up")
                                .dsFont(.mono).foregroundStyle(Theme.textDim)
                                .frame(maxWidth: .infinity).padding(.vertical, 5)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    ForEach(renderedBlocks) { block in
                        switch block {
                        case .activity(let steps):
                            ActivityRow(items: steps).equatable()
                        case .item(let item):
                            VStack(alignment: .leading, spacing: 8) {
                                TranscriptRow(item: item, onOpenImage: { img in onPreview(PreviewTarget(url: img.url, name: img.name)) })
                                    .equatable()
                                if case .tool(let t) = item.kind, let page = t.page {
                                    InlineHTMLCard(page: page, onPick: { pick in
                                        askHere(CanvasPicker.quote(pick, source: CanvasPicker.source(page: page.title)))
                                    })
                                }
                                if let canvasID = inline[item.id] {
                                    if compactCanvases {
                                        CompactCanvasPill(board: board, canvasID: canvasID, openCanvas: openCanvas)
                                    } else {
                                        InlineCanvasCard(board: board, canvasID: canvasID, openCanvas: openCanvas,
                                                         onPick: { pick, canvas in
                                            askHere(CanvasPicker.quote(pick, source: CanvasPicker.source(
                                                canvas: canvas.title, version: canvas.version)))
                                        })
                                    }
                                }
                            }
                        }
                    }
                    // T3's queue first (what really waits on the thread, whoever sent it), then sends T3 doesn't show yet.
                    ForEach(chat.t3Queue) { run in
                        QueuedMessageRow(run: run, chat: chat, who: who,
                                         onOpenImage: { img in onPreview(PreviewTarget(url: img.url, name: img.name)) })
                    }
                    ForEach(chat.queue) { p in
                        MessageBubble(text: p.text, isUser: true,
                                      images: p.images.map { TranscriptImage(id: $0.id.uuidString, name: $0.url.lastPathComponent,
                                                                             url: $0.url, sentAsPath: true) })
                            .shimmer().opacity(0.8)
                            .frame(maxWidth: .infinity, alignment: .trailing)
                    }
                }
                .padding(.horizontal, 14).padding(.vertical, 12)
                // One selectable container for the whole transcript, so a drag runs across paragraphs, list items,
                // tool rows and messages. Marking each `Text` on its own left every selection stuck inside one line.
                .textSelection(.enabled)
                // On the padded stack, so scrolling to its bottom edge reaches the real end of the content.
                .id("bottom")
            }
            // Opens at the bottom, and a short chat sits there. Growth is followed below, not by a `.sizeChanges` anchor.
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            .defaultScrollAnchor(.bottom, for: .alignment)
            .onScrollGeometryChange(for: TranscriptScrollPin.Sample.self) { g in
                .init(offset: g.contentOffset.y, content: g.contentSize.height, container: g.containerSize.height)
            } action: { old, new in
                switch TranscriptScrollPin.change(pinned: pinnedToBottom, from: old, to: new) {
                case .none: break
                case .pin: setPinned(true)
                case .unpin: setPinned(false)
                case .follow: scheduleScrollToBottom(proxy)
                }
                // Scrolled up to near the top: build the earlier items before the reader runs out of them.
                if new.nearTop, !old.nearTop, !pinnedToBottom, window.start(in: chat.items) > 0 {
                    showEarlier(proxy)
                }
            }
            .onChange(of: chat.items.last) { _, _ in
                if pinnedToBottom { scheduleScrollToBottom(proxy) }
            }
            .onChange(of: chat.queue.count + chat.t3Queue.count) { old, new in
                if new > old { setPinned(true); withAnimation { proxy.scrollTo("bottom", anchor: .bottom) } }
            }
            .onChange(of: pinToBottomRequest) { _, _ in
                setPinned(true)
            }
            .onChange(of: chat.threadID) {
                window = TranscriptWindow()
                pinnedToBottom = true
                scheduleScrollToBottom(proxy)
            }
            .onDisappear {
                scrollCoalescer.cancel()
            }
            .overlay(alignment: .bottomTrailing) {
                if !pinnedToBottom && chat.loaded {
                    Button {
                        setPinned(true)
                        withAnimation { proxy.scrollTo("bottom", anchor: .bottom) }
                    } label: {
                        Image(systemName: "arrow.down").dsFont(.meta, weight: .bold)
                            .foregroundStyle(Theme.text)
                            .frame(width: 26, height: 26)
                            .background(Theme.cardHover, in: Circle())
                            .overlay(Circle().strokeBorder(Theme.hairlineStrong, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    .help("Jump to latest")
                    .padding(10)
                }
            }
        }
    }
}

/// Isolated composer + `@`/`/` completion popups so typing never invalidates the transcript or dock.
private struct MateComposerSection: View {
    var board: Board
    var chat: MateChat
    var who: String
    var agentCard: Card?
    @Binding var focusRequest: Int
    @Binding var textDropTargeted: Bool
    var onPreview: (PreviewTarget) -> Void
    var onSent: () -> Void

    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    @State private var copiedDebug = false
    // `@` completion: cards by identifier, title, PR or branch
    @State private var mention: CardMentions.Token?
    @State private var mentionMatches: [MentionRow] = []
    @State private var mentionHighlight = 0
    @State private var dismissedMentionAt: Int?
    // `/` completion: the Claude Code skills and commands (user, project, plugin) the agent can run
    @State private var skills: [T3Skill] = []
    @State private var slash: T3SlashToken?
    @State private var slashMatches: [T3Skill] = []
    @State private var slashHighlight = 0
    @State private var dismissedSlashAt: Int?
    /// The composer's last cursor (markdown offset): where a ⌘-clicked card goes.
    @State private var lastCursor: Int?
    @State private var cursorRequest: ComposerTextView.CursorRequest?
    @State private var composerHeight: CGFloat = ComposerTextView.minHeight
    @State private var composerFocused = false
    @State private var composerHovered = false
    @State private var t3Providers: [T3Provider] = []

    var body: some View {
        VStack(spacing: 0) {
            // In the layout, above the input, so it pushes the transcript up instead of covering the field.
            if mentionOpen { mentionList.padding(.top, 6) }
            if slashOpen { slashList.padding(.top, 6) }
            composer
        }
        .task(id: "\(chat.runtime.rawValue)|\(skillWorkspaceRoot ?? "")") {
            let runtime = chat.runtime, root = skillWorkspaceRoot
            skills = await Task.detached { SkillCatalog.discover(for: runtime, workspaceRoot: root) }.value
        }
        .task(id: "\(chat.runtime.rawValue)|\(chat.threadID)") {
            guard chat.runtime == .t3 else { return }
            if ClawbanApp.isDemo {
                let loaded = await Task.detached { T3Models.load() }.value
                t3Providers = loaded.isEmpty ? T3Models.demoProviders : loaded
            } else if !ClawbanApp.isTesting {
                t3Providers = await Task.detached { T3Client.isInstalled ? T3Models.load() : [] }.value
                if chat.modelSelection == nil {
                    await chat.refreshModelSelection()
                }
            }
        }
        .onChange(of: store.mateMentionRequest, initial: true) { _, request in insertClickedCard(request) }
    }

    /// A T3 turn is running and there is nothing to send, so the button stops it.
    private var canStop: Bool {
        !canSend && chat.runtime == .t3 && chat.activeRunID != nil
    }

    private var canSend: Bool {
        (!chat.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !chat.draftImages.isEmpty)
    }

    private func copyDebug() {
        let board = board, items = chat.items
        let mateID = board.mate?.effectiveRuntime == .t3 ? board.mate?.threadID : nil
        let minionID = board.minion?.effectiveRuntime == .t3 ? board.minion?.threadID : nil
        let digest = agents.digestDebug(boardID: board.id)
        let reachable = agents.t3Reachable, rexReachable = agents.rexReachable, can = agents.canMessageThreads()
        let ghPausedUntil = agents.prs.pausedUntil
        let prEvents = agents.prEvents
        let deadLetters = agents.coordinatorDeadLetters
        let contextHealth = agents.contextHealthByThread
        let isRexBoard = board.rex != nil || board.mate?.effectiveRuntime == .rex
        let rexMate = board.mate?.rex
        let rexTelemetry = agents.rexRuntime?.telemetry
        Task {
            let (m, n, codexTrust, hookSnap) = await Task.detached {
                let m = mateID.flatMap { InboxActions.latestRun(threadID: $0) }
                let n = minionID.flatMap { InboxActions.latestRun(threadID: $0) }
                let trust: RexHookInstaller.CodexTrustStatus? = isRexBoard ? RexHookInstaller.codexTrustStatus() : nil
                let hook = rexMate.flatMap { rexTelemetry?.readHookSnapshot(agentID: $0.agentID, blockID: $0.blockID) }
                return (m, n, trust, hook)
            }.value
            let text = MateDebug.report(board: board, chatItems: items, context: .init(
                now: .now, t3Reachable: reachable, canMessage: can,
                lastDigestCheck: digest.check, lastDigestAttempt: digest.attempt, chatInViewSince: digest.inViewSince, mateRun: m, minionRun: n,
                rexReachable: isRexBoard ? rexReachable : nil,
                rexTelemetryTier: isRexBoard ? (hookSnap != nil ? "Tier 1 (hook)" : "Tier 3 (poll)") : nil,
                rexHookUpdatedAt: hookSnap?.updatedAt,
                codexTrustStatus: codexTrust,
                ghPausedUntil: ghPausedUntil,
                prEvents: prEvents,
                deadLetters: deadLetters,
                contextHealth: contextHealth))
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
            copiedDebug = true
            try? await Task.sleep(for: .seconds(1.5))
            copiedDebug = false
        }
    }

    private var composer: some View {
        @Bindable var chat = chat
        return VStack(alignment: .leading, spacing: 8) {
            VStack(alignment: .leading, spacing: 8) {
                if !chat.draftImages.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(chat.draftImages) { img in
                                ComposerThumbnail(image: img, onRemove: { remove(img) },
                                                  onOpen: { onPreview(PreviewTarget(url: img.url, name: img.url.lastPathComponent)) })
                            }
                        }
                        .padding(.top, 5).padding(.trailing, 5)
                    }
                }
                ZStack(alignment: .topLeading) {
                    if chat.draft.isEmpty {
                        Text(!chat.draftImages.isEmpty ? "Add a message, or just send the files"
                             : chat.needsInput ? "Message the \(who) (waits until you've answered)…"
                             : (chat.isActive && chat.runtime != .rex) ? "Message the \(who) (⏎ queues, ⌘⇧⏎ steers)…" : "Message the \(who), @ for a card, / for a skill…")
                            .dsFont(.body).foregroundStyle(Theme.textFaint)
                            .padding(.leading, 4).padding(.top, 1)
                            .allowsHitTesting(false)
                    }
                    ComposerTextView(text: $chat.draft, height: $composerHeight, focusRequest: focusRequest,
                                     onSubmit: { send() },
                                     onSteer: { send(steer: true) },
                                     onImages: { chat.draftImages.append(contentsOf: $0) },
                                     onFocusChange: { composerFocused = $0 },
                                     onCursorChange: { text, cursor in
                                         lastCursor = cursor
                                         DispatchQueue.main.async {
                                             updateMention(text: text, cursor: cursor)
                                             updateSlash(text: text, cursor: cursor)
                                         }
                                     },
                                     // The text view gets Escape before any shortcut button, so close here.
                                     onKey: handleKey,
                                     cursorRequest: cursorRequest,
                                     onDragTargeted: { textDropTargeted = $0 })
                        .frame(height: composerHeight)
                }
            }
            HStack(spacing: 4) {
                Button(action: pickFiles) {
                    Image(systemName: "paperclip").dsFont(.meta, weight: .medium)
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help("Attach files (or paste ⌘V / drag them in)")
                .accessibilityLabel("Attach files")
                ChatModelControls(chat: chat, providers: t3Providers)
                Spacer(minLength: 4)
                Button(action: copyDebug) {
                    Image(systemName: copiedDebug ? "checkmark" : "ladybug").dsFont(.micro)
                }
                .buttonStyle(ActionButtonStyle(tier: .icon, tint: copiedDebug ? Theme.green : nil))
                .help("Copy debug info (inbox state, digests, recent chat) to paste into a bug report")
                .accessibilityLabel("Copy debug info")
                .opacity(agentCard == nil && (composerHovered || copiedDebug) ? 1 : 0)   // the report is about the captain
                .disabled(agentCard != nil)
                if canStop {
                    // Nothing typed while a turn runs: the send button becomes Stop, as in T3.
                    Button { Task { await chat.stop() } } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "stop.fill").dsFont(.micro)
                            Text("Stop")
                        }
                    }
                    .buttonStyle(ActionButtonStyle(tier: .primary, tint: Theme.red))
                    .disabled(chat.isStopping)
                    .help("Stop the agent's current turn. Queued messages stay queued.")
                    .accessibilityLabel("Stop")
                } else {
                    Button(action: { send() }) {
                        HStack(spacing: 4) {
                            Text("Send")
                            Text("⌘⏎")
                                .dsFont(.micro, tabular: true)
                                .opacity(0.78)
                        }
                    }
                    .buttonStyle(ActionButtonStyle(tier: .primary))
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(!canSend)
                    .help(chat.runtime == .t3
                          ? "Send (⏎ / ⌘⏎). ⌘⇧⏎ steers the running turn. ⇧⏎ starts a new line."
                          : "Send (⏎ / ⌘⏎). ⇧⏎ starts a new line.")
                    .accessibilityLabel("Send")
                    .background {
                        Button("") { send(steer: true) }
                            .keyboardShortcut(.return, modifiers: [.command, .shift])
                            .disabled(!canSend)
                            .opacity(0)
                            .frame(width: 0, height: 0)
                            .accessibilityHidden(true)
                    }
                }
            }
        }
        .padding(.horizontal, 10).padding(.top, 9).padding(.bottom, 7)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: DS.Radius.md)
                .strokeBorder(composerFocused ? Theme.focusRing : Theme.hairlineStrong, lineWidth: 1)
        )
        .onHover { composerHovered = $0 }
        .padding(10)
    }

    // MARK: @ cards

    private var mentionOpen: Bool {
        guard let mention, mention.range.location != dismissedMentionAt else { return false }
        return !mentionMatches.isEmpty
    }

    private func updateMention(text: String, cursor: Int) {
        let token = CardMentions.token(in: text, cursor: cursor)
        if token?.query != mention?.query || token?.range.location != mention?.range.location { mentionHighlight = 0 }
        mention = token
        if token == nil || token?.range.location != dismissedMentionAt { dismissedMentionAt = nil }
        guard let token else {
            if !mentionMatches.isEmpty { mentionMatches = [] }
            return
        }
        let missions = MissionMentions.search(board.allMissions, query: token.query).map(MentionRow.mission)
        // Build O(1) column lookup once per search instead of scanning board columns per card.
        var columnsByBoard: [UUID: [UUID: (Int, BoardColumn)]] = [:]
        let cards = CardMentions.search(store.data.cards, query: token.query, boardID: board.id,
                                        details: { agents.prs.details($0) },
                                        column: { card in
                                            if let cached = columnsByBoard[card.boardID] {
                                                return cached[card.columnID]
                                            }
                                            guard let b = store.board(card.boardID) else {
                                                columnsByBoard[card.boardID] = [:]
                                                return nil
                                            }
                                            var map: [UUID: (Int, BoardColumn)] = Dictionary(minimumCapacity: b.columns.count)
                                            for (i, col) in b.columns.enumerated() { map[col.id] = (i, col) }
                                            columnsByBoard[card.boardID] = map
                                            return map[card.columnID]
                                        }).map(MentionRow.card)
        let boards = BoardMentions.search(store.boards, query: token.query, excluding: board.id).map(MentionRow.board)
        // The PR review chat can also pull in another board's captain, or an open mission's mate, to ask.
        let captains = board.review == nil ? [] : CaptainMentions.search(store.boards, query: token.query, excluding: board.id).map(MentionRow.captain)
        mentionMatches = missions + cards + captains + boards
    }

    /// One line of the `@` picker: a mission of this board, or a card.
    enum MentionRow: Identifiable {
        case mission(Mission)
        case card(CardMentions.Match)
        /// Another board, or one of its canvases.
        case board(BoardMentions.Match)
        /// Another board's captain, or one of its missions' mates (PR review chats).
        case captain(CaptainMentions.Match)

        var id: String {
            switch self {
            case .mission(let m): m.id.uuidString
            case .card(let m): m.card.id.uuidString
            case .board(let m): m.id
            case .captain(let m): m.id
            }
        }

        var reference: String {
            switch self {
            case .mission(let m): MissionMentions.reference(for: m)
            case .card(let m): CardMentions.reference(for: m.card)
            case .board(let m): m.reference
            case .captain(let m): m.reference
            }
        }
    }

    // MARK: / skills

    /// Where this chat's agent runs, for the project's own skills. Nil still offers the user's `~/.claude` ones.
    private var skillWorkspaceRoot: String? {
        if let card = agentCard {
            return card.rex?.repoPath ?? card.t3?.workspaceRoot ?? board.rex?.repoPath ?? board.t3?.workspaceRoot
        }
        return chat.runtime == .rex ? (board.rex?.repoPath ?? board.t3?.workspaceRoot) : (board.t3?.workspaceRoot ?? board.rex?.repoPath)
    }

    private var slashOpen: Bool {
        guard let slash, slash.range.location != dismissedSlashAt else { return false }
        return !slashMatches.isEmpty
    }

    private func updateSlash(text: String, cursor: Int) {
        let token = T3Skills.slashToken(in: text, cursor: cursor).map { T3SlashToken(range: $0.range, query: $0.query) }
        if token?.query != slash?.query || token?.range.location != slash?.range.location { slashHighlight = 0 }
        slash = token
        if token == nil || token?.range.location != dismissedSlashAt { dismissedSlashAt = nil }
        guard let token else {
            if !slashMatches.isEmpty { slashMatches = [] }
            return
        }
        slashMatches = Array(T3Skills.filter(skills, query: token.query).prefix(60))
    }

    private func chooseSkill(_ skill: T3Skill) {
        guard let slash else { return }
        let result = T3Skills.insert(skill, into: chat.draft, replacing: slash.range)
        chat.draft = result.text
        cursorRequest = .init(location: result.cursor)
        self.slash = nil
        slashMatches = []
        focusRequest += 1
    }

    private var slashList: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 1) {
                    ForEach(Array(slashMatches.enumerated()), id: \.element.id) { i, skill in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Image(systemName: skill.kind == .command ? "chevron.right.square" : "sparkles")
                                .dsFont(.micro)
                                .foregroundStyle(i == slashHighlight ? Theme.text : Theme.textFaint)
                                .frame(width: 14)
                            Text("/\(skill.name)")
                                .dsFont(.mono)
                                .foregroundStyle(Theme.text).lineLimit(1).layoutPriority(1)
                            Text(skill.description)
                                .dsFont(.meta).foregroundStyle(Theme.textDim).lineLimit(1)
                            Spacer(minLength: 0)
                            if skill.source != .user {
                                Text(skill.source.rawValue).dsFont(.micro).foregroundStyle(Theme.textFaint)
                            }
                        }
                        .padding(.horizontal, 8).padding(.vertical, 5)
                        .background(i == slashHighlight ? Theme.selectionFill : Color.clear,
                                    in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                        .overlay(
                            RoundedRectangle(cornerRadius: DS.Radius.sm)
                                .strokeBorder(i == slashHighlight ? Theme.selectionBorder : .clear, lineWidth: 1)
                        )
                        .contentShape(Rectangle())
                        .onTapGesture { chooseSkill(skill) }
                        .onHover { if $0 { slashHighlight = i } }
                        .id(skill.id)
                    }
                }
                .padding(4)
            }
            .frame(maxWidth: .infinity)
            .frame(height: min(CGFloat(slashMatches.count) * 26 + 8, 232))
            .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
            .padding(.horizontal, 10)
            .onChange(of: slashHighlight) { _, i in
                if slashMatches.indices.contains(i) { proxy.scrollTo(slashMatches[i].id) }
            }
        }
    }

    private func handleKey(_ key: ComposerTextView.ComposerKey) -> Bool {
        if slashOpen {
            switch key {
            case .up: slashHighlight = max(slashHighlight - 1, 0)
            case .down: slashHighlight = min(slashHighlight + 1, slashMatches.count - 1)
            case .submit, .tab: if slashMatches.indices.contains(slashHighlight) { chooseSkill(slashMatches[slashHighlight]) }
            case .escape: dismissedSlashAt = slash?.range.location
            }
            return true
        }
        guard mentionOpen else {
            guard key == .escape else { return false }
            // In the Shipping Yard Esc goes back to the board and leaves the docked panel as it was.
            if store.matePanel(for: board.id).fullView {
                withAnimation(Theme.snappy) { store.updateMatePanel(for: board.id) { $0.fullView = false } }
            } else {
                withAnimation(Theme.springy) { store.matePanelOpen = false }
            }
            return true
        }
        switch key {
        case .up: mentionHighlight = max(mentionHighlight - 1, 0)
        case .down: mentionHighlight = min(mentionHighlight + 1, mentionMatches.count - 1)
        case .submit, .tab: if mentionMatches.indices.contains(mentionHighlight) { choose(mentionMatches[mentionHighlight]) }
        case .escape: dismissedMentionAt = mention?.range.location
        }
        return true
    }

    /// A card or mission ⌘-clicked: mention it where the cursor was.
    private func insertClickedCard(_ request: MateMentionRequest?) {
        guard let request else { return }
        if let target = request.chat, target != ObjectIdentifier(chat) { return }
        if let quote = request.quote {
            store.mateMentionRequest = nil
            let result = CanvasPicker.insert(quote: quote, into: chat.draft, at: lastCursor)
            chat.draft = result.text
            lastCursor = result.cursor
            cursorRequest = .init(location: result.cursor)
            mention = nil
            mentionMatches = []
            focusRequest += 1
            return
        }
        let reference: String
        if let id = request.cardID, let card = store.card(id) {
            reference = CardMentions.reference(for: card)
        } else if let id = request.missionID, let mission = board.allMissions.first(where: { $0.id == id }) {
            reference = MissionMentions.reference(for: mission)
        } else if board.review != nil, let id = request.missionID,
                  let mission = store.board(containingMission: id)?.allMissions.first(where: { $0.id == id }) {
            reference = CaptainMentions.reference(mateOf: mission)
        } else if let url = request.pullRequestURL {
            reference = url
        } else if let text = request.text {
            reference = text
        } else {
            return
        }
        store.mateMentionRequest = nil
        let result = CardMentions.insert(reference: reference, into: chat.draft, at: lastCursor)
        chat.draft = result.text
        lastCursor = result.cursor
        cursorRequest = .init(location: result.cursor)
        mention = nil
        mentionMatches = []
        focusRequest += 1
    }

    private func choose(_ row: MentionRow) {
        guard let mention else { return }
        let result = CardMentions.insert(reference: row.reference, into: chat.draft, replacing: mention.range)
        chat.draft = result.text
        cursorRequest = .init(location: result.cursor)
        self.mention = nil
        mentionMatches = []
        focusRequest += 1
    }

    private var mentionList: some View {
        VStack(alignment: .leading, spacing: 1) {
            ForEach(Array(mentionMatches.enumerated()), id: \.element.id) { i, row in
                HStack(spacing: 8) {
                    switch row {
                    case .mission(let mission): missionRow(mission)
                    case .card(let m): cardRow(m)
                    case .board(let m): boardRow(m)
                    case .captain(let m): captainRow(m)
                    }
                }
                .padding(.horizontal, 8).padding(.vertical, 5)
                .background(i == mentionHighlight ? Theme.selectionFill : Color.clear,
                            in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                .overlay(
                    RoundedRectangle(cornerRadius: DS.Radius.sm)
                        .strokeBorder(i == mentionHighlight ? Theme.selectionBorder : .clear, lineWidth: 1)
                )
                .contentShape(Rectangle())
                .onTapGesture { choose(row) }
                .onHover { if $0 { mentionHighlight = i } }
            }
        }
        .padding(4)
        .frame(maxWidth: .infinity)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        .padding(.horizontal, 10)
    }

    @ViewBuilder private func missionRow(_ mission: Mission) -> some View {
        Text("mission")
            .dsFont(.mono)
            .foregroundStyle(Theme.accent)
            .frame(minWidth: 52, alignment: .leading)
        Text(mission.title).dsFont(.body).foregroundStyle(Theme.text).lineLimit(1)
        Spacer(minLength: 0)
        Text(mission.phase.label)
            .dsFont(.micro).foregroundStyle(Theme.textDim).lineLimit(1)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(Theme.ink.opacity(0.06), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(Theme.hairline, lineWidth: 0.5))
    }

    @ViewBuilder private func captainRow(_ m: CaptainMentions.Match) -> some View {
        Text(m.kind == .captain ? "captain" : "mate")
            .dsFont(.mono)
            .foregroundStyle(Theme.accent)
            .frame(minWidth: 52, alignment: .leading)
        Text("@" + m.handle).dsFont(.body).foregroundStyle(Theme.text).lineLimit(1)
        Spacer(minLength: 0)
        Text(m.kind == .captain ? m.board.name : m.mission?.title ?? "").dsFont(.meta).foregroundStyle(Theme.textFaint).lineLimit(1)
    }

    @ViewBuilder private func boardRow(_ m: BoardMentions.Match) -> some View {
        Text(m.kind == .board ? "board" : "canvas")
            .dsFont(.mono)
            .foregroundStyle(Theme.accent)
            .frame(minWidth: 52, alignment: .leading)
        Text(m.canvas?.title ?? m.board.name).dsFont(.body).foregroundStyle(Theme.text).lineLimit(1)
        Spacer(minLength: 0)
        if m.kind == .canvas {
            Text(m.board.name).dsFont(.meta).foregroundStyle(Theme.textFaint).lineLimit(1)
        }
    }

    @ViewBuilder private func cardRow(_ m: CardMentions.Match) -> some View {
        Text(m.card.linearIssue?.identifier ?? "card")
            .dsFont(.mono)
            .foregroundStyle(Theme.textDim)
            .frame(minWidth: 52, alignment: .leading)
        Text(m.card.title).dsFont(.body).foregroundStyle(Theme.text).lineLimit(1)
        Spacer(minLength: 0)
        if let col = m.column {
            let tint = Theme.accent(for: col)
            Text(col.name)
                .dsFont(.micro).foregroundStyle(tint).lineLimit(1)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: DS.Radius.sm))
                .overlay(RoundedRectangle(cornerRadius: DS.Radius.sm).strokeBorder(tint.opacity(0.30), lineWidth: 0.5))
        }
        if let d = m.detail {
            Text(d).dsFont(.meta).foregroundStyle(Theme.textFaint).lineLimit(1)
        } else if m.card.boardID != board.id, let b = store.board(m.card.boardID) {
            Text(b.name).dsFont(.meta).foregroundStyle(Theme.textFaint).lineLimit(1)
        }
    }

    private func send(steer: Bool = false) {
        guard canSend, !mentionOpen, !slashOpen else { return }
        let text = chat.draft, imgs = chat.draftImages
        chat.draft = ""
        chat.draftImages = []
        onSent()
        // Inbox items the captain hasn't heard about ride along, so it sees them now, not after a quiet minute; so do the
        // decisions still open (and a mission's question cards), so an answer typed here settles them wherever they were asked.
        let boardID = board.id
        let current = store.board(boardID) ?? board
        let note = who == "captain" || who == "mission mate"
            ? InboxActions.composerNote(board: current, threadID: chat.threadID, cards: store.cards(in: boardID))
            : InboxActions.ComposerNote()
        let sentAt = Date.now
        Task {
            // If T3 refuses it, put the words back so nothing typed is lost.
            let ok = await chat.send(text, images: imgs, note: note.text, steer: steer)
            if ok, let id = agentCard?.id {
                await agents.userMessaged(cardID: id, message: MateAttachments.messageText(text, images: imgs))
            }
            if ok {
                store.markInboxDigested(note.firstTold, boardID: boardID, at: sentAt)
                store.markInboxUserSpoke(note.spokeAbout, boardID: boardID, at: sentAt)
            } else if chat.draft.isEmpty, chat.draftImages.isEmpty {
                chat.draft = text
                chat.draftImages = imgs
            }
        }
    }

    private func remove(_ img: ComposerImage) {
        chat.draftImages.removeAll { $0.id == img.id }
        MateAttachments.discard(img)
    }

    private func pickFiles() {
        guard let picked = MateAttachments.pickFiles() else { return }
        chat.draftImages += picked
        focusRequest += 1
    }
}

/// A message waiting in T3's queue for the thread, with what can be done about it: steer it into the running turn
/// (T3's "Send now"), stop the turn and send it now, or take it back.
struct QueuedMessageRow: View {
    var run: T3QueuedRuns.Run
    var chat: MateChat
    var who: String
    var onOpenImage: (TranscriptImage) -> Void

    var body: some View {
        let (text, images) = MateTranscript.extractPathImages(run.text ?? "")
        let busy = chat.pushing.contains(run.runID)
        let active = chat.activeRunID != nil
        VStack(alignment: .trailing, spacing: 3) {
            MessageBubble(text: text.isEmpty && images.isEmpty ? "(message)" : text, isUser: true, images: images,
                          onOpenImage: onOpenImage)
                .opacity(0.8)
                .shimmer(busy)
            HStack(spacing: 10) {
                Label(run.isClawbanEvent ? "Queued from Clawban" : chat.needsInput ? "Queued, waits until you've answered the \(who)"
                      : active ? "Queued, sends when this turn ends" : "Queued", systemImage: "clock")
                    .dsFont(.micro).foregroundStyle(Theme.textFaint)
                if !run.automatic {
                    if active {
                        action("Steer", "arrow.turn.down.right",
                               "Send it into the \(who)'s current turn now, without stopping it (T3's Send now)") {
                            await chat.push(.steer, run)
                        }
                    }
                    action("Send now", "bolt.fill",
                           active ? "Stop the \(who)'s current turn and start this message right away, ahead of the rest of the queue"
                                  : "Start this message now") {
                        await chat.push(.interrupt, run)
                    }
                }
                action("Remove", "xmark.circle", "Take this message back before the \(who) gets to it") {
                    await chat.cancelQueued(run)
                }
            }
            .disabled(busy)
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
    }

    private func action(_ title: String, _ symbol: String, _ help: String, _ run: @escaping () async -> Void) -> some View {
        Button { Task { await run() } } label: { Label(title, systemImage: symbol).dsFont(.micro) }
            .buttonStyle(.plain).foregroundStyle(Theme.textDim)
            .help(help)
    }
}

/// The overall state of the captain's latest run, shown above the composer.
struct RunStateBar: View {
    var state: MateRunState
    var sending: Bool
    var queued = 0
    /// The button shown while the agent waits for the user.
    var answerLabel = "Answer in T3"
    /// The app that button opens, when it leaves Clawban.
    var answerRuntime: AgentRuntimeKind?
    var onAnswer: (() -> Void)?

    var body: some View {
        Group {
            if sending {
                row(Spinner(color: Theme.blue, size: 9), "Sending…", Theme.blue, fillTint: Theme.blue)
            } else {
                switch state {
                case .running:
                    row(Spinner(color: Theme.blue, size: 9), queued > 0 ? "Working… · \(queued) queued" : "Working…", Theme.blue, fillTint: Theme.blue)
                case .waitingForInput:
                    HStack(spacing: 0) {
                        row(PulseDot(color: Theme.amber, size: 6), "Waiting for your answer", Theme.amberText, fillTint: Theme.amber)
                        if let onAnswer {
                            Button(action: onAnswer) {
                                if let answerRuntime { AgentOpenLabel(runtime: answerRuntime, text: answerLabel) } else { Text(answerLabel) }
                            }
                            .buttonStyle(ActionButtonStyle(tier: .primary, tint: Theme.amber))
                            .padding(.trailing, 12).padding(.vertical, 4)
                        }
                    }
                    .background(Theme.amber.opacity(0.06))
                case .failed(let msg):
                    row(Image(systemName: "xmark.octagon.fill").foregroundStyle(Theme.redText), "Run failed" + (msg.map { ": " + $0 } ?? ""), Theme.redText, fillTint: Theme.red)
                case .interrupted:
                    row(Image(systemName: "stop.circle").foregroundStyle(Theme.textDim), "Interrupted", Theme.textDim, fillTint: Theme.ink)
                case .done, .idle:
                    EmptyView()
                }
            }
        }
        .animation(Theme.snappy, value: state)
    }

    private func row(_ icon: some View, _ text: String, _ textColor: Color, fillTint: Color) -> some View {
        HStack(spacing: 6) {
            icon
            Text(text).dsFont(.meta, tabular: true).foregroundStyle(textColor).lineLimit(2)
            Spacer()
        }
        .padding(.horizontal, 12).padding(.vertical, 5)
        .background(fillTint.opacity(0.06))
        .shimmer(state == .running || sending, cornerRadius: 0)
    }
}

// MARK: Thread picker

struct ThreadPicker: View {
    var board: Board
    var onPick: (T3ThreadSummary) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var threads: [T3ThreadSummary] = []
    @State private var selectedID: String?
    @State private var loading = true
    @State private var error: String?

    private var selectedThread: T3ThreadSummary? {
        guard let selectedID else { return nil }
        return threads.first { $0.id == selectedID }
    }

    var body: some View {
        SheetChrome(
            title: "Choose a Captain Thread",
            systemImage: "sailboat",
            subtitle: "Make one of your T3 threads"
                + (board.t3.map { " in \($0.projectTitle)" } ?? "")
                + " this board's captain. Newest first.",
            onCancel: { dismiss() },
            primaryTitle: "Use Thread",
            primaryDisabled: selectedThread == nil,
            onPrimary: {
                guard let thread = selectedThread else { return }
                onPick(thread)
                dismiss()
            }
        ) {
            Group {
                if loading {
                    HStack(spacing: 8) {
                        Spinner()
                        Text("Loading threads…").dsFont(.body).foregroundStyle(Theme.textDim)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let error {
                    VStack(spacing: 10) {
                        Text(error).dsFont(.body).foregroundStyle(Theme.redText).multilineTextAlignment(.center)
                        Button("Retry") { Task { await load() } }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                    }
                    .padding(16)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if threads.isEmpty {
                    Text("No threads in this project yet.").dsFont(.body).foregroundStyle(Theme.textDim)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    ScrollView {
                        VStack(spacing: 4) {
                            ForEach(threads) { t in
                                let isSelected = selectedID == t.id
                                Button {
                                    selectedID = t.id
                                } label: {
                                    HStack(spacing: 8) {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(t.title).dsFont(.body, weight: .medium).foregroundStyle(Theme.text).lineLimit(1)
                                            Text(t.updatedAt.map { $0.formatted(.relative(presentation: .named)) } ?? "")
                                                .dsFont(.mono).foregroundStyle(Theme.textFaint)
                                        }
                                        Spacer(minLength: 6)
                                        MonoBadge(text: t.status.rawValue, tint: t.status.isActive ? Theme.blue : nil)
                                    }
                                    .padding(.horizontal, 10).padding(.vertical, 7)
                                    .background(isSelected ? Theme.selectionFill : Theme.card,
                                                in: RoundedRectangle(cornerRadius: DS.Radius.md))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: DS.Radius.md)
                                            .strokeBorder(isSelected ? Theme.selectionBorder : Theme.hairline, lineWidth: 1)
                                    )
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .simultaneousGesture(TapGesture(count: 2).onEnded {
                                    onPick(t)
                                    dismiss()
                                })
                            }
                        }
                        .padding(12)
                    }
                }
            }
            .frame(height: 320)
        }
        .frame(width: 460)
        .task { await load() }
    }

    private func load() async {
        loading = true
        error = nil
        guard let t3 = board.t3 else {
            error = "Link the board to a T3 Code project first."
            loading = false
            return
        }
        do {
            threads = try await T3Client.threads(projectID: t3.projectID)
            if selectedID == nil { selectedID = threads.first?.id }
        } catch {
            self.error = error.localizedDescription
        }
        loading = false
    }
}

/// Picks an existing live Rex pane to attach as a Rex board's captain.
struct RexMatePicker: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    var onPick: (MateLink) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var panes: [RexImportLogic.PaneCandidate] = []
    @State private var selectedID: String?
    @State private var loading = true
    @State private var error: String?

    private var selectedPane: RexImportLogic.PaneCandidate? {
        guard let selectedID else { return nil }
        return panes.first { $0.id == selectedID && RexImportLogic.existingBoardName(sessionID: $0.sessionID, blockID: $0.blockID, in: store.data) == nil }
    }

    private func confirm(_ p: RexImportLogic.PaneCandidate) {
        let agentID = "cb_\(SecureFileIO.randomHex(byteCount: 16))"
        let link = MateLink(
            threadID: "rex:\(p.blockID)",
            link: nil,
            startedAt: .now,
            runtime: .rex,
            rex: RexAgentRef(
                agentID: agentID,
                sessionID: p.sessionID,
                windowID: p.windowID,
                blockID: p.blockID,
                cli: p.inferredCLI,
                model: nil,
                worktreeKind: .none
            )
        )
        onPick(link)
        dismiss()
    }

    var body: some View {
        SheetChrome(
            title: "Choose a Rex Captain Pane",
            systemImage: "sailboat",
            subtitle: "Attach one of your live Rex panes"
                + (board.rex.map { " in \($0.repoTitle)" } ?? "")
                + " as this board's captain.",
            onCancel: { dismiss() },
            primaryTitle: "Attach Pane",
            primaryDisabled: selectedPane == nil,
            onPrimary: {
                guard let pane = selectedPane else { return }
                confirm(pane)
            }
        ) {
            Group {
                if loading {
                    HStack(spacing: 8) {
                        Spinner()
                        Text("Inspecting Rex panes…").dsFont(.body).foregroundStyle(Theme.textDim)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let error {
                    VStack(spacing: 10) {
                        Text(error).dsFont(.body).foregroundStyle(Theme.redText).multilineTextAlignment(.center)
                        Button("Retry") { Task { await load() } }
                            .buttonStyle(ActionButtonStyle(tier: .secondary))
                    }
                    .padding(16)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if panes.isEmpty {
                    Text("No active Rex panes found. Start a session in Rex.app first.")
                        .dsFont(.body).foregroundStyle(Theme.textDim)
                        .multilineTextAlignment(.center)
                        .padding(16)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    ScrollView {
                        VStack(spacing: 4) {
                            ForEach(panes) { p in
                                let boundBoard = RexImportLogic.existingBoardName(sessionID: p.sessionID, blockID: p.blockID, in: store.data)
                                let isSelected = selectedID == p.id && boundBoard == nil
                                Button {
                                    selectedID = p.id
                                } label: {
                                    HStack(spacing: 8) {
                                        RexLogo(size: 14)
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(p.displayTitle).dsFont(.body, weight: .medium).foregroundStyle(Theme.text).lineLimit(1)
                                            Text("\(p.sessionLabel) · \(p.inferredCLI.displayName)")
                                                .dsFont(.meta).foregroundStyle(Theme.textDim)
                                        }
                                        Spacer(minLength: 6)
                                        if let boundBoard {
                                            Chip(text: "In use · \(boundBoard)", tint: Theme.textDim)
                                        } else {
                                            MonoBadge(text: p.blockID)
                                        }
                                    }
                                    .padding(.horizontal, 10).padding(.vertical, 7)
                                    .background(isSelected ? Theme.selectionFill : Theme.card,
                                                in: RoundedRectangle(cornerRadius: DS.Radius.md))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: DS.Radius.md)
                                            .strokeBorder(isSelected ? Theme.selectionBorder : Theme.hairline, lineWidth: 1)
                                    )
                                    .opacity(boundBoard == nil ? 1 : 0.55)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .disabled(boundBoard != nil)
                                .simultaneousGesture(TapGesture(count: 2).onEnded {
                                    guard boundBoard == nil else { return }
                                    confirm(p)
                                })
                            }
                        }
                        .padding(12)
                    }
                }
            }
            .frame(height: 320)
        }
        .frame(width: 480)
        .task { await load() }
    }

    private func load() async {
        loading = true
        error = nil
        let client = agents.rexRuntime?.rexClient ?? RexClient()
        do {
            panes = try await RexImportLogic.discoverPanes(client: client)
            if selectedID == nil {
                selectedID = panes.first(where: {
                    RexImportLogic.existingBoardName(sessionID: $0.sessionID, blockID: $0.blockID, in: store.data) == nil
                })?.id
            }
        } catch {
            self.error = error.localizedDescription
        }
        loading = false
    }
}


/// A 1-line transcript pill for a canvas update when the canvas is already live beside the chat (Mission Workbench).
struct CompactCanvasPill: View {
    var board: Board
    var canvasID: String
    var openCanvas: () -> Void

    var body: some View {
        let canvas = board.boardCanvases.first { $0.id == canvasID }
        if canvas == nil {
            DeletedCanvasNote()
        } else {
            pill(canvas)
        }
    }

    private func pill(_ canvas: MateCanvas?) -> some View {
        Button(action: openCanvas) {
            HStack(spacing: 6) {
                Image(systemName: "rectangle.on.rectangle.angled").dsFont(.micro).foregroundStyle(Theme.indigo)
                Text("Updated blueprint: \(canvas?.title ?? "Canvas")")
                    .dsFont(.meta).foregroundStyle(Theme.textDim).lineLimit(1)
                if let v = canvas?.version {
                    Text("v\(v)").dsFont(.mono)
                        .foregroundStyle(Theme.textFaint)
                }
                Spacer(minLength: 4)
                Text("View").dsFont(.meta, weight: .semibold).foregroundStyle(Theme.accent)
            }
            .padding(.horizontal, 9).padding(.vertical, 5)
            .background(RoundedRectangle(cornerRadius: DS.Radius.md).fill(Theme.card))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// Where a canvas was drawn in the chat, once it has been deleted (mates tidy old ones away).
struct DeletedCanvasNote: View {
    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "rectangle.on.rectangle.slash").dsFont(.micro).foregroundStyle(Theme.textFaint)
            Text("Canvas deleted since").dsFont(.meta).foregroundStyle(Theme.textFaint).lineLimit(1)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 9).padding(.vertical, 5)
        .background(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairline, lineWidth: 1))
        .help("A mate tidied this canvas away; the board's current canvases are in the Canvas tab.")
    }
}

/// A canvas drawn in the chat, under the tool call that published it. It is the live page, not a snapshot.
struct InlineCanvasCard: View {
    var board: Board
    var canvasID: String
    var openCanvas: () -> Void
    /// A part of the canvas was ⌘-clicked.
    var onPick: ((CanvasPicker.Pick, MateCanvas) -> Void)?
    @State private var tall = false

    var body: some View {
        if let canvas = board.boardCanvases.first(where: { $0.id == canvasID }) {
            card(title: canvas.title)
        } else {
            // Tidied away since: don't let the surface fall back to showing some other canvas here.
            DeletedCanvasNote()
        }
    }

    private func card(title: String) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                Image(systemName: "rectangle.on.rectangle.angled").dsFont(.micro).foregroundStyle(Theme.indigo)
                Text(title).dsFont(.meta, weight: .semibold).foregroundStyle(Theme.text).lineLimit(1)
                Spacer()
                Button { withAnimation(Theme.snappy) { tall.toggle() } } label: {
                    Image(systemName: tall ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
                }
                .buttonStyle(ActionButtonStyle(tier: .icon))
                .help(tall ? "Shrink" : "Taller")
                Button("Open", action: openCanvas)
                    .buttonStyle(ActionButtonStyle(tier: .secondary))
                    .help("Open in the Canvas tab")
            }
            .padding(.horizontal, 10).padding(.vertical, 6)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            MateCanvasSurface(board: board, preferredID: canvasID, showsPicker: false, onPick: onPick)
                .frame(height: tall ? 640 : 340)
        }
        .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
    }
}
