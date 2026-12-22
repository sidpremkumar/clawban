import AppKit
import Foundation
import Observation
import os
import UserNotifications

/// Starts T3 Code threads for cards and keeps their status current by polling `t3 thread show`.
@MainActor
@Observable
final class AgentMonitor {
    private(set) var t3Reachable: Bool?
    /// Whether Clawban can talk to Rex; stays nil while Rex is disabled and no Rex boards/cards exist.
    private(set) var rexReachable: Bool?
    /// Whether Clawban can change threads (settle, rename, answer). Apart from `t3Reachable`, which only says the CLI
    /// can read them. nil until first checked.
    private(set) var t3Control: T3Server.Connection?
    private(set) var lastError: String?
    private(set) var startingCardIDs: Set<UUID> = []

    @ObservationIgnored let runtimes: RuntimeRegistry
    @ObservationIgnored private let store: AppStore
    @ObservationIgnored private var inFlightRefresh: [UUID: (token: UUID, task: Task<Void, Never>)] = [:]
    @ObservationIgnored private var refreshGeneration: [UUID: UInt64] = [:]
    @ObservationIgnored private var loop: Task<Void, Never>?
    @ObservationIgnored private var controlLoop: Task<Void, Never>?
    @ObservationIgnored private var lastSlowPoll: [UUID: Date] = [:]
    @ObservationIgnored private var mateState = MateNotifications()
    /// Serialized, coalescing off-main writer for `CoordinatorOutbox` snapshots.
    /// Keeps `@MainActor` free of synchronous disk I/O while preserving latest-write ordering and atomic `0600` writes.
    private final class OutboxPersistence: @unchecked Sendable {
        typealias Writer = @Sendable (CoordinatorOutbox.Snapshot, URL) throws -> Void

        private let queue = DispatchQueue(label: "com.sidpremkumar.clawban.outbox", qos: .utility)
        private let lock = NSLock()
        private var latest: (snapshot: CoordinatorOutbox.Snapshot, url: URL, writer: Writer)?
        private var workerActive = false
        private var drainWaiters: [CheckedContinuation<Void, Never>] = []

        func enqueue(_ snapshot: CoordinatorOutbox.Snapshot, to url: URL, writer: Writer? = nil) {
            let saveFn: Writer = writer ?? { try CoordinatorOutbox.save($0, to: $1) }
            let shouldStart: Bool = lock.withLock {
                latest = (snapshot, url, saveFn)
                if workerActive { return false }
                workerActive = true
                return true
            }
            guard shouldStart else { return }
            queue.async { [self] in
                self.drainLoop()
            }
        }

        func flush() async {
            await withCheckedContinuation { continuation in
                let resumeNow: Bool = lock.withLock {
                    if !workerActive && latest == nil {
                        return true
                    }
                    drainWaiters.append(continuation)
                    return false
                }
                if resumeNow { continuation.resume() }
            }
        }

        func flushSync() {
            queue.sync {
                self.drainLoop()
            }
        }

        private func drainLoop() {
            while true {
                let step: (work: (snapshot: CoordinatorOutbox.Snapshot, url: URL, writer: Writer)?,
                           waiters: [CheckedContinuation<Void, Never>]) = lock.withLock {
                    if let next = latest {
                        latest = nil
                        return (next, [])
                    }
                    workerActive = false
                    let waiters = drainWaiters
                    drainWaiters.removeAll()
                    return (nil, waiters)
                }
                if let work = step.work {
                    do {
                        try work.writer(work.snapshot, work.url)
                    } catch {
                        AgentMonitor.log.error("Couldn't save the coordinator outbox: \(error.localizedDescription, privacy: .public)")
                    }
                } else {
                    for waiter in step.waiters { waiter.resume() }
                    return
                }
            }
        }
    }

    /// Lines waiting to go to coordinator threads, batched per thread; failed sends wait here to be tried again.
    @ObservationIgnored private var mateOutbox = CoordinatorOutbox() { didSet { saveOutbox() } }
    /// Where the outbox is saved after each change, so a waiting batch or a dead letter survives a quit or an
    /// update. nil (tests, the demo) saves nothing. Set by `loadOutbox(from:)`.
    @ObservationIgnored private(set) var outboxURL: URL?
    /// What `outboxURL` holds (or is queued to hold), so a change that alters nothing on disk writes nothing.
    @ObservationIgnored private var savedOutbox = CoordinatorOutbox.Snapshot()
    @ObservationIgnored private let outboxPersistence = OutboxPersistence()
    /// Optional test hook overriding the off-main outbox file writer (defaults to `CoordinatorOutbox.save`).
    @ObservationIgnored var outboxWriter: (@Sendable (CoordinatorOutbox.Snapshot, URL) throws -> Void)?
    @ObservationIgnored private var mateFlush: Task<Void, Never>?
    /// Wakes up when the earliest failed batch may be sent again.
    @ObservationIgnored private var mateRetry: Task<Void, Never>?
    /// Whether outbox batches for T3 threads may be sent now. nil: yes, unless T3 is known to be down
    /// (`t3Reachable == false`). Not `canMessageThreads()`: that asks whether T3 is installed on this Mac, which
    /// says nothing about a thread that already exists. Replaced by `-demo-obligations` and in tests.
    @ObservationIgnored var outboxT3Gate: (() -> Bool)?
    /// Batches that failed `CoordinatorOutbox.maxAttempts` sends, for the obligations pill and the debug report.
    /// A copy of `mateOutbox.deadLetters` that views can watch.
    private(set) var coordinatorDeadLetters: [CoordinatorOutbox.Batch] = []
    /// Each board's captain's latest run as the inbox digest loop last read it, for `CoordinatorObligations`.
    @ObservationIgnored private(set) var mateRuns: [UUID: InboxActions.LatestRun] = [:]
    /// Each board's open obligations, as `refreshObligations` last worked them out; boards that are owed nothing
    /// have no entry. The obligations pill watches this, so its view body reads no database and no outbox.
    private(set) var obligationsByBoard: [UUID: [CoordinatorObligations.Obligation]] = [:]
    /// Compaction-aware context pressure by coordinator/agent thread ID, measured off MainActor by `contextTracker`.
    private(set) var contextHealthByThread: [String: ContextHealth] = [:]
    @ObservationIgnored let contextTracker = ContextPressureTracker()
    @ObservationIgnored private var lastContextCheck: Date?
    nonisolated static let contextCheckInterval: TimeInterval = 15
    /// Optional override for context-pressure batch reads (used in tests to avoid touching the local T3 SQLite DB).
    @ObservationIgnored var contextPressureReader: (@Sendable ([ContextPressureRequest]) async -> [String: ContextHealth])?
    /// PR events sent to captains and minions since launch, for the debug report (`MateDebug`).
    @ObservationIgnored private(set) var prEvents = PREventLog()
    /// PRs that were already on cards when the app launched: their first fetch only records a baseline, so a PR that
    /// was green (or red) before Clawban started isn't announced again after every launch.
    @ObservationIgnored private var startupPRs: Set<String> = []
    /// PRs that turned ready, and when. Announced once they have stayed ready for `readySettle` and their card's
    /// agent has stopped: right after a push GitHub briefly reports only the first checks (all green) before the
    /// rest register, and an agent that is still working may push more.
    @ObservationIgnored private var readySince: [String: Date] = [:]
    @ObservationIgnored private var readyAnnounced = ReadyAnnouncements()
    /// When each PR's GitHub details last changed, for watched PRs' settle time (`PRWatches.isDue`).
    @ObservationIgnored private var prChangedAt: [String: Date] = [:]
    /// Watched-PR sends in flight, and when one last failed, by "thread|url".
    @ObservationIgnored private var watchSending: Set<String> = []
    @ObservationIgnored private var watchFailedAt: [String: Date] = [:]
    /// Thread id → the id of the latest message the user typed into it, as last seen (`reportUserMessages`).
    @ObservationIgnored private var seenUserMessage: [String: String] = [:]
    /// When a thread's agent last had its question answered: that answer is told as `.answered`, not again as a message.
    @ObservationIgnored private var answeredAt: [String: Date] = [:]
    /// Agent thread → the coordinator thread that messaged it and is waiting on its answer, when that agent's events
    /// go to another thread (`noteAsked`). Told once, when the run that follows ends.
    @ObservationIgnored private(set) var awaitingReply: [String: (asker: String, at: Date)] = [:]
    /// How long an asker waits on an agent's answer before the wait is forgotten.
    static let replyWait: TimeInterval = 12 * 3600
    /// Mission build notes being sent right now, so a slow send isn't repeated by the next poll.
    @ObservationIgnored private var missionNotesSending: Set<String> = []
    /// The latest message the user typed into each thread themselves; replaced in tests.
    @ObservationIgnored var userMessages: @Sendable (_ threadIDs: [String]) -> [String: T3UserMessages.Message] = {
        T3UserMessages.latest(threadIDs: $0)
    }
    @ObservationIgnored var readySettle: TimeInterval = 120
    @ObservationIgnored var mateBatchDelay: Duration = .seconds(5)
    /// Sends a message to a T3 thread; replaced in tests.
    @ObservationIgnored var sendToThread: @Sendable (_ threadID: String, _ message: String) async throws -> Void = {
        try await T3Client.send(threadID: $0, message: $1)
    }
    /// Sends an automated message to a Rex coordinator (captain, minion or mission mate); replaced in tests. nil uses
    /// the Rex runtime, which fails closed while the pane is busy.
    @ObservationIgnored var sendToRexCoordinator: ((_ link: MateLink, _ message: String) async throws -> Void)?
    /// How long a finished mission's mate keeps its thread before Clawban settles it, so it has had its done message
    /// and the time to tell the user.
    @ObservationIgnored var missionMateSettleDelay: TimeInterval = 600
    /// Starts a T3 thread; replaced in tests.
    @ObservationIgnored var startThread: @Sendable (_ request: StartRequest) async throws -> (id: String, link: String?) = { r in
        try await T3Client.startThread(projectID: r.projectID, title: r.title, prompt: r.prompt,
                                       baseBranch: r.baseBranch, branch: r.branch, model: r.model,
                                       modelOptions: r.modelOptions)
    }
    /// Reads a thread's state; replaced in tests.
    @ObservationIgnored var showThread: @Sendable (_ threadID: String) async throws -> T3ThreadSnapshot = {
        try await T3ThreadReader.shared.read(threadID: $0)
    }
    /// Requests the thread is blocked on that T3's count misses; replaced in tests.
    @ObservationIgnored var waitingRequests: @Sendable (_ threadID: String) -> T3WaitingRequests.Waiting? = {
        T3WaitingRequests.waiting(threadID: $0)
    }
    /// What the thread still waits on after its run ended (a PR watch, a background task); replaced in tests.
    @ObservationIgnored var backgroundWork: @Sendable (_ threadID: String) -> String? = {
        T3BackgroundWork.label(threadID: $0)
    }
    /// When each recently finished thread's run ended and when the user last opened it; replaced in tests.
    @ObservationIgnored var visits: @Sendable () -> [String: T3Visits.Visit] = { T3Visits.recent() }
    /// The user's latest message in a thread (their answer to a question); replaced in tests.
    @ObservationIgnored var lastUserReply: @Sendable (_ threadID: String) async -> String? = {
        (try? await T3Client.conversation(threadID: $0, messages: 4))?.messages.last { $0.isUser }?.text
    }
    /// Why the thread's latest run failed (T3's error turn item); replaced in tests.
    @ObservationIgnored var failureDetail: @Sendable (_ threadID: String) -> T3Failures.Failure? = {
        T3Failures.latest(threadID: $0)
    }
    /// Threads the user unsettled in T3; replaced in tests.
    @ObservationIgnored private var unsettledThreadsOverridden = false
    @ObservationIgnored var unsettledThreads: @Sendable () -> Set<String> = { T3Unsettled.threadIDs() } {
        didSet { unsettledThreadsOverridden = true }
    }
    /// Shows a macOS notification; replaced in tests.
    @ObservationIgnored var postNotification: @MainActor (_ title: String, _ body: String, _ id: String, _ cardID: UUID, _ t3Link: String?) -> Void = {
        AgentMonitor.deliverNotification(title: $0, body: $1, id: $2, link: .card($3), urgent: false, t3Link: $4)
    }
    /// Shows a macOS notification that a paused mission waits on the user's Continue; replaced in tests.
    @ObservationIgnored var missionNotifier: @MainActor (_ title: String, _ body: String, _ id: String, _ link: DeepLink) -> Void = {
        AgentMonitor.deliverNotification(title: $0, body: $1, id: $2, link: $3, urgent: false)
    }
    /// Shows a macOS notification for a Rex card needing input, attaching `rexSession`/`rexBlock` to `userInfo`.
    @ObservationIgnored var postRexNotification: @MainActor (_ title: String, _ body: String, _ id: String, _ cardID: UUID, _ rexSession: String, _ rexBlock: String) -> Void = {
        AgentMonitor.deliverNotification(title: $0, body: $1, id: $2, link: .card($3), urgent: false,
                                         rexSession: $4, rexBlock: $5)
    }
    /// Cached GitHub origin slugs per repo root (15-min TTL so 30s Rex PR discovery doesn't respawn `git`).
    @ObservationIgnored private var originSlugCache: [String: (slug: GitHubPRDiscovery.RepoSlug?, at: Date)] = [:]
    nonisolated static let originSlugTTL: TimeInterval = 15 * 60
    /// Last GitHub PR discovery run per repo root (30 s per-repo throttle for Rex boards).
    @ObservationIgnored private var lastRexPRDiscovery: [String: Date] = [:]
    nonisolated static let rexPRDiscoveryInterval: TimeInterval = 30
    /// Renames a thread or asks T3 to generate its title (over T3's WebSocket); replaced in tests.
    @ObservationIgnored var retitleThread: @Sendable (_ threadID: String, _ update: TitleUpdate) async throws -> Void = { id, update in
        switch update {
        case .set(let title): try await T3Server.setTitle(title, threadID: id)
        case .regenerate: try await T3Server.regenerateTitle(threadID: id)
        }
    }
    /// A thread's current title in T3, read from its database; replaced in tests.
    @ObservationIgnored private var threadTitleOverridden = false
    @ObservationIgnored var threadTitle: @Sendable (_ threadID: String) -> String? = { T3ThreadState.snapshot(threadID: $0)?.title } {
        didSet { threadTitleOverridden = true }
    }
    /// Whether Clawban can rename threads (it has a T3 token); replaced in tests.
    @ObservationIgnored var canRetitle: () -> Bool = { T3Server.hasToken }
    @ObservationIgnored var now: () -> Date = { .now }
    @ObservationIgnored private var lastRetitleAttempt: [UUID: Date] = [:]
    @ObservationIgnored private var lastMateTitleCheck: Date?
    @ObservationIgnored private var mateTitleAttempts: [String: Date] = [:]
    nonisolated static let mateTitleCheckInterval: TimeInterval = 60
    /// Whether Clawban can message T3 threads now; replaced in tests.
    @ObservationIgnored var canMessageThreads: () -> Bool = { T3Client.isInstalled && !ClawbanApp.isDemo }
    @ObservationIgnored private var lastInstructionCheck: Date?
    @ObservationIgnored private var instructionAttempts: [String: Date] = [:]
    nonisolated static let instructionCheckInterval: TimeInterval = 60
    /// After a failed send, a thread's instruction update is retried no sooner than this.
    nonisolated static let instructionRetry: TimeInterval = 5 * 60
    /// A captain thread's latest run, for the inbox digest's lull; replaced in tests.
    @ObservationIgnored var latestRun: @Sendable (_ threadID: String) -> InboxActions.LatestRun? = {
        InboxActions.latestRun(threadID: $0)
    }
    @ObservationIgnored private var lastDigestCheck: Date?
    /// When each board's captain last got (or was sent and failed to get) an inbox digest.
    @ObservationIgnored private var digestAttempts: [UUID: Date] = [:]
    /// Whether the user has the board's captain chat in front of them: Clawban active, the board selected, its panel
    /// on the board chat. Replaced in tests.
    @ObservationIgnored var captainChatInView: ((UUID) -> Bool)?
    /// Since when each board's captain chat has been in view, as seen by the digest checks.
    @ObservationIgnored private var captainInViewSince: [UUID: Date] = [:]
    nonisolated static let digestCheckInterval: TimeInterval = 15
    /// A rename T3 undoes (it regenerates titles) isn't fought over more often than this.
    nonisolated static let mateTitleRetry: TimeInterval = 10 * 60
    nonisolated private static let log = Logger(subsystem: "Clawban", category: "AgentMonitor")

    struct StartRequest: Equatable, Sendable {
        var projectID: String
        var title: String?
        var prompt: String
        var baseBranch: String?
        var branch: String?
        /// nil is automatic: T3's project default, else the model last used there.
        var model: T3ModelChoice? = nil
        /// Optional model options (such as reasoning/thinking level) passed as `--option id=value`.
        var modelOptions: [T3ModelOptionSelection] = []
    }

    enum TitleUpdate: Equatable, Sendable {
        case set(String)
        case regenerate
    }
    /// gh details (title, checks, review) for every PR the board's agents opened.
    let prs: PullRequestCache
    /// Adds GitHub labels (the card's own, else the board's) to new agent PRs.
    let labeler: PRLabeler
    /// The "Labels" submenu of a PR's right-click menu.
    let labelEditor: PRLabelEditor

    init(store: AppStore, runtimes: RuntimeRegistry = RuntimeRegistry()) {
        self.store = store
        self.runtimes = runtimes
        let prs = PullRequestCache()
        self.prs = prs
        labeler = PRLabeler(store: store, prs: prs)
        labelEditor = PRLabelEditor(prs: prs)
        if ClawbanApp.isDemo { prs.seed(DemoData.pullRequestDetails) }
        prs.onDetailsChanged = { [weak self] old, new in self?.prDetailsBatchChanged([(old, new)]) }
        prs.onDetailsBatchChanged = { [weak self] changes in self?.prDetailsBatchChanged(changes) }
        store.onHandsOffEnabled = { [weak self] cardID in
            self?.suppressAutomationForHandsOff(cardID: cardID) ?? 0
        }
    }

    /// Suppresses any card-bound queued messages/nudges in the coordinator outbox when hands-off is turned ON.
    @discardableResult
    func suppressAutomationForHandsOff(cardID: UUID) -> Int {
        loggedBlockedSettleCards.remove(cardID)
        let dropped = mateOutbox.drop(cardID: cardID)
        if !dropped.droppedPREvents.isEmpty {
            prEvents.set(dropped.droppedPREvents, .dropped)
        }
        return dropped.removedLines
    }

    @discardableResult
    func bumpRefreshGeneration(for cardID: UUID) -> UInt64 {
        let next = (refreshGeneration[cardID] ?? 0) &+ 1
        refreshGeneration[cardID] = next
        return next
    }

    func currentRefreshGeneration(for cardID: UUID) -> UInt64 {
        refreshGeneration[cardID] ?? 0
    }

    /// Apply a Rex `child_exited` event immediately, bumping `refreshGeneration` and making `.completed`/`.failed` sticky.
    func applyRexTerminalEvent(cardID: UUID, blockID: String, exitCode: Int32, failure: String? = nil) {
        guard let card = store.card(cardID), var agent = card.agent,
              agent.effectiveRuntime == .rex, !agent.isSettled,
              agent.rex?.blockID == nil || agent.rex?.blockID == blockID else { return }
        bumpRefreshGeneration(for: cardID)
        let old = agent
        if exitCode == 0 {
            agent.status = .completed
            agent.pendingRequestCount = 0
            agent.waitingRequest = nil
            agent.waitingKind = nil
            agent.backgroundWork = nil
            agent.failure = nil
            agent.failedAt = nil
            if old.status != .completed { agent.lastFinishedAt = now() }
        } else {
            agent.status = .failed
            agent.pendingRequestCount = 0
            agent.waitingRequest = nil
            agent.waitingKind = nil
            agent.backgroundWork = nil
            agent.failure = failure ?? "Rex agent exited with status \(exitCode)."
            agent.failedAt = now()
        }
        store.setAgent(agent, for: cardID)
        transitions(card: card, old: old, new: agent)
        notifyChanges(card: store.card(cardID) ?? card, agent: agent, newFailure: exitCode != 0 && old.status != .failed)
    }

    /// Apply a Rex `block-close` event: terminal states stay sticky across post-exit auto-close;
    /// only non-terminal live states (`isActive` or `.waiting`) transition to `.missing` while preserving `CardAgent`.
    func applyRexBlockClosed(cardID: UUID, blockID: String) {
        guard var agent = store.card(cardID)?.agent,
              agent.effectiveRuntime == .rex, !agent.isSettled,
              agent.rex?.blockID == nil || agent.rex?.blockID == blockID else { return }
        bumpRefreshGeneration(for: cardID)
        guard agent.status.isActive || agent.status == .waiting else { return }
        agent.status = .missing
        agent.pendingRequestCount = 0
        agent.waitingRequest = nil
        agent.waitingKind = nil
        agent.backgroundWork = nil
        store.setAgent(agent, for: cardID)
    }

    func start() {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { [weak self] granted, error in
            guard !granted else { return }
            let reason = error?.localizedDescription ?? "denied or not yet decided"
            AgentMonitor.log.notice("Notifications not allowed: \(reason, privacy: .public)")
            // Say so where it's seen: without permission every alert is silently dropped.
            Task { @MainActor in
                self?.lastError = "macOS notifications are off for Clawban. Turn them on in System Settings → Notifications → Clawban."
            }
        }
        startupPRs = Set(store.cardsWithAgents.flatMap { $0.agent?.pullRequests.map(\.url) ?? [] })
        syncRexEventStreamState()
        loop?.cancel()
        loop = Task { [weak self] in
            while !Task.isCancelled {
                await self?.pollOnce()
                try? await Task.sleep(for: .seconds(5))
            }
        }
        controlLoop?.cancel()
        controlLoop = Task { [weak self] in
            var last = Date.distantPast
            while !Task.isCancelled {
                guard let self else { return }
                // Right away when the token came or went (a form can connect by itself), else once a minute.
                let tokenChanged = self.canSettle() == (self.t3Control == .notConnected)
                if tokenChanged || Date.now.timeIntervalSince(last) >= 60 {
                    last = .now
                    await self.refreshT3Control()
                }
                try? await Task.sleep(for: .seconds(5))
            }
        }
        prs.start(urls: { [store] in
                      // Open PRs first, so after a launch the ones on screen fill in before old merged ones.
                      var openURLs: [String] = []
                      var closedURLs: [String] = []
                      for card in store.storage.cards where !card.pendingArchive {
                          guard let prs = card.agent?.pullRequests, !prs.isEmpty else { continue }
                          for r in prs {
                              if r.state != "merged" && r.state != "closed" {
                                  openURLs.append(r.url)
                              } else {
                                  closedURLs.append(r.url)
                              }
                          }
                      }
                      for b in store.storage.boards where !b.isCompleted {
                          for w in b.prWatches { openURLs.append(w.url) }
                      }
                      openURLs.append(contentsOf: closedURLs)
                      return openURLs
                  },
                  working: { [store] in
                      var active = Set<String>()
                      for card in store.storage.cards where !card.pendingArchive {
                          guard let a = card.agent, a.status.isActive else { continue }
                          for r in a.pullRequests { active.insert(r.url) }
                      }
                      return active
                  })
    }

    // MARK: T3 connection

    /// Asks T3 whether Clawban's token works, and gets a new one; replaced in tests.
    @ObservationIgnored var checkT3Control: @Sendable () async -> T3Server.Connection = { await T3Server.checkConnection() }
    @ObservationIgnored var issueT3Token: @Sendable () async throws -> Void = { try await T3Server.connect() }

    func refreshT3Control() async {
        if ClawbanApp.isDemo {
            // `-demo -demo-t3-disconnected` shows the setup state.
            if t3Control == nil {
                t3Control = ProcessInfo.processInfo.arguments.contains("-demo-t3-disconnected") ? .notConnected : .connected
            }
            return
        }
        let connection = await checkT3Control()
        if connection != t3Control { t3Control = connection }
    }

    /// Gives Clawban its T3 session (a new one replaces a rejected one). Returns an error message, or nil on success.
    @discardableResult
    func connectT3() async -> String? {
        if ClawbanApp.isDemo { t3Control = .connected; return nil }
        do { try await issueT3Token() } catch { return error.localizedDescription }
        await refreshT3Control()
        // What failed for want of a connection is no longer worth a banner.
        if t3Control == .connected { lastError = nil }
        return nil
    }

    /// The user asked for something that changes a thread: connect first if Clawban never was.
    private func connectIfNeeded() async -> String? {
        canSettle() ? nil : await connectT3()
    }

    // MARK: Starting work

    static func branchName(for card: Card) -> String {
        let slug = card.title.lowercased()
            .replacingOccurrences(of: "[^a-z0-9]+", with: "-", options: .regularExpression)
            .trimmingCharacters(in: CharacterSet(charactersIn: "-"))
            .prefix(40)
        // Linear links a branch to its issue when the branch name contains the identifier.
        if let id = card.linearIssue?.identifier { return "clawban/\(id.lowercased())-\(slug)" }
        return "clawban/\(slug)-\(card.id.uuidString.prefix(4).lowercased())"
    }

    /// The branch to try on the nth attempt: `branch` itself, then `branch-2`, `branch-3`…
    nonisolated static func branchName(_ branch: String, attempt: Int) -> String {
        guard attempt > 1 else { return branch }
        // The title is cut at 40 characters, which can leave a trailing dash.
        return branch.trimmingCharacters(in: CharacterSet(charactersIn: "-")) + "-\(attempt)"
    }

    /// T3 refused to start a thread because this branch is taken, e.g.
    /// `Branch "clawban/x" already exists in project "web-app". No thread was created. …`
    nonisolated static func isBranchTaken(_ error: Error, branch: String) -> Bool {
        error.localizedDescription.localizedCaseInsensitiveContains("branch \"\(branch)\" already exists")
    }

    nonisolated static let maxBranchAttempts = 20

    /// Starts the thread. A card only starts an agent when it has no thread to go on with, so a branch left by an
    /// earlier one (e.g. its thread was deleted in T3) is kept as it is and the new thread gets the next free name.
    private func startThreadOnFreeBranch(_ request: StartRequest) async throws -> (id: String, link: String?) {
        guard let branch = request.branch else { return try await startThread(request) }
        var request = request
        var attempt = 1
        while true {
            let name = Self.branchName(branch, attempt: attempt)
            request.branch = name
            do {
                return try await startThread(request)
            } catch where attempt < Self.maxBranchAttempts && Self.isBranchTaken(error, branch: name) {
                Self.log.info("Branch \(name, privacy: .public) is taken; trying the next name")
                attempt += 1
            }
        }
    }

    static func prompt(for card: Card, board: Board, extra: String) -> String {
        // Gate `/` slash-command passthrough strictly on `card.allowSlashPassthrough == true`
        // (set only by local QuickTaskSheet creation and cleared on any MCP `notes` edit).
        let notes = card.notes.trimmingCharacters(in: .whitespacesAndNewlines)
        if card.allowSlashPassthrough == true, notes.hasPrefix("/") {
            let more = extra.trimmingCharacters(in: .whitespacesAndNewlines)
            return more.isEmpty ? notes : notes + "\n\n" + more
        }
        let isRex = card.effectiveRuntime == .rex || board.effectiveRuntime == .rex
        if isRex {
            let nonce = PromptFraming.randomNonce()
            var p = PromptFraming.instruction(nonce: nonce) + "\n\n"
            p += "# " + PromptFraming.wrap(card.title, nonce: nonce) + "\n\n"
            if let l = card.linearIssue { p += "Linear issue: \(l.identifier) (\(l.url))\n\n" }
            if !card.notes.isEmpty { p += PromptFraming.wrap(card.notes, nonce: nonce) + "\n\n" }
            if !extra.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { p += extra + "\n\n" }
            // A mission stage's proof is read from its PR (`PRProof`), so its agent must write it there.
            if card.missionID != nil { p += CardBrief.proofInPR + "\n\n" }
            return p + BoardCanvasPrompt.section(board) + promptFooter(identifier: card.linearIssue?.identifier)
        }
        var p = "# \(card.title)\n\n"
        if let l = card.linearIssue { p += "Linear issue: \(l.identifier) (\(l.url))\n\n" }
        if !card.notes.isEmpty { p += card.notes + "\n\n" }
        if !extra.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { p += extra + "\n\n" }
        // A mission stage's proof is read from its PR (`PRProof`), so its agent must write it there.
        if card.missionID != nil { p += CardBrief.proofInPR + "\n\n" }
        return p + BoardCanvasPrompt.section(board) + promptFooter(identifier: card.linearIssue?.identifier)
    }

    /// How many of the ticket's latest comments `ticketPrompt` includes.
    static let ticketPromptComments = 8

    /// An agent prompt built from a freshly fetched Linear ticket: its title, link, description, latest comments,
    /// then any extra instructions and the standard footer.
    static func ticketPrompt(_ issue: LinearIssueDetail, extra: String, board: Board? = nil) -> String {
        let isRex = board?.effectiveRuntime == .rex
        if isRex {
            let nonce = PromptFraming.randomNonce()
            var p = PromptFraming.instruction(nonce: nonce) + "\n\n"
            p += "# \(issue.identifier) " + PromptFraming.wrap(issue.title, nonce: nonce) + "\n\n\(issue.url)\n\n"
            let description = (issue.description ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if !description.isEmpty { p += PromptFraming.wrap(description, nonce: nonce) + "\n\n" }
            let comments = (issue.comments?.nodes ?? [])
                .filter { !$0.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
                .sorted { $0.createdAt < $1.createdAt }
                .suffix(ticketPromptComments)
            if !comments.isEmpty {
                p += "## Comments\n\n"
                for c in comments {
                    let date = LinearDates.parse(c.createdAt) != nil ? String(c.createdAt.prefix(10)) : nil
                    let byline = [c.user?.name, date].compactMap { $0 }.joined(separator: ", ")
                    p += (byline.isEmpty ? "" : "**\(byline)**:\n")
                        + PromptFraming.wrap(c.body.trimmingCharacters(in: .whitespacesAndNewlines), nonce: nonce) + "\n\n"
                }
            }
            if !extra.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { p += extra + "\n\n" }
            return p + BoardCanvasPrompt.section(board) + promptFooter(identifier: issue.identifier)
        }
        var p = "# \(issue.identifier) \(issue.title)\n\n\(issue.url)\n\n"
        let description = (issue.description ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if !description.isEmpty { p += description + "\n\n" }
        let comments = (issue.comments?.nodes ?? [])
            .filter { !$0.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
            .sorted { $0.createdAt < $1.createdAt }
            .suffix(ticketPromptComments)
        if !comments.isEmpty {
            p += "## Comments\n\n"
            for c in comments {
                // createdAt is ISO 8601; its first ten characters are the (UTC) day.
                let date = LinearDates.parse(c.createdAt) != nil ? String(c.createdAt.prefix(10)) : nil
                let byline = [c.user?.name, date].compactMap { $0 }.joined(separator: ", ")
                p += (byline.isEmpty ? "" : "**\(byline)**:\n") + c.body.trimmingCharacters(in: .whitespacesAndNewlines) + "\n\n"
            }
        }
        if !extra.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { p += extra + "\n\n" }
        return p + BoardCanvasPrompt.section(board) + promptFooter(identifier: issue.identifier)
    }

    /// The instructions every agent prompt ends with.
    static func promptFooter(identifier: String?) -> String {
        """
        ---
        You are working in your own git worktree on a fresh branch. Make the change, run the relevant \
        checks, commit, push the branch and open a pull request\
        \(identifier.map { " whose title or description mentions \($0)" } ?? ""). \
        If something is ambiguous, ask before guessing.
        """
    }

    /// The card's new title when it follows its thread and T3 renamed the thread, else nil. A card the user
    /// renamed (its title no longer matches the thread's last title) stops following.
    nonisolated static func followedTitle(cardTitle: String, lastThreadTitle: String?, threadTitle: String?) -> String? {
        // Compare unmarked titles: adding the `[🦞 board]` mark is neither a rename by T3 nor by the user.
        let lastThreadTitle = lastThreadTitle.map(ThreadTitle.stripped)
        guard let new = threadTitle.map(ThreadTitle.stripped), !new.isEmpty,
              new != lastThreadTitle, new != cardTitle else { return nil }
        guard lastThreadTitle == nil || cardTitle == lastThreadTitle else { return nil }
        return new
    }

    /// Why a new agent can't start on the card now, or nil: its agent is still running, waiting or needs input,
    /// a start is already in flight, or a mission stage gate (prerequisites, replanning, `Missions.maxParallelStages` counting
    /// `startingCardIDs`, isolated worktree for parallel siblings, write-scope overlap/serialization) refuses it.
    func startRefusal(cardID: UUID, useWorktree: Bool? = nil, allowReplacingLiveAgent: Bool = false) -> String? {
        let card = store.card(cardID)
        let board = card.flatMap { store.board($0.boardID) }
        let isRex = (card?.effectiveRuntime ?? board?.effectiveRuntime) == .rex
        let target = isRex ? "Rex" : "T3"
        if startingCardIDs.contains(cardID) { return "This card's agent is already starting; open it in \(target) once it's up." }
        if !allowReplacingLiveAgent && card?.agent?.isLive == true { return "This card's agent is already running; open it in \(target)." }
        if let card, let board {
            let stageMission = card.missionID.flatMap { mid in board.allMissions.first(where: { $0.id == mid }) }
                ?? board.allMissions.first(where: { m in m.stages.contains(where: { $0.cardID == card.id }) })
            if let stageMission,
               let refusal = Missions.startGateRefusal(
                   for: card.id,
                   in: stageMission,
                   cards: store.cards(in: board.id),
                   board: board,
                   startingCardIDs: startingCardIDs,
                   useWorktree: useWorktree,
                   details: { [prs] in prs.details($0) }
               ) {
                return refusal
            }
        }
        return nil
    }

    /// Starts the card's agent. `promptOverride` replaces the prompt built from the card (e.g. a fetched ticket).
    /// The thread is titled `[🦞 board] …`: a card's own title, or for a New T3 Session (a card that follows its
    /// thread) T3's generated title once it arrives (see `retitleIfDue`), else the prompt's first line.
    /// `model` replaces the one from Board Settings or Settings, for this start only.
    /// Whether a new agent gets its own worktree: the start's choice, else the board's; never for a folder that isn't
    /// a git repo (T3 refuses those, so the agent works in the folder itself).
    nonisolated static func usesWorktree(requested: Bool?, link: T3Link, isRepo: (String) -> Bool) -> Bool {
        (requested ?? link.usesWorktrees) && isRepo(link.workspaceRoot)
    }

    /// Replaced in tests.
    @ObservationIgnored var isGitRepo: @Sendable (String) -> Bool = { Git.isRepo($0) }

    /// Refused (returns why) while the card's agent is live or already starting; nil once started or on other errors
    /// (see `lastError`).
    @discardableResult
    func startAgent(cardID: UUID, extraInstructions: String = "", useWorktree: Bool? = nil,
                    promptOverride: String? = nil, model: T3ModelChoice? = nil,
                    modelOptions: [T3ModelOptionSelection] = [],
                    rexCLI: RexCLIProvider? = nil, rexModel: String? = nil,
                    allowReplacingLiveAgent: Bool = false) async -> String? {
        if let refusal = startRefusal(cardID: cardID, useWorktree: useWorktree, allowReplacingLiveAgent: allowReplacingLiveAgent) {
            lastError = refusal
            return refusal
        }
        guard let card = store.card(cardID), let board = store.board(card.boardID) else { return nil }
        let stageMission = card.missionID.flatMap { mid in board.allMissions.first(where: { $0.id == mid }) }
            ?? board.allMissions.first(where: { m in m.stages.contains(where: { $0.cardID == card.id }) })
        let targetRuntime = card.effectiveRuntime ?? board.effectiveRuntime
        if targetRuntime == .rex, let rexWorkspace = AppStore.effectiveRex(card, board) {
            guard let runtime = runtimes.runtime(for: .rex) else {
                let message = "Rex runtime is not enabled."
                lastError = message
                return message
            }
            startingCardIDs.insert(cardID)
            defer { startingCardIDs.remove(cardID) }
            bumpRefreshGeneration(for: cardID)
            let wantWorktree = useWorktree ?? rexWorkspace.usesWorktrees
            let isRepo: Bool
            if wantWorktree {
                let isGitRepo = isGitRepo
                let repoPath = rexWorkspace.repoPath
                isRepo = await Task.detached { isGitRepo(repoPath) }.value
            } else {
                isRepo = false
            }
            let worktree = wantWorktree && isRepo
            if !worktree, let stageMission,
               let refusal = Missions.startGateRefusal(
                   for: cardID, in: stageMission, cards: store.cards(in: board.id), board: board,
                   startingCardIDs: startingCardIDs, useWorktree: false, details: { [prs] in prs.details($0) }
               ) {
                lastError = refusal
                return refusal
            }
            let req = AgentStartRequest(
                cardID: cardID,
                boardID: board.id,
                boardName: board.name,
                title: card.title,
                prompt: promptOverride ?? Self.prompt(for: card, board: board, extra: extraInstructions),
                baseBranch: worktree ? (board.missionBaseBranch(forCard: card) ?? rexWorkspace.baseBranch) : nil,
                branch: worktree ? Self.branchName(for: card) : nil,
                useWorktree: worktree,
                rexWorkspace: rexWorkspace,
                rexCLI: rexCLI ?? rexWorkspace.models?.agent?.cli,
                rexModel: rexModel ?? rexWorkspace.models?.agent?.model,
                allowSlashPassthrough: card.allowSlashPassthrough == true
            )
            let previousRex = card.agent?.effectiveRuntime == .rex ? card.agent?.rex : nil
            let previousPRs = card.agent?.pullRequests ?? []
            do {
                let result = try await runtime.start(req)
                if let previousRex, let rexRT = runtime as? RexRuntime {
                    rexRT.tokenStore.revokeToken(agentID: previousRex.agentID)
                    CLIModelCatalog.deletePromptFile(agentID: previousRex.agentID, promptsDirectory: rexRT.promptsDirectory)
                    rexRT.telemetry.deleteStateFiles(agentID: previousRex.agentID)
                    rexRT.telemetry.clearRecordedExit(for: previousRex.blockID)
                }
                var agent = CardAgent(threadID: result.threadID, link: result.link, status: .starting,
                                      branch: result.branch, worktreePath: result.worktreePath,
                                      pullRequests: previousPRs, runtime: .rex, rex: result.rex)
                agent.startedAt = now()
                store.setAgent(agent, for: cardID)
                mateState.setBaseline(cardID: cardID, agent: agent)
                lastError = nil
                if rexWorkspace.autoMoveCards { advance(cardID, to: .inProgress, why: "its agent started") }
                await refresh(cardID: cardID)
            } catch {
                lastError = error.localizedDescription
            }
            return nil
        }

        guard let t3 = AppStore.effectiveT3(card, board) else { return nil }
        startingCardIDs.insert(cardID)
        defer { startingCardIDs.remove(cardID) }
        bumpRefreshGeneration(for: cardID)
        let follows = card.titleFollowsThread == true
        let generate = follows && canRetitle()
        let base = follows ? card.title : (card.linearIssue.map { "\($0.identifier) " } ?? "") + card.title
        // git runs off the main thread (it's a process; a slow or hung one would freeze the app).
        let isGitRepo = isGitRepo
        let isRepo = await Task.detached { isGitRepo(t3.workspaceRoot) }.value
        let worktree = Self.usesWorktree(requested: useWorktree, link: t3, isRepo: { _ in isRepo })
        if !worktree, let stageMission,
           let refusal = Missions.startGateRefusal(
               for: cardID, in: stageMission, cards: store.cards(in: board.id), board: board,
               startingCardIDs: startingCardIDs, useWorktree: false, details: { [prs] in prs.details($0) }
           ) {
            lastError = refusal
            return refusal
        }
        let request = StartRequest(
            projectID: t3.projectID, title: generate ? nil : ThreadTitle.prefixed(base, board: board.name),
            prompt: promptOverride ?? Self.prompt(for: card, board: board, extra: extraInstructions),
            baseBranch: worktree ? (board.missionBaseBranch(forCard: card) ?? t3.baseBranch) : nil,
            branch: worktree ? Self.branchName(for: card) : nil,
            model: model ?? T3Client.configuredModel(for: .agent, board: board),
            modelOptions: modelOptions)
        do {
            let result = try await startThreadOnFreeBranch(request)
            var agent = CardAgent(threadID: result.id, link: result.link, status: .starting)
            agent.startedAt = now()
            agent.titlePrefixed = generate ? false : true
            agent.launchedByClawban = true
            store.setAgent(agent, for: cardID)
            mateState.setBaseline(cardID: cardID, agent: agent)
            lastError = nil
            if t3.autoMoveCards { advance(cardID, to: .inProgress, why: "its agent started") }
            // The first look records the first-line title; only then ask T3 for a generated one.
            await refresh(cardID: cardID)
            if generate {
                do {
                    try await retitleThread(result.id, .regenerate)
                } catch {
                    Self.log.error("Couldn't ask T3 to title thread \(result.id, privacy: .public): \(error.localizedDescription, privacy: .public)")
                }
            }
        } catch {
            lastError = error.localizedDescription
        }
        return nil
    }

    func send(cardID: UUID, message: String) async {
        guard let initialAgent = store.card(cardID)?.agent else { return }
        bumpRefreshGeneration(for: cardID)
        if initialAgent.effectiveRuntime == .rex {
            guard let runtime = runtimes.runtime(for: .rex) else {
                lastError = "Rex runtime is not enabled."
                return
            }
            do {
                try await runtime.send(to: initialAgent, message: message, automated: false)
                lastError = nil
                await userMessaged(cardID: cardID, message: message)
            } catch {
                lastError = error.localizedDescription
            }
            return
        }
        let threadID = initialAgent.threadID
        do {
            try await T3Client.send(threadID: threadID, message: message)
            lastError = nil
            await userMessaged(cardID: cardID, message: message)
        } catch {
            lastError = error.localizedDescription
        }
    }

    /// The user sent the card's agent a message from Clawban: the card shows it at work again, and the captain hears about
    /// it (T3 records what Clawban sends as an agent's, so `T3UserMessages` doesn't report it).
    func userMessaged(cardID: UUID, message: String) async {
        guard let agent = store.card(cardID)?.agent else { return }
        bumpRefreshGeneration(for: cardID)
        CardLoopGuard.reset(cardID: cardID, in: store, reason: "Human replied in Clawban", at: now())
        if agent.effectiveRuntime == .rex {
            var updated = store.card(cardID)?.agent ?? agent
            updated.status = .running
            updated.pendingRequestCount = 0
            updated.waitingRequest = nil
            updated.waitingKind = nil
            updated.turnDismissed = nil
            updated.updatedAt = now()
            store.setAgent(updated, for: cardID)
        }
        if let card = store.card(cardID) { tellUserMessaged(card, message, via: "Clawban") }
        if agent.effectiveRuntime == .t3 { await refresh(cardID: cardID) }
    }

    /// The user wrote to `card`'s agent themselves: the card's minion (or captain) hears it, with the Inbox items about
    /// the card that are still open so it can clear one the message answers. A hands-off card (or a board whose captain
    /// isn't told about cards) still tells the board's minion when it has items about the card, and nothing else.
    func tellUserMessaged(_ card: Card, _ text: String, via: String) {
        guard let agent = card.agent else { return }
        let board = store.board(card.boardID)
        if let mate = MateNotifications.mateThread(for: card, board: board, agent: agent) {
            let event = MateEvent.userMessaged(text, via: via)
            queueForMate(mate, MateNotifications.line(for: card, text: MateNotifications.describe(event, runtime: agent.effectiveRuntime)
                                                      + answeredElsewhereHint(for: card)), cardID: card.id)
        } else if let board, !board.isCompleted, let owner = board.eventsThreadID, !board.isCoordinator(agent.threadID),
                  !board.openAsks(aboutCard: card.id).isEmpty {
            let words = "the user wrote to the agent directly (in \(via)) — \"\(MateNotifications.oneLine(text, limit: 600))\". "
                + "This card isn't yours to steer; this is only about your Inbox items"
            queueForMate(owner, MateNotifications.line(for: card, text: words + answeredElsewhereHint(for: card)))
        }
    }

    /// The user answered the agent's question: told with the Inbox items about the card still open.
    private func answeredLine(_ card: Card, reply: String?) -> String {
        let runtime = card.agent?.effectiveRuntime ?? .t3
        return MateNotifications.line(for: card, text: MateNotifications.describe(.answered(reply), runtime: runtime)
                                      + answeredElsewhereHint(for: card))
    }

    /// `InboxActions.answeredElsewhereHint` for the open decisions and actions about `card`, which are marked as
    /// possibly answered (their notification waits). Empty when there are none.
    func answeredElsewhereHint(for card: Card) -> String {
        guard let board = store.board(card.boardID) else { return "" }
        let asks = board.openAsks(aboutCard: card.id)
        guard !asks.isEmpty else { return "" }
        store.markInboxUserSpoke(Set(asks.map(\.id)), boardID: board.id, at: now())
        return InboxActions.answeredElsewhereHint(asks)
    }

    /// Settles or unsettles the card's T3 thread; replaced in tests.
    @ObservationIgnored var settleThread: @Sendable (_ threadID: String, _ settled: Bool) async throws -> Void = {
        try await T3Server.setSettled($1, threadID: $0)
    }

    /// Restarts a T3 thread's agent session; replaced in tests.
    @ObservationIgnored var restartThread: @Sendable (_ threadID: String) async throws -> Int = {
        try await T3Server.restartSession(threadID: $0)
    }

    static let restartedBuildKey = "mcpSessionsRestartedForBuild.v2"
    static let lastRestartKey = "mcpSessionLastRestartAt"
    static let autoRestartsKey = "mcpSessionAutoRestarts"

    /// Where the per-thread restart bookkeeping is kept; replaced in tests.
    @ObservationIgnored var restartDefaults: UserDefaults = .standard

    /// This build's number (`CFBundleVersion`); replaced in tests.
    @ObservationIgnored var currentBuild: String = Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "?"

    private func lastRestartAt(_ threadID: String) -> Date? {
        let all = restartDefaults.dictionary(forKey: Self.lastRestartKey) as? [String: Double] ?? [:]
        return all[threadID].map { Date(timeIntervalSince1970: $0) }
    }

    private func noteRestart(_ threadID: String) {
        var all = restartDefaults.dictionary(forKey: Self.lastRestartKey) as? [String: Double] ?? [:]
        all[threadID] = now().timeIntervalSince1970
        restartDefaults.set(all, forKey: Self.lastRestartKey)
    }

    /// Ends the agent sessions of the board's T3 captain and minion once per build (per thread), so their next message
    /// starts a fresh session. Running sessions keep the MCP tool list they loaded at startup, so after an update
    /// that adds or changes tools they would still see the old ones. Done only for the board the user opens, never
    /// for all boards at launch. Returns how many threads were restarted.
    @discardableResult
    func restartStaleSessions(of board: Board) async -> Int {
        guard canSettle() else { return 0 }
        let build = currentBuild
        var done = restartDefaults.dictionary(forKey: Self.restartedBuildKey) as? [String: String] ?? [:]
        var restarted = 0
        for link in [board.mate, board.minion].compactMap({ $0 }) where link.effectiveRuntime == .t3 {
            let thread = link.threadID
            guard done[thread] != build else { continue }
            do {
                if try await restartThread(thread) > 0 { restarted += 1 }
                done[thread] = build
                noteRestart(thread)
            } catch {
                AgentMonitor.log.notice("Couldn't restart session for \(thread, privacy: .public): \(error.localizedDescription, privacy: .public)")
            }
        }
        restartDefaults.set(done, forKey: Self.restartedBuildKey)
        return restarted
    }

    // MARK: Lost Clawban connection

    @ObservationIgnored private var lastConnectionCheck: Date?
    @ObservationIgnored private var connectionCheckRunning = false
    nonisolated static let connectionCheckInterval: TimeInterval = 60
    /// An agent whose Clawban tools failed to load is restarted at most once per this, and `autoRestartsPerDay` a day.
    nonisolated static let autoRestartCooldown: TimeInterval = 10 * 60
    nonisolated static let autoRestartsPerDay = 3

    /// The thread's latest transcript items (read-only from T3's database); replaced in tests.
    @ObservationIgnored var recentTranscript: @Sendable (_ threadID: String) async -> [TranscriptItem] = { id in
        let reader = T3TurnItemReader(threadID: id, limit: 40)
        guard let batch = try? await reader.read() else { return [] }
        return batch.items
    }

    /// An agent whose chat shows Clawban's MCP server failed to start (so its `clawban_*` tools are gone for the life
    /// of that process) gets its session detached and one message, so a fresh process with a working bridge starts
    /// right away. Checked at most every minute, for every open board's T3 captain, minion and mission mates; at most
    /// once per `autoRestartCooldown` and `autoRestartsPerDay` per thread; failures older than the thread's last
    /// restart are ignored.
    func recoverLostConnections() async {
        let t = now()
        if let last = lastConnectionCheck, t.timeIntervalSince(last) < Self.connectionCheckInterval { return }
        guard !connectionCheckRunning, canMessageThreads(), t3Reachable != false else { return }
        lastConnectionCheck = t
        connectionCheckRunning = true
        defer { connectionCheckRunning = false }
        var threads: [String] = []
        for board in store.boards where !board.isCompleted {
            let missionMates = board.allMissions.filter(\.isOpen).compactMap(\.mate).filter { !$0.isSettled }
            for link in [board.mate, board.minion].compactMap({ $0 }) + missionMates where link.effectiveRuntime == .t3 {
                if !threads.contains(link.threadID) { threads.append(link.threadID) }
            }
        }
        for thread in threads {
            var times = (restartDefaults.dictionary(forKey: Self.autoRestartsKey) as? [String: [Double]] ?? [:])[thread] ?? []
            times = times.filter { t.timeIntervalSince1970 - $0 < 24 * 3600 }
            if let last = times.max(), t.timeIntervalSince1970 - last < Self.autoRestartCooldown { continue }
            if times.count >= Self.autoRestartsPerDay { continue }
            let items = await recentTranscript(thread)
            if items.contains(where: \.streaming) { continue }   // mid-turn: don't cut it off
            guard ClawbanConnection.lostIn(items, since: lastRestartAt(thread)) else { continue }
            do {
                let n = try await restartThread(thread)
                AgentMonitor.log.notice("Clawban MCP server failed in \(thread, privacy: .public); restarted its session (\(n) detached)")
            } catch {
                AgentMonitor.log.notice("Couldn't restart session for \(thread, privacy: .public): \(error.localizedDescription, privacy: .public)")
                continue
            }
            noteRestart(thread)
            times.append(t.timeIntervalSince1970)
            var all = restartDefaults.dictionary(forKey: Self.autoRestartsKey) as? [String: [Double]] ?? [:]
            all[thread] = times
            restartDefaults.set(all, forKey: Self.autoRestartsKey)
            do {
                try await sendToThread(thread, ClawbanConnection.restartMessage)
            } catch {
                AgentMonitor.log.error("Couldn't message \(thread, privacy: .public) after restarting it: \(error.localizedDescription, privacy: .public)")
            }
        }
    }

    /// Cards Clawban is unsettling right now: `setSettled` moves them, so the poll doesn't.
    @ObservationIgnored private var unsettlingCardIDs: Set<UUID> = []

    /// Settle (file away as done) or unsettle the card's T3 thread. Returns an error message, or nil on success.
    /// Unsettling a settled thread moves the card back to In Progress (like an unsettle in T3); `why` is the move's
    /// reason. When the user asks, Clawban connects to T3 first if it isn't; for an agent (`byUser` false) it doesn't.
    /// Active Rex runtime when enabled, nil when Rex is disabled (`D1`).
    var rexRuntime: RexRuntime? {
        runtimes.runtime(for: .rex) as? RexRuntime
    }

    /// Read-only (`--autostart=false`) Rex reachability probe for `IntegrationsFooter` so Rex status resolves
    /// even when there are 0 active Rex cards. Strict D1 no-op when Rex is disabled.
    func refreshRexReachability() async {
        guard !ClawbanApp.isDemo, !ClawbanApp.isTesting, let rexRT = rexRuntime else {
            if !RuntimeRegistry.rexEnabled() { rexReachable = nil }
            return
        }
        do {
            _ = try await rexRT.rexClient.listSessions()
            if rexReachable == false { lastError = nil }
            rexReachable = true
        } catch {
            rexReachable = false
        }
    }

    @discardableResult
    func setSettled(_ settled: Bool, cardID: UUID, why: String = "you unsettled its thread", byUser: Bool = true,
                    removeWorktree: Bool = false, keepForks: Bool = false) async -> String? {
        guard let old = store.card(cardID)?.agent else { return "This card has no agent thread." }
        bumpRefreshGeneration(for: cardID)
        if old.effectiveRuntime == .rex {
            if !settled {
                let message = "Rex panes cannot be unsettled; start or re-attach a pane instead."
                lastError = message
                return message
            }
            guard let runtime = runtimes.runtime(for: .rex) else {
                let message = "Rex runtime is not enabled."
                lastError = message
                return message
            }
            let threadID = old.threadID
            let approveCloveSteps: Bool = {
                guard let card = store.card(cardID), let board = store.board(card.boardID) else { return false }
                return AppStore.effectiveRex(card, board)?.approvesCloveSteps ?? false
            }()
            do {
                if let rexRT = runtime as? RexRuntime {
                    let policy: WorktreeManager.SafetyPolicy = byUser ? .localOnly : .strict
                    let knownPRs = old.pullRequests.compactMap { prs.details($0.url) }
                    try await rexRT.settle(agent: old, settled: true, removeWorktree: removeWorktree,
                                           keepForks: keepForks, approveCloveSteps: approveCloveSteps,
                                           policy: policy, knownPRDetails: knownPRs)
                } else {
                    try await runtime.settle(agent: old, settled: true, removeWorktree: removeWorktree)
                }
                bumpRefreshGeneration(for: cardID)
                if var agent = store.card(cardID)?.agent, agent.threadID == threadID {
                    agent.settled = true
                    store.setAgent(agent, for: cardID)
                }
                lastError = nil
                return nil
            } catch {
                lastError = error.localizedDescription
                return error.localizedDescription
            }
        }
        if byUser, let error = await connectIfNeeded() {
            lastError = error
            return error
        }
        let threadID = old.threadID
        if !settled { unsettlingCardIDs.insert(cardID) }
        defer { if !settled { unsettlingCardIDs.remove(cardID) } }
        do {
            try await settleThread(threadID, settled)
            bumpRefreshGeneration(for: cardID)
            // Finished cards are polled rarely (merged-PR cards never), so record it here.
            if var agent = store.card(cardID)?.agent, agent.threadID == threadID {
                agent.settled = settled ? true : nil
                store.setAgent(agent, for: cardID)
                if !settled, old.isSettled, let card = store.card(cardID), store.t3(for: card)?.autoMoveCards == true {
                    reopen(cardID, why: why)
                }
            }
            lastError = nil
            return nil
        } catch {
            lastError = error.localizedDescription
            return error.localizedDescription
        }
    }

    // MARK: Complete board

    /// Complete Board: marks the board completed (so its captain and minion hear nothing more), then settles its
    /// captain, minion and the finished card threads `BoardCompletion.plan` picks. Returns an error message when a
    /// thread couldn't be settled; the board stays completed either way.
    @discardableResult
    func completeBoard(_ boardID: UUID) async -> String? {
        guard let board = store.board(boardID) else { return "No such board." }
        let plan = BoardCompletion.plan(board: board, cards: store.cards(in: boardID))
        store.setCompleted(true, boardID: boardID)
        for thread in plan.coordinatorThreads + plan.missionMateThreads {
            prEvents.set(mateOutbox.drop(threadID: thread), .dropped)
        }
        syncDeadLetters()
        // The open missions' own mates are settled with the board's captain (finished missions' mates settle on their own).
        let t3Coordinators = [board.mate, board.minion].compactMap { $0 }.filter { $0.effectiveRuntime == .t3 }.map(\.threadID)
            + plan.missionMateThreads
        let hasT3Cards = plan.cardIDs.contains { store.card($0)?.agent?.effectiveRuntime == .t3 }
        if (!t3Coordinators.isEmpty || hasT3Cards), let error = await connectIfNeeded() {
            return finish([error], verb: "settle", count: plan.settleCount)
        }
        var failures: [String] = []
        for thread in t3Coordinators {
            do { try await settleThread(thread, true) } catch { failures.append(error.localizedDescription) }
        }
        for cardID in plan.cardIDs {
            if let error = await setSettled(true, cardID: cardID, byUser: false) { failures.append(error) }
        }
        return finish(failures, verb: "settle")
    }

    /// Reopen Board: clears the completed mark and unsettles the captain, the minion and the captains of missions still
    /// open. Card threads, and finished missions' mates, stay as they are.
    @discardableResult
    func reopenBoard(_ boardID: UUID) async -> String? {
        guard let board = store.board(boardID) else { return "No such board." }
        store.setCompleted(false, boardID: boardID)
        let t3Coordinators = [board.mate, board.minion].compactMap { $0 }.filter { $0.effectiveRuntime == .t3 }.map(\.threadID)
            + BoardCompletion.missionMateThreads(of: board)
        if !t3Coordinators.isEmpty, let error = await connectIfNeeded() {
            return finish([error], verb: "unsettle", count: t3Coordinators.count)
        }
        var failures: [String] = []
        for thread in t3Coordinators {
            do { try await settleThread(thread, false) } catch { failures.append(error.localizedDescription) }
        }
        return finish(failures, verb: "unsettle")
    }

    private func finish(_ failures: [String], verb: String, count: Int? = nil) -> String? {
        guard let first = failures.first else { return nil }
        let message = "Couldn't \(verb) \(count ?? failures.count) thread(s): \(first)"
        lastError = message
        return message
    }

    // MARK: Settle on Done

    /// Whether Clawban can settle threads (it has a T3 token); replaced in tests.
    @ObservationIgnored var canSettle: () -> Bool = { T3Server.hasToken }
    /// Failed automatic settles this session, per card: how many and when the last one ran.
    @ObservationIgnored private var autoSettleAttempts: [UUID: (count: Int, last: Date)] = [:]
    /// Deduplicates `moves.log` entries for hands-off auto-settle / PR-watch suppression across polls.
    @ObservationIgnored private var loggedBlockedSettleCards: Set<UUID> = []
    @ObservationIgnored private var loggedBlockedWatchKeys: Set<String> = []
    nonisolated static let autoSettleRetryInterval: TimeInterval = 180
    nonisolated static let autoSettleMaxAttempts = 3

    /// Settle the T3 thread of every card sitting in a Done column, once per stay there, however it got there
    /// (auto-move, drag, menu, MCP, Linear pull), including cards already in Done when this first runs. Skips
    /// hands-off cards, captain threads, agents still working (settled once they stop), boards with the setting off,
    /// and runs while T3 isn't connected. Leaving Done never unsettles; it only re-arms the card for its next time in Done.
    /// Failures retry every few minutes and stop after a few attempts until the next launch.
    func settleDoneCards() async {
        let boards = store.storage.boards
        var mates = Set<String>()
        for b in boards {
            if let t = b.mate?.threadID { mates.insert(t) }
            if let t = b.minion?.threadID { mates.insert(t) }
        }
        var connected: Bool?
        var clearHandledIDs: [UUID] = []
        var markHandledIDs: [UUID] = []
        let agentCards = store.cardsWithAgents
        for card in agentCards {
            guard let agent = card.agent, let bi = store.boardIndex(for: card.boardID) else { continue }
            let board = boards[bi]
            let inDone = store.doneColumnIDs(for: board.id).contains(card.columnID)
            guard inDone else {
                autoSettleAttempts[card.id] = nil
                loggedBlockedSettleCards.remove(card.id)
                if agent.doneSettleHandled == true { clearHandledIDs.append(card.id) }
                continue
            }
            guard agent.doneSettleHandled != true, !mates.contains(agent.threadID),
                  board.settlesThreadsOnDone else { continue }
            guard CardAutomationGate.allows(.autoSettle, on: card) else {
                if loggedBlockedSettleCards.insert(card.id).inserted {
                    CardAutomationGate.logSuppressed(.autoSettle, card: card, boardName: board.name)
                }
                continue
            }
            loggedBlockedSettleCards.remove(card.id)
            if agent.isSettled {
                markHandledIDs.append(card.id)
                continue
            }
            // Nothing left on the agent: not running, no background work, not waiting on the user.
            guard !agent.isWorking, !agent.needsInput, agent.status != .missing else { continue }
            if agent.effectiveRuntime == .rex {
                // Never silently auto-settle multi-pane Rex windows (REQ-10).
                if (agent.rex?.paneCount ?? 1) > 1 { continue }
                guard let runtime = runtimes.runtime(for: .rex) else { continue }
                if let a = autoSettleAttempts[card.id],
                   a.count >= Self.autoSettleMaxAttempts || now().timeIntervalSince(a.last) < Self.autoSettleRetryInterval { continue }
                // Re-check live hands-off state right before executing settle + optional worktree removal.
                guard CardAutomationGate.allows(.autoSettle, cardID: card.id, in: store) else { continue }
                let attempt = (autoSettleAttempts[card.id]?.count ?? 0) + 1
                autoSettleAttempts[card.id] = (attempt, now())
                do {
                    let effectiveRex = AppStore.effectiveRex(card, board)
                    let removeWorktree = effectiveRex?.autoRemovesCleanWorktree == true
                    let approveCloveSteps = effectiveRex?.approvesCloveSteps ?? false
                    if let rexRT = runtime as? RexRuntime {
                        let knownPRs = agent.pullRequests.compactMap { prs.details($0.url) }
                        try await rexRT.settle(agent: agent, settled: true, removeWorktree: removeWorktree,
                                               keepForks: false, approveCloveSteps: approveCloveSteps,
                                               policy: .strict, knownPRDetails: knownPRs)
                    } else {
                        try await runtime.settle(agent: agent, settled: true, removeWorktree: removeWorktree)
                    }
                    autoSettleAttempts[card.id] = nil
                    bumpRefreshGeneration(for: card.id)
                    guard var latest = store.card(card.id)?.agent, latest.threadID == agent.threadID else { continue }
                    latest.settled = true
                    latest.doneSettleHandled = true
                    store.setAgent(latest, for: card.id)
                } catch {
                    let last = attempt >= Self.autoSettleMaxAttempts ? "; giving up until next launch" : ""
                    Self.log.error("Couldn't settle Rex pane \(agent.threadID, privacy: .public) (attempt \(attempt)\(last, privacy: .public)): \(error.localizedDescription, privacy: .public)")
                }
                continue
            }
            if connected == nil { connected = canSettle() }
            guard connected == true else { continue }
            if let a = autoSettleAttempts[card.id],
               a.count >= Self.autoSettleMaxAttempts || now().timeIntervalSince(a.last) < Self.autoSettleRetryInterval { continue }
            guard CardAutomationGate.allows(.autoSettle, cardID: card.id, in: store) else { continue }
            let attempt = (autoSettleAttempts[card.id]?.count ?? 0) + 1
            autoSettleAttempts[card.id] = (attempt, now())
            do {
                try await settleThread(agent.threadID, true)
                autoSettleAttempts[card.id] = nil
                guard var latest = store.card(card.id)?.agent, latest.threadID == agent.threadID else { continue }
                latest.settled = true
                latest.doneSettleHandled = true
                store.setAgent(latest, for: card.id)
            } catch {
                let last = attempt >= Self.autoSettleMaxAttempts ? "; giving up until next launch" : ""
                Self.log.error("Couldn't settle thread \(agent.threadID, privacy: .public) (attempt \(attempt)\(last, privacy: .public)): \(error.localizedDescription, privacy: .public)")
            }
        }
        if !clearHandledIDs.isEmpty || !markHandledIDs.isEmpty {
            store.batch {
                for id in clearHandledIDs {
                    if var a = store.card(id)?.agent, a.doneSettleHandled == true {
                        a.doneSettleHandled = nil
                        store.setAgent(a, for: id)
                    }
                }
                for id in markHandledIDs {
                    if var a = store.card(id)?.agent, a.isSettled, a.doneSettleHandled != true {
                        a.doneSettleHandled = true
                        store.setAgent(a, for: id)
                    }
                }
            }
        }
    }

    /// Point the card at another of its T3 threads ("Switch Thread…"). The old one is kept in the card's past
    /// threads. What the new thread already did isn't told again: it becomes the notification baseline.
    func switchThread(cardID: UUID, to thread: T3ThreadSummary) async {
        guard let card = store.card(cardID), card.agent.map({ T3Import.key($0.threadID) }) != T3Import.key(thread.id)
        else { return }
        bumpRefreshGeneration(for: cardID)
        let agent = ThreadSwitch.agent(switchingTo: thread, from: card.agent)
        store.setAgent(agent, for: cardID)
        mateState.setBaseline(cardID: cardID, agent: agent)
        lastRefreshAt[cardID] = nil
        await refresh(cardID: cardID)
    }

    func detach(cardID: UUID) {
        bumpRefreshGeneration(for: cardID)
        if let agent = store.card(cardID)?.agent, agent.effectiveRuntime == .rex,
           let rexRT = runtimes.runtime(for: .rex) as? RexRuntime {
            rexRT.detachCleanup(agent: agent)
        }
        store.setAgent(nil, for: cardID)
        mateState.forget(cardID: cardID)
    }

    // MARK: Polling

    func shouldPoll(_ agent: CardAgent, cardID: UUID, unsettled: Set<String>) -> Bool {
        if agent.effectiveRuntime == .rex && agent.isSettled { return false }
        if agent.status.isActive || agent.needsInput || agent.isBackgroundWorking || agent.hasFailed
            || agent.status == .unknown { return true }
        if agent.status == .missing { return false }
        // Merged cards: a settled thread only when T3 shows it unsettled; otherwise now and then, in case the
        // thread ran again and opened another PR.
        if agent.allPRsDone {
            if agent.isSettled { return agent.effectiveRuntime == .t3 && unsettled.contains(agent.threadID) }
            return Self.recheckMerged(lastRefresh: lastRefreshAt[cardID], finishedAt: agent.lastFinishedAt, now: now())
        }
        // Finished threads: check now and then for a PR being opened or merged, or a follow-up run.
        let last = lastSlowPoll[cardID] ?? .distantPast
        guard Date.now.timeIntervalSince(last) > 60 else { return false }
        lastSlowPoll[cardID] = .now
        return true
    }

    @ObservationIgnored private var runSignaturesOverridden = false
    @ObservationIgnored var runSignatures: @Sendable () -> [String: String] = { T3RunSignatures.latest() } {
        didSet { runSignaturesOverridden = true }
    }
    @ObservationIgnored var isAppActive: () -> Bool = { NSApplication.shared.isActive }
    @ObservationIgnored private var lastSignature: [String: String] = [:]
    nonisolated static let liveRefreshInterval: TimeInterval = 5
    nonisolated static let backgroundRefreshInterval: TimeInterval = 20

    /// When the last refresh of each card started. In memory: after a launch every merged card is checked once.
    @ObservationIgnored private var lastRefreshAt: [UUID: Date] = [:]
    /// The backstop for merged cards whose thread ran again without T3 telling us when it finished.
    nonisolated static let mergedRecheckInterval: TimeInterval = 10 * 60

    /// Re-check a merged, unsettled card: once after launch, when its thread finished a run since the last check,
    /// or every `mergedRecheckInterval`.
    nonisolated static func recheckMerged(lastRefresh: Date?, finishedAt: Date?, now: Date) -> Bool {
        guard let lastRefresh else { return true }
        if let finishedAt, finishedAt > lastRefresh { return true }
        return now.timeIntervalSince(lastRefresh) >= mergedRecheckInterval
    }

    /// Lazily starts or stops the Tier 2 `rex events` stream as `rexEnabled` toggles at runtime,
    /// ensuring zero background spawns when Rex is off (D1) and immediate activation without restart when enabled.
    func syncRexEventStreamState() {
        guard !ClawbanApp.isTesting, !ClawbanApp.isDemo else { return }
        if let rexRT = runtimes.runtime(for: .rex) as? RexRuntime {
            if !rexRT.telemetry.isEventStreamRunning {
                rexRT.telemetry.pruneStaleStateFiles()
                rexRT.telemetry.startEventStream(
                    onEvent: { [weak self] event in
                        Task { @MainActor [weak self] in
                            self?.handleRexStreamEvent(event)
                        }
                    },
                    onReconcile: { [weak self] in
                        Task { @MainActor [weak self] in
                            await self?.pollOnce()
                        }
                    }
                )
            }
        } else if let rawRex = runtimes.registeredRuntimeIgnoringGate(for: .rex) as? RexRuntime,
                  rawRex.telemetry.isEventStreamRunning {
            rawRex.telemetry.stopEventStream()
        }
    }

    func stopRexEventStream() {
        if let rawRex = runtimes.registeredRuntimeIgnoringGate(for: .rex) as? RexRuntime {
            rawRex.telemetry.stopEventStream()
        }
    }

    func pollOnce() async {
        HangWatchdog.mark("AgentMonitor.pollOnce")
        syncRexEventStreamState()
        let allWithAgents = store.cardsWithAgents
        let t3Cards = allWithAgents.filter { $0.agent?.effectiveRuntime == .t3 }
        let rexCards = allWithAgents.filter { $0.agent?.effectiveRuntime == .rex }

        let settledMergedIDs: [String] = t3Cards.compactMap { c in
            guard let a = c.agent, a.isSettled && a.allPRsDone else { return nil }
            return a.threadID
        }
        let unsettled: Set<String>
        if settledMergedIDs.isEmpty {
            unsettled = []
        } else if unsettledThreadsOverridden {
            let unsettledThreads = unsettledThreads
            unsettled = await Task.detached { unsettledThreads() }.value
        } else {
            unsettled = await Task.detached { T3Unsettled.threadIDs(among: settledMergedIDs) }.value
        }
        let t3Targets = t3Cards.filter { c in c.agent.map { shouldPoll($0, cardID: c.id, unsettled: unsettled) } ?? false }
        // A refresh reads T3's database (cheap); the CLI (a whole Electron process) only backs it up now and then, see
        // `T3ThreadReader`. Live cards are refreshed when their latest run changed, or every `liveRefreshInterval`
        // (longer while the app is in the background).
        let signatures: [String: String]
        if t3Targets.isEmpty {
            signatures = [:]
        } else if runSignaturesOverridden {
            signatures = await Task.detached { [runSignatures] in runSignatures() }.value
        } else {
            let targetThreadIDs = t3Targets.compactMap { $0.agent?.threadID }
            signatures = await Task.detached { T3RunSignatures.latest(threadIDs: targetThreadIDs) }.value
        }
        let interval = isAppActive() ? Self.liveRefreshInterval : Self.backgroundRefreshInterval
        let pollTime = now()
        var dueT3Cards: [Card] = []
        for card in t3Targets {
            guard let threadID = card.agent?.threadID else { continue }
            let signature = signatures[threadID]
            guard T3RunSignatures.needsRefresh(lastRefresh: lastRefreshAt[card.id], now: pollTime, signature: signature,
                                               lastSignature: lastSignature[threadID], interval: interval) else { continue }
            lastSignature[threadID] = signature
            dueT3Cards.append(card)
        }
        if !dueT3Cards.isEmpty {
            await pollT3Targets(dueT3Cards)
        }
        if !t3Cards.isEmpty {
            let visits = visits
            store.applyT3Visits(await Task.detached { visits() }.value)
        }

        // Rex cards poll independently in bounded parallel chunks and commit inside `store.batch` without touching T3 SQLite.
        let rexTargets = rexCards.filter { c in
            guard let agent = c.agent, shouldPoll(agent, cardID: c.id, unsettled: []) else { return false }
            guard let last = lastRefreshAt[c.id] else { return true }
            return now().timeIntervalSince(last) >= interval
        }
        if !rexTargets.isEmpty {
            await pollRexTargets(rexTargets)
            await discoverRexPRsIfDue(for: rexCards)
        }

        labeler.retryDue()
        announceSettledReady()
        await deliverWatchedPRs()
        await deliverMissionBuildNotes()
        await reportUserMessages()
        await reconcileMateTitles()
        await sendInstructionUpdates()
        await recoverLostConnections()
        await sendInboxDigests()
        dropOrphanedBatches()
        refreshObligations()
        await refreshContextPressure()
        sendNudges()
        sendUserReminders()
        await settleDoneCards()
        await settleFinishedMissionMates()
        if t3Targets.isEmpty, t3Reachable == nil, T3Client.isInstalled {
            t3Reachable = FileManager.default.fileExists(atPath: T3Client.stateDBPath)
        }
    }

    /// Captains must be titled `[⚓ captain]: …` in T3. One adopted from an existing thread, or one T3 renamed, gets the
    /// mark added, keeping its name. Checked every minute from T3's database; a rename is retried at most every
    /// `mateTitleRetry`, and only when Clawban can rename threads. Completed boards are left alone.
    func reconcileMateTitles() async {
        let t = now()
        if let last = lastMateTitleCheck, t.timeIntervalSince(last) < Self.mateTitleCheckInterval { return }
        lastMateTitleCheck = t
        guard canRetitle() else { return }
        var candidates: [(board: Board, threadID: String)] = []
        for board in store.storage.boards where !board.isCompleted {
            guard let mate = board.mate, mate.effectiveRuntime == .t3 else { continue }
            let threadID = mate.threadID
            if let last = mateTitleAttempts[threadID], t.timeIntervalSince(last) < Self.mateTitleRetry { continue }
            candidates.append((board, threadID))
        }
        guard !candidates.isEmpty else { return }
        let titlesByThread: [String: String]
        if threadTitleOverridden {
            let read = threadTitle
            let ids = candidates.map(\.threadID)
            titlesByThread = await Task.detached {
                var map: [String: String] = [:]
                for id in ids { if let title = read(id) { map[id] = title } }
                return map
            }.value
        } else {
            let ids = candidates.map(\.threadID)
            titlesByThread = await Task.detached { T3ThreadState.titles(threadIDs: ids) }.value
        }
        for (board, threadID) in candidates {
            let current = titlesByThread[threadID]
            // No title read means T3 doesn't know the thread (yet): nothing to fix.
            guard let current, let fixed = MateTitle.reconciled(current: current, board: board) else {
                mateTitleAttempts[threadID] = nil
                continue
            }
            mateTitleAttempts[threadID] = t
            do {
                try await retitleThread(threadID, .set(fixed))
            } catch {
                Self.log.error("Couldn't retitle captain thread \(threadID, privacy: .public): \(error.localizedDescription, privacy: .public)")
            }
        }
    }

    /// The board whose agents were last woken; when the user opens another, the check runs at once.
    @ObservationIgnored private var lastShownBoard: UUID?

    /// Captains and minions started before the instructions last changed get one `[Clawban]` message with what changed
    /// for their role (`MateUpdates`); then their link records the new version, so it's never sent twice. Only the
    /// board the user has open is messaged (after an update, a board's agents wake when it's opened, not all at once);
    /// the others keep their old version until shown. Opening a board runs the check at once; otherwise it's checked
    /// at most every minute. A failed send is retried after `instructionRetry`. Sends go one at a time. A thread
    /// nothing applies to is just marked current, on any board. Completed boards are skipped until reopened.
    func sendInstructionUpdates() async {
        let t = now()
        let shown = store.selectedBoardID
        let switched = shown != lastShownBoard
        if !switched, let last = lastInstructionCheck, t.timeIntervalSince(last) < Self.instructionCheckInterval { return }
        lastInstructionCheck = t
        guard canMessageThreads(), t3Reachable != false else { return }
        lastShownBoard = shown
        let current = MateUpdates.currentVersion
        var due: [(boardID: UUID, threadID: String, message: String)] = []
        for board in store.boards where !board.isCompleted {
            let missionMates = board.allMissions.filter(\.isOpen).compactMap(\.mate).filter { !$0.isSettled }
            for link in ([board.mate, board.minion].compactMap({ $0 }) + missionMates)
            where link.effectiveRuntime == .t3 && (link.instructionsVersion ?? 0) < current {
                guard let role = MateUpdates.role(of: link.threadID, on: board) else { continue }
                guard let message = MateUpdates.message(since: link.instructionsVersion, board: board, role: role) else {
                    store.setInstructionsVersion(current, threadID: link.threadID, boardID: board.id)
                    continue
                }
                guard board.id == shown else { continue }
                if let last = instructionAttempts[link.threadID], t.timeIntervalSince(last) < Self.instructionRetry { continue }
                instructionAttempts[link.threadID] = t
                due.append((board.id, link.threadID, message))
            }
        }
        // A shown board's sessions that predate this build restart first, so the message below starts the fresh one.
        if let board = store.board(shown), !board.isCompleted { await restartStaleSessions(of: board) }
        for item in due {
            do {
                try await sendToThread(item.threadID, item.message)
                store.setInstructionsVersion(current, threadID: item.threadID, boardID: item.boardID)
                instructionAttempts[item.threadID] = nil
            } catch {
                Self.log.error("Couldn't send updated instructions to \(item.threadID, privacy: .public): \(error.localizedDescription, privacy: .public)")
            }
        }
    }

    /// A board's captain hears about inbox items it hasn't yet in one `[Clawban] Inbox while it was quiet` message, sent
    /// only during a lull (`InboxActions.isLull`) and at most every `InboxActions.digestSpacing` per board, failed
    /// sends included. Items are marked digested only when the send worked. Only boards with a minion that aren't
    /// completed; checked at most every minute.
    /// Posts the notification for open decisions and actions the captain had its chance at and didn't settle.
    @ObservationIgnored var inboxNotifier: @MainActor (_ title: String, _ body: String, _ id: String, _ link: DeepLink) -> Void = {
        AgentMonitor.deliverNotification(title: $0, body: $1, id: $2, link: $3, urgent: true)
    }

    /// Takes back an inbox item's delivered notification (its id prefix, "inbox-<item>"); replaced in tests.
    @ObservationIgnored var inboxNotificationWithdrawer: @MainActor (_ idPrefix: String) -> Void = {
        AgentMonitor.removeDeliveredNotifications(prefix: $0)
    }
    /// Resolved items whose notification has been taken back since launch.
    @ObservationIgnored private var withdrawnInboxNotifications: Set<String> = []

    /// Removes the delivered notifications whose id starts with `prefix` (ids get a timestamp suffix when posted).
    static func removeDeliveredNotifications(prefix: String) {
        let center = UNUserNotificationCenter.current()
        center.getDeliveredNotifications { delivered in
            let ids = delivered.map(\.request.identifier).filter { $0.hasPrefix(prefix) }
            if !ids.isEmpty { center.removeDeliveredNotifications(withIdentifiers: ids) }
        }
    }

    /// What the captain chat's "copy debug info" button reports about digests.
    func digestDebug(boardID: UUID) -> (check: Date?, attempt: Date?, inViewSince: Date?) {
        (lastDigestCheck, digestAttempts[boardID], captainInViewSince[boardID])
    }

    private func isCaptainChatInView(_ boardID: UUID) -> Bool {
        if let captainChatInView { return captainChatInView(boardID) }
        return isAppActive() && store.selectedBoardID == boardID && store.captainChatShowing(boardID)
    }

    func notifyUnsettledInbox(at t: Date) {
        // An item answered anywhere (the tray, a captain, the minion withdrawing it) takes its notification back, so
        // nothing still asks for an answer the user already gave.
        for board in store.storage.boards {
            for item in board.inbox ?? [] where !item.isOpen && item.notifiedAt != nil
                && !withdrawnInboxNotifications.contains(item.id)
                && t.timeIntervalSince(item.resolvedAt ?? t) < 86_400 {
                withdrawnInboxNotifications.insert(item.id)
                inboxNotificationWithdrawer("inbox-\(item.id)-")
            }
        }
        var notifiedByBoard: [(UUID, Set<String>)] = []
        for board in store.storage.boards where !board.isCompleted {
            let hasMate = board.inboxAwaitsMateReview
            let due = board.openInbox.filter { InboxActions.shouldNotify($0, now: t, hasMate: hasMate) }
            guard !due.isEmpty else { continue }
            for item in due {
                // The subtitle names the board and the inbox; the body says which card, then what.
                let card = item.linkedCardID.flatMap { store.card($0) }
                let body = card.map { MateNotifications.cardLabel($0) + " — " + item.displaySummary } ?? item.displaySummary
                inboxNotifier(item.kind == .decision ? "Decision needed" : "Action needed",
                              body, "inbox-\(item.id)", .inbox(board.id))
            }
            notifiedByBoard.append((board.id, Set(due.map(\.id))))
        }
        if !notifiedByBoard.isEmpty {
            store.batch {
                for (boardID, ids) in notifiedByBoard {
                    store.markInboxNotified(ids, boardID: boardID, at: t)
                }
            }
        }
    }

    /// Handles a Tier 2 `rex --autostart=false events --all --json` stream event immediately on the MainActor.
    func handleRexStreamEvent(_ event: RexTelemetry.StreamEvent) {
        switch event {
        case .childExited(_, let blockID, let exitCode):
            if let card = store.cardWithRexBlock(blockID) {
                applyRexTerminalEvent(cardID: card.id, blockID: blockID, exitCode: exitCode)
            }
        case .blockClosed(_, let blockID):
            if let card = store.cardWithRexBlock(blockID) {
                applyRexBlockClosed(cardID: card.id, blockID: blockID)
            }
        }
    }

    func sendInboxDigests() async {
        let t = now()
        if let last = lastDigestCheck, t.timeIntervalSince(last) < Self.digestCheckInterval { return }
        lastDigestCheck = t
        let read = latestRun
        let rexRuntime = runtimes.runtime(for: .rex) as? RexRuntime
        var dueT3: [(boardID: UUID, threadID: String, itemIDs: Set<String>, presentIDs: Set<String>, message: String)] = []
        var dueRex: [(boardID: UUID, mate: MateLink, itemIDs: Set<String>, presentIDs: Set<String>, message: String)] = []
        var dueAgain: [(boardID: UUID, itemIDs: Set<String>)] = []
        for board in store.storage.boards where !board.isCompleted && board.inboxAwaitsMateReview {
            guard let mateLink = board.mate else { continue }
            if isCaptainChatInView(board.id) {
                if captainInViewSince[board.id] == nil { captainInViewSince[board.id] = t }
            } else {
                captainInViewSince[board.id] = nil
            }
            let watched = captainInViewSince[board.id].map { t.timeIntervalSince($0) >= InboxActions.watchingFor } ?? false
            let unreviewed = board.openInbox.filter { !$0.isHeld && $0.digestedAt != nil && $0.reviewedAt == nil }
            let items = board.openInbox.filter { $0.digestedAt == nil }
            let withdrawn = board.unheardWithdrawals
            let spacingAllows = digestAttempts[board.id].map { t.timeIntervalSince($0) >= InboxActions.digestSpacing } ?? true
            let canSendDigest = mateLink.effectiveRuntime == .rex
                ? rexRuntime != nil
                : (canMessageThreads() && t3Reachable != false)
            let needsDigest = (!items.isEmpty || !withdrawn.isEmpty) && spacingAllows && canSendDigest
            // The user has had the captain's chat open a while: the captain takes what it left for them to them.
            let canPresent = watched && spacingAllows && canSendDigest
            let present = canPresent ? InboxActions.presentable(board.openInbox, onCard: store.selectedCardID, now: t) : []
            guard !unreviewed.isEmpty || needsDigest || !present.isEmpty else { continue }

            let run: InboxActions.LatestRun?
            if mateLink.effectiveRuntime == .rex {
                if let rexRuntime {
                    let telemetry = rexRuntime.telemetry
                    run = await Task.detached(operation: { telemetry.latestRun(for: mateLink) }).value
                } else {
                    run = nil
                }
            } else {
                let mate = mateLink.threadID
                run = await Task.detached(operation: { read(mate) }).value
            }

            if let run, mateRuns[board.id] != run { mateRuns[board.id] = run }
            if !unreviewed.isEmpty {
                let reviewed = unreviewed.filter { InboxActions.hasMateReviewed($0, mateRun: run, now: t) }
                if !reviewed.isEmpty {
                    store.markInboxReviewed(Set(reviewed.map(\.id)), boardID: board.id, at: t)
                }
            }

            // The triage run failed: one automatic re-send of the items it had. They are still unreviewed (a failed
            // run never counts as a review), so nothing here notifies the user.
            if let run, spacingAllows, canSendDigest {
                let failed = unreviewed.filter {
                    $0.autoResentAt == nil && CoordinatorObligations.captainRunFailed(after: $0, mateRun: run)
                }
                if !failed.isEmpty { dueAgain.append((board.id, Set(failed.map(\.id)))) }
            }

            // Reviewing may have just marked more items as left for the user.
            let presentNow = canPresent ? InboxActions.presentable(store.board(board.id)?.openInbox ?? [], onCard: store.selectedCardID, now: t) : []
            guard needsDigest || !presentNow.isEmpty, let run, InboxActions.isLull(run, now: t) else { continue }
            digestAttempts[board.id] = t
            let cards = store.cards(in: board.id)
            var parts: [String] = []
            var ids: Set<String> = []
            if needsDigest {
                parts.append(InboxActions.digestMessage(items, withdrawn: withdrawn, boardID: board.id, cards: cards))
                ids = Set((items + withdrawn).map(\.id))
            }
            if !presentNow.isEmpty {
                parts.append(InboxActions.watchingMessage(presentNow, boardID: board.id, cards: cards))
            }
            let message = parts.joined(separator: "\n\n")
            let presentIDs = Set(presentNow.map(\.id))
            if mateLink.effectiveRuntime == .rex {
                dueRex.append((board.id, mateLink, ids, presentIDs, message))
            } else {
                dueT3.append((board.id, mateLink.threadID, ids, presentIDs, message))
            }
        }
        notifyUnsettledInbox(at: t)
        if !dueT3.isEmpty {
            let send = sendToThread
            let sent = await withTaskGroup(of: (Int, Bool).self) { group in
                for (i, item) in dueT3.enumerated() {
                    group.addTask {
                        do {
                            try await send(item.threadID, item.message)
                            return (i, true)
                        } catch {
                            Self.log.error("Couldn't send the inbox digest to \(item.threadID, privacy: .public): \(error.localizedDescription, privacy: .public)")
                            return (i, false)
                        }
                    }
                }
                var ok: Set<Int> = []
                for await (i, success) in group where success { ok.insert(i) }
                return ok
            }
            if !sent.isEmpty {
                store.batch {
                    for i in sent.sorted() {
                        store.markInboxDigested(dueT3[i].itemIDs, boardID: dueT3[i].boardID, at: t)
                        store.markInboxPresented(dueT3[i].presentIDs, boardID: dueT3[i].boardID, at: t)
                    }
                }
            }
        }
        if !dueRex.isEmpty, let rexRuntime {
            for item in dueRex {
                do {
                    // Inbox prose is already fenced at the field level in `InboxActions.digestMessage`,
                    // keeping Clawban's triage instructions outside untrusted tags with zero double-framing.
                    try await rexRuntime.sendToCoordinator(item.mate, message: item.message, automated: true)
                    store.markInboxDigested(item.itemIDs, boardID: item.boardID, at: t)
                    store.markInboxPresented(item.presentIDs, boardID: item.boardID, at: t)
                } catch {
                    Self.log.error("Deferred/blocked Rex inbox digest for board \(item.boardID, privacy: .public): \(error.localizedDescription, privacy: .public)")
                }
            }
        }
        await resendAfterFailedTriage(dueAgain)
    }

    @ObservationIgnored private var lastNudgeCheck: Date?

    /// Raise cards that still wait on the user with nothing in the Inbox about them with the board's minion (or captain)
    /// again (`Nudger`). Checked at most every `Nudger.checkInterval`; each nudge is recorded on the card's agent.
    func sendNudges() {
        let t = now()
        if let last = lastNudgeCheck, t.timeIntervalSince(last) < Nudger.checkInterval { return }
        lastNudgeCheck = t
        guard canMessageThreads(), t3Reachable != false else { return }
        var coverageByBoard: [UUID: Nudger.InboxCoverage] = [:]
        var updates: [(UUID, CardAgent)] = []
        for card in store.cardsWithAgents {
            guard var agent = card.agent,
                  let bi = store.boardIndex(for: card.boardID) else { continue }
            let board = store.storage.boards[bi]
            guard !board.isCompleted, CardAutomationGate.allows(.nudge, on: card),
                  !agent.isLoopPaused,
                  let mate = MateNotifications.mateThread(for: card, board: board, agent: agent) else { continue }
            let coverage: Nudger.InboxCoverage
            if let existing = coverageByBoard[board.id] {
                coverage = existing
            } else {
                let built = Nudger.InboxCoverage(board: board)
                coverageByBoard[board.id] = built
                coverage = built
            }
            guard let due = Nudger.due(card, on: board, now: t, coverage: coverage) else { continue }
            queueForMate(mate, Nudger.line(for: card, reason: due.reason, state: due.state,
                                           hasMinion: board.minion != nil, now: t), cardID: card.id)
            agent.nudge = due.state
            updates.append((card.id, agent))
        }
        if !updates.isEmpty {
            store.batch {
                for (id, agent) in updates { store.setAgent(agent, for: id) }
            }
        }
    }

    @ObservationIgnored private var lastReminderCheck: Date?
    /// Whether to remind the person about threads waiting on them, and after how long (Settings → Notifications).
    @ObservationIgnored var userReminderDelay: () -> TimeInterval? = {
        let d = UserDefaults.standard
        guard d.object(forKey: YourTurnFocus.enabledKey) as? Bool ?? true else { return nil }
        let hours = d.object(forKey: YourTurnFocus.hoursKey) as? Int ?? YourTurnFocus.defaultHours
        return TimeInterval(max(1, hours)) * 3600
    }

    /// A macOS notification for each "Your Turn" card that has sat with the person too long (`YourTurnFocus`). Checked
    /// at most every `Nudger.checkInterval`; each reminder is recorded on the card's agent.
    func sendUserReminders() {
        let t = now()
        if let last = lastReminderCheck, t.timeIntervalSince(last) < Nudger.checkInterval { return }
        lastReminderCheck = t
        guard let after = userReminderDelay() else { return }
        var updates: [(UUID, CardAgent)] = []
        for card in store.cardsWithAgents {
            guard var agent = card.agent, let bi = store.boardIndex(for: card.boardID) else { continue }
            let board = store.storage.boards[bi]
            guard let state = YourTurnFocus.reminderDue(card, on: board, now: t, after: after) else { continue }
            let text = YourTurnFocus.reminderText(for: card, on: board, state: state, now: t)
            postNotification(text.title, text.body, "your-turn-reminder-\(card.id.uuidString)", card.id, nil)
            agent.reminder = state
            updates.append((card.id, agent))
        }
        if !updates.isEmpty {
            store.batch {
                for (id, agent) in updates { store.setAgent(agent, for: id) }
            }
        }
    }

    @ObservationIgnored private var lastActivationRefresh: Date?
    @ObservationIgnored private var activationRefreshing = false

    /// The app came back to the front: re-read the board's agent threads and re-fetch their live PRs now.
    /// At most every `ActivationRefresh.minInterval`, and not while one is still running.
    func refreshOnActivation(boardID: UUID?) async {
        guard let boardID, ActivationRefresh.shouldRun(now: now(), last: lastActivationRefresh, inFlight: activationRefreshing) else { return }
        lastActivationRefresh = now()
        activationRefreshing = true
        defer { activationRefreshing = false }
        let cards = store.cards(in: boardID)
        for chunk in ActivationRefresh.chunks(ActivationRefresh.agentTargets(cards)) {
            await withTaskGroup(of: Void.self) { group in
                for id in chunk { group.addTask { @MainActor [self] in await refresh(cardID: id) } }
            }
        }
        // Read the cards again: the refresh may have found new PRs.
        let urls = ActivationRefresh.prTargets(store.cards(in: boardID)) { [prs] in prs.details($0) }
        await prs.refresh(urls, force: true)
    }

    func refresh(cardID: UUID) async {
        // `-demo` cards have made-up threads: asking T3 about them would find them missing and drop the agents.
        guard !ClawbanApp.isDemo else { return }
        // Single-flight serialization per card (TLC invariant `SingleFlightMutex`).
        while let existing = inFlightRefresh[cardID] {
            await existing.task.value
        }
        guard let initialCard = store.card(cardID), let initialOld = initialCard.agent else { return }
        // Settled Rex cards never poll or regress (TLC invariant `NoRegressSettled`).
        if initialOld.effectiveRuntime == .rex && initialOld.isSettled { return }

        let gen = bumpRefreshGeneration(for: cardID)
        let token = UUID()
        let task = Task { @MainActor [self] in
            defer {
                if self.inFlightRefresh[cardID]?.token == token {
                    self.inFlightRefresh[cardID] = nil
                }
            }
            await self.performRefresh(cardID: cardID, expectedGeneration: gen)
        }
        inFlightRefresh[cardID] = (token, task)
        await task.value
    }

    private func performRefresh(cardID: UUID, expectedGeneration: UInt64) async {
        guard let card = store.card(cardID), let old = card.agent else { return }
        HangWatchdog.mark("AgentMonitor.refresh(card)")
        lastRefreshAt[cardID] = now()

        if old.effectiveRuntime == .rex {
            await performRexRefresh(card: card, old: old, expectedGeneration: expectedGeneration)
            return
        }

        let snap: T3ThreadSnapshot
        do {
            snap = try await showThread(old.threadID)
            t3Reachable = true
        } catch {
            t3Reachable = false
            lastError = error.localizedDescription
            return
        }
        guard refreshGeneration[cardID] == expectedGeneration else { return }
        // The thread was deleted in T3: drop the stale link instead of failing on it every poll.
        if snap.status == .missing {
            if store.card(cardID)?.agent?.threadID == old.threadID { store.setAgent(nil, for: cardID) }
            lastError = nil
            return
        }
        guard var agent = store.card(cardID)?.agent, agent.threadID == old.threadID else { return }
        agent.status = snap.status
        agent.pendingRequestCount = snap.pendingRequestCount
        let waitingRequests = waitingRequests
        let waiting = await Task.detached { waitingRequests(old.threadID) }.value
        guard refreshGeneration[cardID] == expectedGeneration else { return }
        agent.waitingRequest = (waiting?.count ?? 0) > 0 ? (waiting?.title ?? "Needs your input") : nil
        agent.waitingKind = agent.waitingRequest == nil ? nil : waiting?.kind
        // T3 only holds a thread for background work once its run has ended.
        if snap.status.isActive {
            agent.backgroundWork = nil
        } else {
            let backgroundWork = backgroundWork
            agent.backgroundWork = await Task.detached { backgroundWork(old.threadID) }.value
            guard refreshGeneration[cardID] == expectedGeneration else { return }
        }
        agent.link = snap.link ?? agent.link
        agent.branch = snap.branch ?? agent.branch
        agent.worktreePath = snap.worktreePath ?? agent.worktreePath
        agent.pullRequests = snap.pullRequests
        agent.lastMessage = snap.lastAssistantMessage ?? agent.lastMessage
        agent.updatedAt = snap.updatedAt
        if let settled = snap.settled { agent.settled = settled ? true : nil }
        if let title = snap.title {
            agent.threadTitle = title
            if agent.titlePrefixed == false {
                if agent.titleBaseline == nil { agent.titleBaseline = ThreadTitle.stripped(title) }
                // Marked already (e.g. renamed in T3 by hand with the mark): nothing left to do.
                if ThreadTitle.isPrefixed(title) { agent.titlePrefixed = true }
            }
        }
        if agent.isWorking || agent.needsInput { agent.turnDismissed = nil }
        let newFailure = await recordFailure(&agent, old: old, snap: snap)
        guard refreshGeneration[cardID] == expectedGeneration else { return }
        // A running thread's update time moves on every poll; that alone isn't worth rewriting the store (and
        // redrawing everything that reads it) every few seconds.
        if agent != old && !Self.onlyUpdateTimeDrifted(agent, old) { store.setAgent(agent, for: cardID) }
        if agent.status == .failed {
            recordAgentFailureLoop(cardID: cardID, agent: agent, at: now())
            if let fresh = store.card(cardID)?.agent { agent = fresh }
        }
        if var c = store.card(cardID), c.titleFollowsThread == true,
           let title = Self.followedTitle(cardTitle: c.title, lastThreadTitle: old.threadTitle, threadTitle: snap.title) {
            c.title = title
            store.updateCard(c)
        }
        let newPRs = agent.pullRequests.filter { !old.pullRequests.contains($0) }.map(\.url)
        if !newPRs.isEmpty {
            let prs = prs
            Task { await prs.refresh(newPRs, force: true) }
            labeler.labelNew(cardID: cardID, urls: newPRs)
        }
        transitions(card: card, old: old, new: agent)
        notifyChanges(card: store.card(cardID) ?? card, agent: agent, newFailure: newFailure)
        await retitleIfDue(cardID: cardID)
    }

    private struct T3FetchedTarget: Sendable {
        let index: Int
        let card: Card
        let old: CardAgent
        let gen: UInt64
        let result: Result<(snap: T3ThreadSnapshot, waiting: T3WaitingRequests.Waiting?, background: String?), Error>
    }

    /// Polls T3 cards in bounded parallel chunks (matching `pollRexTargets`) and commits each chunk's store
    /// mutations inside a single `store.batch` so 400 agent refreshes don't pay 400 serial MainActor hops or
    /// 400 separate publish cycles.
    private func pollT3Targets(_ targets: [Card]) async {
        guard !ClawbanApp.isDemo else { return }
        let chunkSize = 8
        let showThread = showThread
        let waitingRequests = waitingRequests
        let backgroundWork = backgroundWork

        var offset = 0
        while offset < targets.count {
            let end = min(offset + chunkSize, targets.count)
            let chunk = Array(targets[offset..<end])
            offset = end

            var eligible: [(index: Int, card: Card, old: CardAgent, gen: UInt64, token: UUID)] = []
            eligible.reserveCapacity(chunk.count)
            for (idx, card) in chunk.enumerated() {
                if inFlightRefresh[card.id] != nil { continue }
                guard let current = store.card(card.id), let old = current.agent,
                      old.effectiveRuntime == .t3 else { continue }
                lastRefreshAt[card.id] = now()
                let gen = bumpRefreshGeneration(for: card.id)
                let token = UUID()
                eligible.append((idx, current, old, gen, token))
            }
            guard !eligible.isEmpty else { continue }

            let batchTask = Task { @MainActor [self] in
                defer {
                    for item in eligible where self.inFlightRefresh[item.card.id]?.token == item.token {
                        self.inFlightRefresh[item.card.id] = nil
                    }
                }
                let fetched: [T3FetchedTarget] = await withTaskGroup(of: T3FetchedTarget.self) { group in
                    for item in eligible {
                        let threadID = item.old.threadID
                        group.addTask {
                            do {
                                let snap = try await showThread(threadID)
                                if snap.status == .missing {
                                    return T3FetchedTarget(index: item.index, card: item.card, old: item.old, gen: item.gen,
                                                           result: .success((snap, nil, nil)))
                                }
                                let waiting = waitingRequests(threadID)
                                let bg = snap.status.isActive ? nil : backgroundWork(threadID)
                                return T3FetchedTarget(index: item.index, card: item.card, old: item.old, gen: item.gen,
                                                       result: .success((snap, waiting, bg)))
                            } catch {
                                return T3FetchedTarget(index: item.index, card: item.card, old: item.old, gen: item.gen,
                                                       result: .failure(error))
                            }
                        }
                    }
                    var results: [T3FetchedTarget] = []
                    results.reserveCapacity(eligible.count)
                    for await r in group { results.append(r) }
                    results.sort { $0.index < $1.index }
                    return results
                }

                // Resolve failure details before opening the batch so the batch itself does no awaits.
                var failureMap: [UUID: (newFailure: Bool, failure: String?, failedAt: Date?)] = [:]
                for item in fetched {
                    guard case .success(let payload) = item.result, payload.snap.status == .failed,
                          refreshGeneration[item.card.id] == item.gen,
                          var agent = store.card(item.card.id)?.agent,
                          agent.threadID == item.old.threadID else { continue }
                    agent.status = payload.snap.status
                    let isNew = await recordFailure(&agent, old: item.old, snap: payload.snap)
                    failureMap[item.card.id] = (isNew, agent.failure, agent.failedAt)
                }

                var postActions: [(card: Card, old: CardAgent, agent: CardAgent, newPRs: [String], newFailure: Bool)] = []
                var pendingWrites: [(index: Int, cardID: UUID, agent: CardAgent?, followedTitle: String?)] = []
                var pendingIndices = Set<Int>()
                var anyLinearTitleSync = false
                var linearBoardsToTouch = Set<UUID>()

                for item in fetched {
                    switch item.result {
                    case .failure(let error):
                        t3Reachable = false
                        lastError = error.localizedDescription
                    case .success(let payload):
                        t3Reachable = true
                        guard refreshGeneration[item.card.id] == item.gen else { continue }
                        let snap = payload.snap
                        guard let ci = store.cardIndex(for: item.card.id) else { continue }
                        let currentCard = store.storage.cards[ci]
                        if snap.status == .missing {
                            if currentCard.agent?.threadID == item.old.threadID {
                                pendingWrites.append((ci, item.card.id, nil, nil))
                                pendingIndices.insert(ci)
                            }
                            lastError = nil
                            continue
                        }
                        guard var agent = currentCard.agent, agent.threadID == item.old.threadID else { continue }
                        agent.status = snap.status
                        agent.pendingRequestCount = snap.pendingRequestCount
                        let waiting = payload.waiting
                        agent.waitingRequest = (waiting?.count ?? 0) > 0 ? (waiting?.title ?? "Needs your input") : nil
                        agent.waitingKind = agent.waitingRequest == nil ? nil : waiting?.kind
                        agent.backgroundWork = snap.status.isActive ? nil : payload.background
                        agent.link = snap.link ?? agent.link
                        agent.branch = snap.branch ?? agent.branch
                        agent.worktreePath = snap.worktreePath ?? agent.worktreePath
                        agent.pullRequests = snap.pullRequests
                        agent.lastMessage = snap.lastAssistantMessage ?? agent.lastMessage
                        agent.updatedAt = snap.updatedAt
                        if let settled = snap.settled { agent.settled = settled ? true : nil }
                        if let title = snap.title {
                            agent.threadTitle = title
                            if agent.titlePrefixed == false {
                                if agent.titleBaseline == nil { agent.titleBaseline = ThreadTitle.stripped(title) }
                                if ThreadTitle.isPrefixed(title) { agent.titlePrefixed = true }
                            }
                        }
                        if agent.isWorking || agent.needsInput { agent.turnDismissed = nil }
                        let newFailure: Bool
                        if snap.status == .failed, let failInfo = failureMap[item.card.id] {
                            agent.failure = failInfo.failure
                            agent.failedAt = failInfo.failedAt
                            newFailure = failInfo.newFailure
                        } else {
                            if snap.status != .failed { agent.failure = nil; agent.failedAt = nil }
                            newFailure = false
                        }
                        let agentChanged = agent != item.old && !Self.onlyUpdateTimeDrifted(agent, item.old)
                        let followedTitle: String? = currentCard.titleFollowsThread == true
                            ? Self.followedTitle(cardTitle: currentCard.title, lastThreadTitle: item.old.threadTitle, threadTitle: snap.title)
                            : nil
                        if agentChanged || followedTitle != nil {
                            pendingWrites.append((ci, item.card.id, agentChanged ? agent : currentCard.agent, followedTitle))
                            pendingIndices.insert(ci)
                            if followedTitle != nil, let bi = store.boardIndex(for: currentCard.boardID) {
                                let b = store.storage.boards[bi]
                                if AppStore.syncs(currentCard, b) {
                                    anyLinearTitleSync = true
                                    linearBoardsToTouch.insert(b.id)
                                }
                            }
                        }
                        let newPRs = agent.pullRequests.filter { !item.old.pullRequests.contains($0) }.map(\.url)
                        postActions.append((item.card, item.old, agent, newPRs, newFailure))
                    }
                }
                if !pendingIndices.isEmpty {
                    let writeTime = Date.now
                    store.writeCards(at: pendingIndices) { cards in
                        for w in pendingWrites {
                            guard w.index < cards.count, cards[w.index].id == w.cardID else { continue }
                            if let newAgent = w.agent {
                                if let old = cards[w.index].agent, old.threadID != newAgent.threadID {
                                    cards[w.index].pastThreadIDs = ThreadSwitch.remember(
                                        old.threadID, in: cards[w.index].pastThreadIDs, current: newAgent.threadID)
                                }
                                cards[w.index].agent = newAgent
                            } else if w.followedTitle == nil {
                                cards[w.index].agent = nil
                            }
                            if let title = w.followedTitle {
                                cards[w.index].title = title
                                cards[w.index].updatedAt = writeTime
                                if linearBoardsToTouch.contains(cards[w.index].boardID) {
                                    cards[w.index].dirty = true
                                }
                            }
                        }
                    }
                    store.save()
                    if anyLinearTitleSync { store.onLocalLinearChange?() }
                }
                for action in postActions {
                    var latestAgent = action.agent
                    if latestAgent.status == .failed {
                        recordAgentFailureLoop(cardID: action.card.id, agent: latestAgent, at: now())
                        if let fresh = store.card(action.card.id)?.agent { latestAgent = fresh }
                    }
                    if !action.newPRs.isEmpty {
                        let prs = prs
                        let urls = action.newPRs
                        Task { await prs.refresh(urls, force: true) }
                        labeler.labelNew(cardID: action.card.id, urls: urls)
                    }
                    transitions(card: action.card, old: action.old, new: latestAgent)
                    notifyChanges(card: store.card(action.card.id) ?? action.card, agent: latestAgent,
                                  newFailure: action.newFailure)
                    await retitleIfDue(cardID: action.card.id)
                }
            }
            for item in eligible {
                inFlightRefresh[item.card.id] = (item.token, batchTask)
            }
            await batchTask.value
        }
    }

    private func pollRexTargets(_ targets: [Card]) async {
        guard let runtime = runtimes.runtime(for: .rex) else { return }
        let rexRuntime = runtime as? RexRuntime
        // Deduplicate `rex session inspect` once per unique session across all targets in this tick
        // instead of spawning one subprocess per card.
        var preloadedInspections: [String: Result<RexClient.SessionInspection, Error>] = [:]
        if let rexRuntime {
            var sessionIDs = Set<String>()
            for card in targets {
                if let rex = card.agent?.rex, rexRuntime.telemetry.recordedExit(for: rex.blockID) == nil {
                    sessionIDs.insert(rex.sessionID)
                }
            }
            if !sessionIDs.isEmpty {
                let client = rexRuntime.rexClient
                preloadedInspections = await withTaskGroup(
                    of: (String, Result<RexClient.SessionInspection, Error>).self
                ) { group in
                    for sid in sessionIDs {
                        group.addTask {
                            do {
                                let insp = try await client.inspectSession(sessionID: sid)
                                return (sid, .success(insp))
                            } catch {
                                return (sid, .failure(error))
                            }
                        }
                    }
                    var map: [String: Result<RexClient.SessionInspection, Error>] = [:]
                    for await (sid, res) in group { map[sid] = res }
                    return map
                }
            }
        }
        for chunk in ActivationRefresh.chunks(targets) {
            var eligible: [(card: Card, old: CardAgent, gen: UInt64, token: UUID)] = []
            for card in chunk {
                if inFlightRefresh[card.id] != nil { continue }
                guard let current = store.card(card.id), let old = current.agent,
                      old.effectiveRuntime == .rex, !old.isSettled else { continue }
                lastRefreshAt[card.id] = now()
                let gen = bumpRefreshGeneration(for: card.id)
                let token = UUID()
                eligible.append((current, old, gen, token))
            }
            guard !eligible.isEmpty else { continue }
            // Register a shared batch task in `inFlightRefresh` for every eligible card so concurrent
            // `ActivationRefresh` / `refresh(cardID:)` calls serialize strictly (`SingleFlightMutex`).
            let inspectionsSnapshot = preloadedInspections
            let batchTask = Task { @MainActor [self] in
                defer {
                    for item in eligible where self.inFlightRefresh[item.card.id]?.token == item.token {
                        self.inFlightRefresh[item.card.id] = nil
                    }
                }
                let fetched: [(card: Card, old: CardAgent, gen: UInt64, result: Result<AgentSnapshot, Error>)] =
                    await withTaskGroup(of: (Card, CardAgent, UInt64, Result<AgentSnapshot, Error>).self) { group in
                        for item in eligible {
                            group.addTask {
                                do {
                                    let snap: AgentSnapshot
                                    if let rexRuntime, let sid = item.old.rex?.sessionID,
                                       let preloaded = inspectionsSnapshot[sid] {
                                        snap = try await rexRuntime.snapshot(for: item.old, preloadedInspection: preloaded)
                                    } else {
                                        snap = try await runtime.snapshot(for: item.old)
                                    }
                                    return (item.card, item.old, item.gen, .success(snap))
                                } catch {
                                    return (item.card, item.old, item.gen, .failure(error))
                                }
                            }
                        }
                        var results: [(Card, CardAgent, UInt64, Result<AgentSnapshot, Error>)] = []
                        for await r in group { results.append(r) }
                        return results
                    }
                var postActions: [(card: Card, old: CardAgent, agent: CardAgent, newPRs: [String], newFailure: Bool)] = []
                store.batch {
                    for item in fetched {
                        switch item.result {
                        case .failure(let error):
                            rexReachable = false
                            lastError = error.localizedDescription
                        case .success(let snap):
                            if rexReachable == false { lastError = nil }
                            rexReachable = true
                            if let outcome = commitRexSnapshot(card: item.card, old: item.old, snap: snap,
                                                               expectedGeneration: item.gen) {
                                postActions.append(outcome)
                            }
                        }
                    }
                }
                for action in postActions {
                    if !action.newPRs.isEmpty {
                        let prs = prs
                        let urls = action.newPRs
                        Task { await prs.refresh(urls, force: true) }
                        labeler.labelNew(cardID: action.card.id, urls: urls)
                    }
                    transitions(card: action.card, old: action.old, new: action.agent)
                    notifyChanges(card: store.card(action.card.id) ?? action.card, agent: action.agent,
                                  newFailure: action.newFailure)
                }
            }
            for item in eligible {
                inFlightRefresh[item.card.id] = (item.token, batchTask)
            }
            await batchTask.value
        }
    }

    private func commitRexSnapshot(
        card: Card,
        old: CardAgent,
        snap: AgentSnapshot,
        expectedGeneration: UInt64
    ) -> (card: Card, old: CardAgent, agent: CardAgent, newPRs: [String], newFailure: Bool)? {
        guard refreshGeneration[card.id] == expectedGeneration else { return nil }
        guard var agent = store.card(card.id)?.agent, agent.threadID == old.threadID else { return nil }
        if agent.isSettled { return nil }

        let sameBlock = (snap.rex?.blockID == nil) || (snap.rex?.blockID == agent.rex?.blockID)
        let hasRecordedExit: Bool = {
            guard let blockID = agent.rex?.blockID,
                  let rexRT = runtimes.runtime(for: .rex) as? RexRuntime else { return false }
            return rexRT.telemetry.recordedExit(for: blockID) != nil
        }()
        // Allow live in-process multi-turn transitions (Turn 1 Stop -> Turn 2 running/waiting) ONLY when the CLI process
        // has NOT exited and the new hook snapshot is strictly newer than `lastFinishedAt`.
        let isLiveNextTurn: Bool = !hasRecordedExit
            && agent.status == .completed
            && (snap.status == .running || snap.status == .waiting)
            && snap.updatedAt.flatMap { snapAt in agent.lastFinishedAt.map { snapAt > $0 } } == true

        // Ignore a pre-send stale `.completed` hook snapshot while optimistically `.running` after `send(cardID:message:)`.
        let isStalePreSendCompleted: Bool = sameBlock && !hasRecordedExit
            && agent.status == .running && snap.status == .completed
            && snap.updatedAt.flatMap { snapAt in agent.updatedAt.map { snapAt <= $0 } } == true

        let keepSticky: Bool = sameBlock && !isLiveNextTurn && (
            (agent.status == .failed && snap.status != .failed)
                || (agent.status == .completed && snap.status != .completed && snap.status != .failed)
                || isStalePreSendCompleted
        )
        var newFailure = false

        if keepSticky {
            // TLC sticky terminal invariants: post-exit auto-close or stale pre-crash hook files (including prior-turn
            // `.completed` or `.idle` over `.failed`) never clobber sticky terminal states on the same block.
        } else if snap.status == .missing {
            // Manual pane close on a non-terminal Rex agent preserves `CardAgent` (branch, worktreePath, pullRequests, rex).
            agent.status = .missing
            agent.pendingRequestCount = 0
            agent.waitingRequest = nil
            agent.waitingKind = nil
            agent.backgroundWork = nil
        } else {
            agent.status = snap.status
            agent.pendingRequestCount = snap.pendingRequestCount
            agent.waitingRequest = snap.waitingRequest
            agent.waitingKind = snap.waitingKind
            agent.backgroundWork = snap.status.isActive ? nil : snap.backgroundWork
            if snap.status == .completed && old.status != .completed {
                agent.lastFinishedAt = snap.lastFinishedAt ?? now()
            }
            if snap.status == .failed {
                let rawFailure = snap.failure ?? agent.failure ?? "Rex agent failed."
                agent.failure = SecretRedactor.shared.redact(rawFailure)
                agent.failedAt = snap.failedAt ?? old.failedAt ?? snap.updatedAt ?? now()
                newFailure = old.status != .failed || (old.failure == nil && agent.failure != nil)
                    || agent.failedAt != old.failedAt
            } else {
                agent.failure = nil
                agent.failedAt = nil
            }
        }

        agent.link = snap.link ?? agent.link
        agent.branch = snap.branch ?? agent.branch
        agent.worktreePath = snap.worktreePath ?? agent.worktreePath
        // Optional `pullRequests`: nil means the status probe did not query GitHub, so preserve existing PRs.
        if let snapPRs = snap.pullRequests {
            agent.pullRequests = snapPRs
        }
        agent.lastMessage = snap.lastAssistantMessage.map { SecretRedactor.shared.redact($0) } ?? agent.lastMessage
        agent.updatedAt = snap.updatedAt ?? agent.updatedAt
        if let settled = snap.settled { agent.settled = settled ? true : nil }
        if let rex = snap.rex { agent.rex = rex }
        if agent.isWorking || agent.needsInput { agent.turnDismissed = nil }

        if agent != old && !Self.onlyUpdateTimeDrifted(agent, old) {
            store.setAgent(agent, for: card.id)
        }
        if agent.status == .failed {
            recordAgentFailureLoop(cardID: card.id, agent: agent, at: now())
            if let fresh = store.card(card.id)?.agent { agent = fresh }
        }
        let newPRs = agent.pullRequests.filter { !old.pullRequests.contains($0) }.map(\.url)
        return (card, old, agent, newPRs, newFailure)
    }

    /// Batched per-repo GraphQL PR discovery for Rex cards (at most once per 30 s per repo; skipped when Rex is off).
    private func discoverRexPRsIfDue(for rexCards: [Card]) async {
        guard !ClawbanApp.isTesting, !ClawbanApp.isDemo, !rexCards.isEmpty,
              runtimes.runtime(for: .rex) != nil else { return }
        let t = now()
        var branchesByRepo: [String: [(cardID: UUID, branch: String)]] = [:]
        for card in rexCards {
            guard let agent = card.agent, !agent.isSettled,
                  let branch = agent.branch, !branch.isEmpty,
                  let board = store.board(card.boardID),
                  let repoPath = AppStore.effectiveRex(card, board)?.repoPath else { continue }
            branchesByRepo[repoPath, default: []].append((card.id, branch))
        }
        for (repoPath, items) in branchesByRepo {
            if let last = lastRexPRDiscovery[repoPath], t.timeIntervalSince(last) < Self.rexPRDiscoveryInterval {
                continue
            }
            lastRexPRDiscovery[repoPath] = t
            let branches = Array(Set(items.map(\.branch))).sorted()
            let slug: GitHubPRDiscovery.RepoSlug?
            if let cached = originSlugCache[repoPath], t.timeIntervalSince(cached.at) < Self.originSlugTTL {
                slug = cached.slug
            } else {
                let resolved = await GitHubPRDiscovery.originSlug(repoRoot: repoPath)
                originSlugCache[repoPath] = (resolved, t)
                slug = resolved
            }
            guard let slug,
                  let discovered = await GitHubPRDiscovery.discover(
                repo: slug,
                branches: branches,
                cache: prs
            ), !discovered.isEmpty else { continue }
            applyDiscoveredRexPRs(discovered, items: items)
        }
    }

    /// Merges newly discovered GitHub PRs onto matching Rex cards, triggering PR refresh, labelling, and transitions.
    func applyDiscoveredRexPRs(_ discovered: [String: [PullRequestRef]], items: [(cardID: UUID, branch: String)]) {
        var newlyFound: [(card: Card, old: CardAgent, agent: CardAgent, urls: [String])] = []
        store.batch {
            for item in items {
                guard let found = discovered[item.branch], !found.isEmpty,
                      let card = store.card(item.cardID), let old = card.agent,
                      old.effectiveRuntime == .rex else { continue }
                let existing = Set(old.pullRequests.map(\.url))
                let added = found.filter { !existing.contains($0.url) }
                guard !added.isEmpty else { continue }
                var updated = old
                updated.pullRequests.append(contentsOf: added)
                store.setAgent(updated, for: item.cardID)
                newlyFound.append((card, old, updated, added.map(\.url)))
            }
        }
        for item in newlyFound {
            let prs = prs
            Task { await prs.refresh(item.urls, force: true) }
            labeler.labelNew(cardID: item.card.id, urls: item.urls)
            transitions(card: item.card, old: item.old, new: item.agent)
            notifyChanges(card: store.card(item.card.id) ?? item.card, agent: item.agent)
        }
    }

    private func performRexRefresh(card: Card, old: CardAgent, expectedGeneration: UInt64) async {
        guard let runtime = runtimes.runtime(for: .rex) else { return }
        let snap: AgentSnapshot
        do {
            snap = try await runtime.snapshot(for: old)
            if rexReachable == false { lastError = nil }
            rexReachable = true
        } catch {
            rexReachable = false
            lastError = error.localizedDescription
            return
        }
        guard let outcome = commitRexSnapshot(card: card, old: old, snap: snap,
                                              expectedGeneration: expectedGeneration) else { return }
        if !outcome.newPRs.isEmpty {
            let prs = prs
            Task { await prs.refresh(outcome.newPRs, force: true) }
            labeler.labelNew(cardID: card.id, urls: outcome.newPRs)
        }
        transitions(card: outcome.card, old: outcome.old, new: outcome.agent)
        notifyChanges(card: store.card(card.id) ?? outcome.card, agent: outcome.agent,
                      newFailure: outcome.newFailure)
    }

    /// How far a thread's update time may move with nothing else changing before it's stored.
    nonisolated static let updateTimeSlack: TimeInterval = 60

    /// `new` differs from `old` only by a slightly later update time.
    nonisolated static func onlyUpdateTimeDrifted(_ new: CardAgent, _ old: CardAgent) -> Bool {
        guard let n = new.updatedAt, let o = old.updatedAt, abs(n.timeIntervalSince(o)) < updateTimeSlack else { return false }
        var same = new
        same.updatedAt = old.updatedAt
        return same == old
    }

    /// Keep the agent's failure (T3's error and when) while its status is failed; clear it otherwise. Returns
    /// whether this is a new failure to tell: none recorded before, or a later one (`failedAt` changed). A stored
    /// failed status without a failure (from before Clawban recorded them) is recorded silently.
    private func recordFailure(_ agent: inout CardAgent, old: CardAgent, snap: T3ThreadSnapshot) async -> Bool {
        guard agent.status == .failed else {
            agent.failure = nil
            agent.failedAt = nil
            return false
        }
        let failureDetail = failureDetail
        let threadID = old.threadID
        let detail = await Task.detached { failureDetail(threadID) }.value
        agent.failure = T3Failures.describe(detail)
        agent.failedAt = detail?.failedAt ?? old.failedAt ?? snap.updatedAt ?? now()
        if old.status == .failed && old.failure == nil { return false }
        return old.failure == nil || agent.failedAt != old.failedAt
    }

    // MARK: Thread titles

    /// How long a New T3 Session waits for T3's generated title before marking whatever title it has.
    nonisolated static let generatedTitleTimeout: TimeInterval = 240

    /// The marked title to rename a pending thread to, or nil to keep waiting: T3's generated title once it
    /// differs from the first-line one, else the current title after the timeout or once the run has ended.
    nonisolated static func pendingTitle(threadTitle: String?, baseline: String?, startedAt: Date, now: Date,
                                         active: Bool, board: String) -> String? {
        guard let raw = threadTitle else { return nil }
        let current = ThreadTitle.stripped(raw)
        guard !current.isEmpty else { return nil }
        let generated = baseline != nil && current != baseline
        let elapsed = now.timeIntervalSince(startedAt)
        let giveUp = elapsed >= generatedTitleTimeout || (!active && elapsed >= 20)
        guard generated || giveUp else { return nil }
        return ThreadTitle.prefixed(current, board: board)
    }

    /// Rename a New T3 Session's thread to `[🦞 board] <title>` once, when its title is ready.
    func retitleIfDue(cardID: UUID) async {
        guard let card = store.card(cardID), let agent = card.agent, agent.titlePrefixed == false,
              let board = store.board(card.boardID),
              let title = Self.pendingTitle(threadTitle: agent.threadTitle, baseline: agent.titleBaseline,
                                            startedAt: agent.startedAt, now: now(), active: agent.status.isActive,
                                            board: board.name) else { return }
        if let last = lastRetitleAttempt[cardID], now().timeIntervalSince(last) < 60 { return }
        guard canRetitle() else {
            // Disconnected from T3 since the start: nothing can rename it, so stop trying.
            var done = agent
            done.titlePrefixed = true
            store.setAgent(done, for: cardID)
            return
        }
        lastRetitleAttempt[cardID] = now()
        do {
            try await retitleThread(agent.threadID, .set(title))
            guard var latest = store.card(cardID)?.agent, latest.threadID == agent.threadID else { return }
            latest.titlePrefixed = true
            latest.threadTitle = title
            store.setAgent(latest, for: cardID)
            lastRetitleAttempt[cardID] = nil
        } catch {
            Self.log.error("Couldn't rename thread \(agent.threadID, privacy: .public): \(error.localizedDescription, privacy: .public)")
        }
    }

    // MARK: Notifications

    /// Tell the user (macOS notifications) and the board's captain about this card's new transitions. Every refresh
    /// feeds the state, so the first one after launch is only the baseline: nothing that happened before is told.
    /// Hands-off cards keep the captain out, but the user is still notified.
    /// A new failure (`newFailure`, see `recordFailure`) is told once, with T3's error and a suggested fix.
    private func notifyChanges(card: Card, agent: CardAgent, newFailure: Bool = false) {
        var events = mateState.observe(cardID: card.id, agent: agent)
        if newFailure {
            let message = agent.failure ?? T3Failures.genericMessage
            events.append(.failed(message: message, fix: T3Failures.suggestedFix(message, branch: agent.branch)))
        }
        for n in MateNotifications.userNotifications(for: events, agent: agent) {
            let body = MateNotifications.cardLabel(card) + (n.detail.map { " — \($0)" } ?? "")
            if agent.effectiveRuntime == .rex, n.id == "input", let rex = agent.rex {
                postRexNotification(n.title, body, "\(n.id)-\(card.id)", card.id, rex.sessionID, rex.blockID)
            } else {
                notify(title: n.title, body: body, id: "\(n.id)-\(card.id)", cardID: card.id,
                       t3Link: n.id == "done" && agent.finishedAwaitingUser ? agent.link : nil)
            }
        }
        guard !events.isEmpty else { return }
        guard let mate = MateNotifications.mateThread(for: card, board: store.board(card.boardID), agent: agent) else {
            // Nobody hears about this card, but an answer to its agent can still settle what the Inbox asks about it.
            if events.contains(where: { if case .answered = $0 { true } else { false } }) {
                answeredAt[agent.threadID] = now()
                tellUserMessaged(card, "(answered the agent's question)", via: agent.effectiveRuntime == .rex ? "Rex" : "T3")
            }
            return
        }
        let asker = takeAsker(for: agent.threadID, events: events, eventsThread: mate)
        var lines: [String] = []
        var prIDs: [UUID] = []
        let eventNonce = MCPFencing.randomNonce()
        for event in events {
            if case .answered = event {
                answeredAt[agent.threadID] = now()
                if agent.effectiveRuntime == .t3 {
                    // The reply is read from the thread, so it reaches the captain a moment later.
                    let read = lastUserReply, threadID = agent.threadID
                    Task { [weak self] in
                        let reply = await read(threadID)
                        guard let self else { return }
                        self.queueForMate(mate, self.answeredLine(card, reply: reply), cardID: card.id)
                    }
                } else {
                    lines.append(answeredLine(card, reply: nil))
                }
            } else if case .prMerged(let pr) = event, isWatched(pr.url, by: mate) {
                continue
            } else if case .needsInput = event, let talker = MateNotifications.talkerThread(for: card, board: store.board(card.boardID)),
                      talker != mate {
                // The agent's question goes to the thread that talks with the user (the captain, not the minion): it
                // asks the user and passes their answer on.
                mateOutbox.enqueue(MateNotifications.fencedLine(for: card, event), for: talker, cardID: card.id)
            } else if let asker = asker, let reply = MateNotifications.replyForAsker(event, nonce: eventNonce) {
                // The captain asked this agent something: its answer goes back to the captain, which promised it to the
                // user. The minion still hears it, told the captain has it.
                mateOutbox.enqueue(MateNotifications.line(for: card, text: reply), for: asker, cardID: card.id)
                var note = ""
                if case .completed = event { note = MateNotifications.askerHasTheReply }
                lines.append(MateNotifications.line(for: card, text: MateNotifications.describe(event, runtime: agent.effectiveRuntime, nonce: eventNonce) + note))
                if let id = prEvents.add(at: now(), threadID: mate, event: event) { prIDs.append(id) }
            } else {
                lines.append(MateNotifications.line(for: card, event, nonce: eventNonce))
                if let id = prEvents.add(at: now(), threadID: mate, event: event) { prIDs.append(id) }
            }
        }
        mateOutbox.enqueue(lines, for: mate, prEventIDs: prIDs, cardID: card.id)
        scheduleMateFlush()
    }

    /// `clawban_send_to_agent` from a coordinator thread (`asker`): when the card's events go to another thread (the
    /// minion, or a mission's mate), the asker is told how the run that follows ends, so the answer to what it asked
    /// on the user's behalf comes back to it rather than stopping at the minion.
    func noteAsked(cardID: UUID, by asker: String) {
        guard let card = store.card(cardID), let agent = card.agent,
              let events = MateNotifications.mateThread(for: card, board: store.board(card.boardID), agent: agent),
              events != asker else { return }
        awaitingReply[agent.threadID] = (asker, now())
    }

    /// The thread waiting on this agent's answer, when one of `events` ends the run it waits on. The wait ends with it.
    private func takeAsker(for agentThread: String, events: [MateEvent], eventsThread: String) -> String? {
        guard let wait = awaitingReply[agentThread], events.contains(where: MateNotifications.endsWaitForReply) else { return nil }
        awaitingReply[agentThread] = nil
        guard now().timeIntervalSince(wait.at) < Self.replyWait, wait.asker != eventsThread else { return nil }
        return wait.asker
    }

    /// Batch handler for `PullRequestCache.onDetailsBatchChanged`: precomputes watched pairs once and wraps
    /// all Rex PR state syncs in a single `store.batch` so launch/refresh bursts stay O(P + B*W) instead of O(P*(C + B*W)).
    func prDetailsBatchChanged(_ changes: [(old: PRDetails?, new: PRDetails)]) {
        HangWatchdog.mark("AgentMonitor.prDetailsBatchChanged")
        let t = now()
        var watchedPairs = Set<String>()
        for b in store.storage.boards {
            for w in b.prWatches { watchedPairs.insert(w.threadID + "|" + w.url) }
        }
        var rexTransitions: [(card: Card, old: CardAgent, agent: CardAgent)] = []
        store.batch {
            for (old, new) in changes {
                prChangedAt[new.url] = t
                if !PRTransition.isReady(new) { readySince[new.url] = nil }
                readyAnnounced.saw(new)
                let card = store.cardWithPR(new.url)
                updateLoopGuardForPR(new, card: card, at: t)
                let freshCard = card.flatMap { store.card($0.id) } ?? card
                reportPRChanges(old: old, new: new, card: freshCard, watchedPairs: watchedPairs)
                rexTransitions.append(contentsOf: syncRexPRState(from: new, notifyImmediately: false))
                guard let transition = PRTransition.between(old: old, new: new, baseline: startupPRs.contains(new.url)),
                      let card = freshCard, let agent = card.agent else { continue }
                let ref = agent.pullRequests.first { $0.url == new.url } ?? PullRequestRef(number: new.number, url: new.url)
                let event: MateEvent
                switch transition {
                case .ready:
                    if readySince[new.url] == nil { readySince[new.url] = t }
                    continue
                case .checksFailing:
                    event = .prChecksFailing(ref, title: new.title)
                }
                guard let mate = MateNotifications.mateThread(for: card, board: store.board(card.boardID), agent: agent),
                      !watchedPairs.contains(mate + "|" + new.url) else { continue }
                queueForMate(mate, MateNotifications.fencedLine(for: card, event), event: event, cardID: card.id)
            }
        }
        for item in rexTransitions {
            transitions(card: item.card, old: item.old, new: item.agent)
            notifyChanges(card: store.card(item.card.id) ?? item.card, agent: item.agent)
        }
    }

    /// GitHub's view of a PR changed: sync authoritative PR state back onto Rex `CardAgent.pullRequests`,
    /// tell the user when it turns green and ready for review, and the captain when it does or when its checks start failing.
    /// Hands-off cards keep the captain out, but the user is still told.
    func prDetailsChanged(old: PRDetails?, new: PRDetails) {
        HangWatchdog.mark("AgentMonitor.prDetailsChanged")
        let t = now()
        prChangedAt[new.url] = t
        if !PRTransition.isReady(new) { readySince[new.url] = nil }
        readyAnnounced.saw(new)
        let card = store.cardWithPR(new.url)
        updateLoopGuardForPR(new, card: card, at: t)
        let freshCard = card.flatMap { store.card($0.id) } ?? card
        reportPRChanges(old: old, new: new, card: freshCard, watchedPairs: nil)
        _ = syncRexPRState(from: new, notifyImmediately: true)
        guard let transition = PRTransition.between(old: old, new: new, baseline: startupPRs.contains(new.url)),
              let card = freshCard, let agent = card.agent else { return }
        let ref = agent.pullRequests.first { $0.url == new.url } ?? PullRequestRef(number: new.number, url: new.url)
        let event: MateEvent
        switch transition {
        case .ready:
            if readySince[new.url] == nil { readySince[new.url] = now() }
            return
        case .checksFailing:
            event = .prChecksFailing(ref, title: new.title)
        }
        guard let mate = MateNotifications.mateThread(for: card, board: store.board(card.boardID), agent: agent),
              !isWatched(new.url, by: mate) else { return }
        queueForMate(mate, MateNotifications.fencedLine(for: card, event), event: event, cardID: card.id)
    }

    /// Syncs authoritative GitHub `PRDetails.state` (`open`/`merged`/`closed`) onto Rex `CardAgent.pullRequests`
    /// so `allPRsDone` and auto-move to Done fire immediately on PR merge (REQ-9). T3 cards are untouched (D1).
    @discardableResult
    private func syncRexPRState(from details: PRDetails, notifyImmediately: Bool) -> [(card: Card, old: CardAgent, agent: CardAgent)] {
        let normalized = details.state.lowercased()
        guard normalized == "open" || normalized == "merged" || normalized == "closed" else { return [] }
        var updated: [(card: Card, old: CardAgent, agent: CardAgent)] = []
        for card in store.cardsWithPR(details.url) {
            guard var agent = card.agent, agent.effectiveRuntime == .rex else { continue }
            var changed = false
            for idx in agent.pullRequests.indices where agent.pullRequests[idx].url == details.url {
                if agent.pullRequests[idx].state?.lowercased() != normalized {
                    agent.pullRequests[idx].state = normalized
                    changed = true
                }
            }
            guard changed else { continue }
            let old = card.agent!
            store.setAgent(agent, for: card.id)
            if notifyImmediately {
                transitions(card: card, old: old, new: agent)
                notifyChanges(card: store.card(card.id) ?? card, agent: agent)
            } else {
                updated.append((card, old, agent))
            }
        }
        return updated
    }

    /// Whether `thread` watches this PR itself (`clawban_watch_pr`): then it hears about it from the watch, not twice.
    func isWatched(_ url: String, by thread: String) -> Bool {
        store.storage.boards.contains { $0.prWatches.contains { $0.url == url && $0.threadID == thread } }
    }

    /// Review, queue, merge and close changes GitHub reports go to the board's minion (or captain) when the card's
    /// agent isn't watching the PR; a watching agent sees them itself and its finish is told as usual. A merge is
    /// told whether or not it watches, once, whichever of GitHub and T3 reports it first.
    private func reportPRChanges(old: PRDetails?, new: PRDetails, card: Card?, watchedPairs: Set<String>?) {
        let set = PRChange.between(old: old, new: new)
        guard set.merged || !set.changes.isEmpty,
              let card,
              let agent = card.agent,
              let mate = MateNotifications.mateThread(for: card, board: store.board(card.boardID), agent: agent) else { return }
        let watched = watchedPairs?.contains(mate + "|" + new.url) ?? isWatched(new.url, by: mate)
        guard !watched else { return }
        let ref = agent.pullRequests.first { $0.url == new.url } ?? PullRequestRef(number: new.number, url: new.url)
        if set.merged {
            if mateState.claimMerged(cardID: card.id, threadID: agent.threadID, number: ref.number) {
                queueForMate(mate, MateNotifications.fencedLine(for: card, .prMerged(ref)), event: .prMerged(ref), cardID: card.id)
            }
            return
        }
        guard !PRChange.isWatched(ref.number, by: agent) else { return }
        for change in set.changes {
            let event = MateEvent.prChanged(ref, title: new.title, change)
            queueForMate(mate, MateNotifications.fencedLine(for: card, event), event: event, cardID: card.id)
        }
    }

    /// Messages the user typed to a card's agent themselves (in T3, not through the captain or minion) go to the board's
    /// minion (or captain), so it isn't working blind around them. Answers to an agent's question are told as `.answered`.
    func reportUserMessages() async {
        // Precompute open-ask card IDs per board once in O(totalInbox) instead of scanning inbox per agent card.
        var openAskCardsByBoard: [UUID: Set<UUID>] = [:]
        for b in store.storage.boards {
            guard let items = b.inbox, !items.isEmpty else { continue }
            var set = Set<UUID>()
            for item in items where item.isOpenAsk {
                if let cid = item.linkedCardID { set.insert(cid) }
            }
            if !set.isEmpty { openAskCardsByBoard[b.id] = set }
        }
        var targets: [String: Card] = [:]
        for card in store.cardsWithAgents {
            guard let agent = card.agent, agent.effectiveRuntime == .t3 else { continue }
            let board = store.boardIndex(for: card.boardID).map { store.storage.boards[$0] }
            // Cards whose agent nobody is told about are still read when the Inbox asks something about them
            // or when a per-card loop circuit breaker is tracking bounces on the card.
            guard MateNotifications.mateThread(for: card, board: board, agent: agent) != nil
                    || openAskCardsByBoard[card.boardID]?.contains(card.id) == true
                    || agent.loopState != nil else { continue }
            targets[agent.threadID] = card
        }
        guard !targets.isEmpty else { return }
        let read = userMessages, ids = Array(targets.keys)
        let latest = await Task.detached { read(ids) }.value
        let fresh = T3UserMessages.newMessages(latest: latest, seen: &seenUserMessage)
        let at = now()
        for (thread, message) in fresh.sorted(by: { $0.key < $1.key }) {
            guard let target = targets[thread] else { continue }
            if let answered = answeredAt[thread], at.timeIntervalSince(answered) < 120 { continue }
            CardLoopGuard.reset(cardID: target.id, in: store, reason: "Human replied in T3", at: at)
            tellUserMessaged(store.card(target.id) ?? target, message.text, via: "T3")
        }
    }

    // MARK: Per-card loop circuit breaker

    /// Records a distinct failed agent run into `CardLoopGuard`. Repeated polls of the same failure keep
    /// the same `failedAt` timestamp and normalized signature, so they deduplicate to 1.
    func recordAgentFailureLoop(cardID: UUID, agent: CardAgent, at date: Date) {
        guard agent.status == .failed, !agent.isSettled else { return }
        let runID: String
        if let timestamp = agent.failedAt ?? agent.updatedAt {
            runID = "agent:\(agent.threadID)|\(Int(timestamp.timeIntervalSince1970))"
        } else {
            runID = "agent:\(agent.threadID)|unknown"
        }
        let failureText = agent.failure ?? T3Failures.genericMessage
        CardLoopGuard.recordFailure(
            cardID: cardID,
            runOrHeadID: runID,
            failureText: failureText,
            defaultKind: .steerLoop,
            summary: T3Failures.summary(agent.failure),
            in: store,
            now: date
        )
    }

    /// Updates `CardLoopGuard` from a PR's latest check rollup state:
    /// - `PRChecks.passing` resets the loop cleanly (independent of draft/review readiness in `PRTransition.isReady`),
    ///   provided no other open PR on the card is currently failing.
    /// - `PRChecks.failing` records a distinct attempt keyed by `(prURL, headSHA)`, so repeated polls of the
    ///   same failing commit count once while 3 distinct failing commits auto-pause automated steering.
    private func updateLoopGuardForPR(_ new: PRDetails, card: Card?, at date: Date) {
        guard let card, let agent = card.agent else { return }
        let state = new.state.lowercased()
        guard state == "open" else {
            if state == "merged", agent.loopState?.kind == .ciLoop {
                CardLoopGuard.reset(cardID: card.id, in: store, reason: "PR #\(new.number) merged", at: date)
            }
            return
        }
        switch new.checks {
        case .passing:
            let anotherOpenPRFailing = agent.pullRequests.contains { ref in
                ref.url != new.url && PRLogic.isFailing(ref, prs.details(ref.url))
            }
            if !anotherOpenPRFailing, agent.loopState != nil {
                CardLoopGuard.reset(cardID: card.id, in: store, reason: "PR #\(new.number) checks passing", at: date)
            }
        case .failing:
            let headID = new.headSHA.flatMap { $0.isEmpty ? nil : $0 }
                ?? new.headRefName.flatMap { $0.isEmpty ? nil : $0 }
                ?? "pr-\(new.number)"
            let runOrHeadID = "pr:\(new.url)|\(headID)"
            let shortSHA = new.headSHA.map { " (\($0.prefix(7)))" } ?? ""
            let summary = "PR #\(new.number) checks failing\(shortSHA)"
            let failureText = "PR #\(new.number) CI checks failing: \(new.title)"
            CardLoopGuard.recordFailure(
                cardID: card.id,
                runOrHeadID: runOrHeadID,
                failureText: failureText,
                defaultKind: .ciLoop,
                summary: summary,
                in: store,
                now: date
            )
        case .pending, .none:
            break
        }
    }

    private func announceReady(card: Card, ref: PullRequestRef, details: PRDetails) -> MateEvent {
        let n = MateNotifications.readyNotification(card: card, pr: ref, title: details.title)
        notify(title: n.title, body: n.body, id: "ready-\(card.id)", cardID: card.id)
        return .prReady(ref, title: details.title)
    }

    /// Announce the PRs that have stayed ready long enough, once their agent has stopped working. Run every poll.
    func announceSettledReady() {
        guard !readySince.isEmpty else { return }
        let at = now()
        for (url, since) in readySince where at.timeIntervalSince(since) >= readySettle {
            guard let card = store.cardWithPR(url),
                  let agent = card.agent else { readySince[url] = nil; continue }
            guard !agent.isWorking else { continue }
            readySince[url] = nil
            guard let d = prs.details(url), PRTransition.isReady(d), readyAnnounced.claim(url) else { continue }
            let ref = agent.pullRequests.first { $0.url == url } ?? PullRequestRef(number: d.number, url: url)
            let event = announceReady(card: card, ref: ref, details: d)
            if let mate = MateNotifications.mateThread(for: card, board: store.board(card.boardID), agent: agent),
               !isWatched(url, by: mate) {
                queueForMate(mate, MateNotifications.fencedLine(for: card, event), event: event, cardID: card.id)
            }
        }
    }

    /// Tell each watcher what changed on the PRs it watches (`clawban_watch_pr`), once the change has settled and,
    /// for the board's captain, its chat is quiet (`PRWatches.isDue`). One message per thread. Watches end when their PR
    /// merges or closes (once told), expire after `PRWatches.expiry`, and drop when their thread is no longer the
    /// board's captain or minion. A state that isn't news (a review going back to pending) is recorded silently.
    func deliverWatchedPRs() async {
        let t = now()
        var due: [String: [(boardID: UUID, watch: PRWatch, snapshot: PRWatchSnapshot, line: String)]] = [:]
        var lullCache: [String: Bool] = [:]
        let read = latestRun
        var rexCoords: [String: MateLink] = [:]
        var mateThreads = Set<String>()
        for b in store.storage.boards {
            if let m = b.mate {
                mateThreads.insert(m.threadID)
                if m.effectiveRuntime == .rex { rexCoords[m.threadID] = m }
            }
            if let m = b.minion, m.effectiveRuntime == .rex { rexCoords[m.threadID] = m }
            for mission in b.allMissions {
                if let m = mission.mate {
                    if mission.isOpen { mateThreads.insert(m.threadID) }
                    if m.effectiveRuntime == .rex { rexCoords[m.threadID] = m }
                }
            }
        }
        var silentUpdates: [(boardID: UUID, url: String, threadID: String, snap: PRWatchSnapshot)] = []
        var staleByBoard: [(boardID: UUID, keys: Set<String>)] = []
        var threadNonces: [String: String] = [:]

        for board in store.storage.boards where !board.prWatches.isEmpty {
            let coordSet = Set(board.coordinatorThreadIDs)
            var staleKeys = Set<String>()
            for w in board.prWatches {
                if board.isCompleted || !coordSet.contains(w.threadID) || t.timeIntervalSince(w.since) > PRWatches.expiry {
                    staleKeys.insert(w.threadID + "|" + w.url)
                }
            }
            if !staleKeys.isEmpty { staleByBoard.append((board.id, staleKeys)) }
            for watch in board.prWatches {
                let key = watch.threadID + "|" + watch.url
                guard !staleKeys.contains(key), !watchSending.contains(key), let d = prs.details(watch.url) else { continue }
                let linkedCardID = watch.cardID ?? store.cardWithPR(watch.url)?.id
                if let linkedCardID, !CardAutomationGate.allows(.prWatch, cardID: linkedCardID, in: store) {
                    if loggedBlockedWatchKeys.insert(key).inserted, let card = store.card(linkedCardID) {
                        CardAutomationGate.logSuppressed(.prWatch, card: card, boardName: board.name, detail: "PR #\(watch.number)")
                    }
                    continue
                }
                loggedBlockedWatchKeys.remove(key)
                if let f = watchFailedAt[key], t.timeIntervalSince(f) < PRWatches.retry { continue }
                let snap = PRWatchSnapshot(d)
                guard snap != watch.lastReported else { continue }
                let changes = PRWatches.changes(from: watch.lastReported, to: snap)
                guard !changes.isEmpty else {
                    silentUpdates.append((board.id, watch.url, watch.threadID, snap))
                    continue
                }
                let toMate = board.mate?.threadID == watch.threadID || board.mission(withMateThread: watch.threadID) != nil
                let isRexWatcher = rexCoords[watch.threadID] != nil
                var lull = true
                if toMate && !isRexWatcher {
                    if let cached = lullCache[watch.threadID] { lull = cached } else {
                        let thread = watch.threadID
                        let run = await Task.detached { read(thread) }.value
                        lull = run.map { InboxActions.isLull($0, now: t) } ?? true
                        lullCache[watch.threadID] = lull
                    }
                }
                guard PRWatches.isDue(final: snap.isFinal, changedAt: prChangedAt[watch.url], now: t, toMate: toMate, lull: lull) else { continue }
                let nonce = threadNonces[watch.threadID] ?? {
                    let generated = MCPFencing.randomNonce()
                    threadNonces[watch.threadID] = generated
                    return generated
                }()
                due[watch.threadID, default: []].append((board.id, watch, snap,
                                                         PRWatches.line(watch, title: d.title, changes: changes, now: snap, nonce: nonce)))
            }
        }
        if !staleByBoard.isEmpty || !silentUpdates.isEmpty {
            store.batch {
                for (boardID, keys) in staleByBoard {
                    store.updatePRWatches(boardID: boardID) { list in
                        list.removeAll { keys.contains($0.threadID + "|" + $0.url) }
                    }
                }
                for u in silentUpdates {
                    store.updatePRWatches(boardID: u.boardID) { list in
                        if let i = list.firstIndex(where: { $0.url == u.url && $0.threadID == u.threadID }) {
                            list[i].lastReported = u.snap
                        }
                    }
                }
            }
        }
        guard !due.isEmpty else { return }
        let send = sendToThread
        let rexRuntime = runtimes.runtime(for: .rex) as? RexRuntime
        for (thread, rawItems) in due.sorted(by: { $0.key < $1.key }) {
            // Re-check hands-off gate right before delivery (hands-off could have flipped during lull checks).
            let items = rawItems.filter { item in
                let linkedCardID = item.watch.cardID ?? store.cardWithPR(item.watch.url)?.id
                return CardAutomationGate.allows(.prWatch, cardID: linkedCardID, in: store)
            }
            guard !items.isEmpty else { continue }
            let keys = items.map { thread + "|" + $0.watch.url }
            watchSending.formUnion(keys)
            let toMate = mateThreads.contains(thread)
            let message = PRWatches.message(lines: items.map(\.line), toMate: toMate, anyFinal: items.contains { $0.snapshot.isFinal })
            let ok: Bool
            if let rexLink = rexCoords[thread] {
                if let rexRuntime {
                    do {
                        // External PR titles are already fenced at the field level in `PRWatches.line`,
                        // keeping Clawban's own instructions outside untrusted tags with zero double-framing.
                        try await rexRuntime.sendToCoordinator(rexLink, message: message, automated: true)
                        ok = true
                    } catch {
                        Self.log.error("Deferred/blocked Rex watched-PR update for \(thread, privacy: .public): \(error.localizedDescription, privacy: .public)")
                        ok = false
                    }
                } else {
                    ok = false
                }
            } else {
                guard canMessageThreads() else {
                    watchSending.subtract(keys)
                    continue
                }
                do {
                    try await send(thread, message)
                    ok = true
                } catch {
                    Self.log.error("Couldn't tell \(thread, privacy: .public) about watched PRs: \(error.localizedDescription, privacy: .public)")
                    ok = false
                }
            }
            watchSending.subtract(keys)
            for item in items {
                prEvents.add(at: now(), threadID: thread, number: item.watch.number,
                             what: PRWatches.changes(from: item.watch.lastReported, to: item.snapshot).map(\.text).joined(separator: ", "),
                             via: .watch, outcome: ok ? .delivered : .failed)
            }
            if ok {
                store.batch {
                    for (item, key) in zip(items, keys) {
                        watchFailedAt[key] = nil
                        store.updatePRWatches(boardID: item.boardID) { list in
                            guard let i = list.firstIndex(where: { $0.url == item.watch.url && $0.threadID == thread }) else { return }
                            if item.snapshot.isFinal { list.remove(at: i) } else { list[i].lastReported = item.snapshot }
                        }
                    }
                }
            } else {
                for key in keys { watchFailedAt[key] = now() }
            }
        }
    }

    /// Missions in Build: tell the board's captain once when a stage's PR is up (a checkpoint), once when a stage has merged and
    /// the next can start, and once when every stage has merged (the mission moves to Checks). Reads the cards' own agent and column
    /// state, so it needs no GitHub calls of its own. A send that fails is tried again on the next poll. First, a stage's proof is
    /// taken from its PR description's Proof section when the poll has read one (`AppStore.captureStageProofs`).
    func deliverMissionBuildNotes() async {
        for snapshot in store.storage.boards where !snapshot.isCompleted && snapshot.allMissions.contains(where: { $0.phase == .build }) {
            store.captureStageProofs(boardID: snapshot.id, details: { [prs] in prs.details($0) }, now: now())
            let board = store.board(snapshot.id) ?? snapshot
            let byID = store.activeCardMap(in: board.id)
            let doneCols = store.doneColumnIDs(for: board.id)
            for note in Missions.buildNotes(board: board, cardsByID: byID, doneColumns: doneCols,
                                            startingCardIDs: startingCardIDs,
                                            details: { [prs] in prs.details($0) }) {
                // The mission's own mate when it has one; missions from before mission mates stay with the board's captain.
                guard let mate = board.mateLink(forMission: note.missionID) else { continue }
                let key = "\(note.missionID)|\(note.kind)"
                guard missionNotesSending.insert(key).inserted else { continue }
                defer { missionNotesSending.remove(key) }
                do { try await sendToCoordinator(mate, note.message) } catch {
                    Self.log.error("Couldn't tell the captain about a mission stage: \(error.localizedDescription, privacy: .public)")
                    continue
                }
                // Revalidate live mission phase/stage/question state after the async send in case the mission changed
                // (e.g. cancelled, replanned, or edited) while the send was in flight.
                guard let liveMission = store.board(board.id)?.allMissions.first(where: { $0.id == note.missionID }),
                      liveMission.phase == .build else { continue }
                let stillValid: Bool = switch note.kind {
                case .checkpoint(let stageID), .merged(let stageID):
                    liveMission.stages.contains(where: { $0.id == stageID })
                case .allMerged:
                    liveMission.questions.isEmpty
                }
                guard stillValid else { continue }
                if let userNote = note.userNote, liveMission.questions.isEmpty {
                    // The build now waits on the user: say so where they'll see it, not only in the captain's reply.
                    missionNotifier("Continue \"\(MateNotifications.oneLine(liveMission.title, limit: 60))\"?", userNote,
                                    "mission-continue-\(note.missionID.uuidString)|\(note.kind)", .mission(note.missionID))
                }
                store.updateMissions(boardID: board.id) { list in
                    guard let i = list.firstIndex(where: { $0.id == note.missionID }), list[i].phase == .build else { return }
                    switch note.kind {
                    case .checkpoint(let stageID):
                        guard let k = list[i].stages.firstIndex(where: { $0.id == stageID }) else { return }
                        list[i].stages[k].checkpointAt = list[i].stages[k].checkpointAt ?? now()
                    case .merged(let stageID):
                        guard let k = list[i].stages.firstIndex(where: { $0.id == stageID }) else { return }
                        list[i].stages[k].mergedNoteAt = list[i].stages[k].mergedNoteAt ?? now()
                        list[i].stages[k].checkpointAt = list[i].stages[k].checkpointAt ?? now()
                    case .allMerged:
                        guard list[i].questions.isEmpty else { return }
                        list[i].phase = .checks
                        list[i].checks = MissionCheckKind.allCases.map { MissionCheck(kind: $0) }
                        list[i].checkRequestedAt = nil
                    }
                    list[i].updatedAt = now()
                }
            }
        }
        await deliverMissionChecks()
    }

    /// Missions in Checks whose request hasn't gone out: ask the board's minion (else the captain) once to run both closing checks,
    /// and mark them running. A send that fails is tried again on the next poll, so the request is never sent twice.
    func deliverMissionChecks() async {
        for board in store.storage.boards where !board.isCompleted && board.allMissions.contains(where: { $0.phase == .checks && $0.checkRequestedAt == nil }) {
            let toMinion = board.minion != nil
            for m in board.allMissions where m.phase == .checks && m.checkRequestedAt == nil {
                // The minion runs the checks when there is one; else the mission's own mate (or the board's captain).
                guard let target = board.minion ?? board.mateLink(for: m) else { continue }
                let key = "\(m.id)|checks"
                guard missionNotesSending.insert(key).inserted else { continue }
                defer { missionNotesSending.remove(key) }
                let text = Missions.checkRequest(m, cards: store.cards(in: board.id), toMinion: toMinion)
                do { try await sendToCoordinator(target, text) } catch {
                    Self.log.error("Couldn't ask for the closing checks: \(error.localizedDescription, privacy: .public)")
                    continue
                }
                store.updateMissions(boardID: board.id) { list in
                    guard let i = list.firstIndex(where: { $0.id == m.id }), list[i].phase == .checks else { return }
                    list[i].ensureChecks()
                    // Only checks still waiting: a result recorded while the send was in flight stays.
                    for k in list[i].checks.indices where list[i].checks[k].state == .pending {
                        list[i].checks[k] = MissionCheck(kind: list[i].checks[k].kind, state: .running, by: toMinion ? "minion" : "mate")
                    }
                    list[i].checkRequestedAt = now()
                    list[i].updatedAt = now()
                }
            }
        }
    }

    /// Queue `line` for `mate`; `event`, when it's about a PR, is also recorded in `prEvents`.
    /// `cardID` binds the line to its card so toggling hands-off ON can suppress ONLY that card's queued messages.
    func queueForMate(_ mate: String, _ line: String, event: MateEvent? = nil, cardID: UUID? = nil) {
        if let cardID, !CardAutomationGate.allows(.mateEvent, cardID: cardID, in: store) { return }
        let prID = event.flatMap { prEvents.add(at: now(), threadID: mate, event: $0) }
        mateOutbox.enqueue(line, for: mate, prEventIDs: prID.map { [$0] } ?? [], cardID: cardID)
        scheduleMateFlush()
    }

    private func scheduleMateFlush() {
        guard mateFlush == nil, mateOutbox.hasPending else { return }
        let delay = mateBatchDelay
        mateFlush = Task { [weak self] in
            try? await Task.sleep(for: delay)
            self?.flushMateOutbox()
        }
    }

    /// Resolves a board's Rex coordinator (`MateLink`) for a given `threadID`, if any.
    private func rexCoordinator(for threadID: String) -> MateLink? {
        for board in store.boards {
            if let m = board.mate, m.threadID == threadID, m.effectiveRuntime == .rex { return m }
            if let m = board.minion, m.threadID == threadID, m.effectiveRuntime == .rex { return m }
            for mission in board.allMissions {
                if let m = mission.mate, m.threadID == threadID, m.effectiveRuntime == .rex { return m }
            }
        }
        return nil
    }

    /// Sends `message` to a coordinator: a T3 thread through `sendToThread`, a Rex pane as an automated message.
    /// Untrusted external fields are fenced at the field level where messages are built (`InboxActions`, `Missions`,
    /// `PRWatches`, `MateNotifications`), so Clawban's own directives stay outside untrusted tags with no double-wrapping.
    func sendToCoordinator(_ link: MateLink, _ message: String) async throws {
        guard link.effectiveRuntime == .rex else { return try await sendToThread(link.threadID, message) }
        if let custom = sendToRexCoordinator { return try await custom(link, message) }
        guard let rexRuntime = runtimes.runtime(for: .rex) as? RexRuntime else {
            throw T3Error(message: "Rex runtime is not enabled.")
        }
        try await rexRuntime.sendToCoordinator(link, message: message, automated: true)
    }

    // MARK: Finished missions' mates

    /// Settles (T3) or stops (Rex) the captain of each mission that ended (done or cancelled) at least
    /// `missionMateSettleDelay` ago, once nothing is queued for it, and marks the link settled so events go back to
    /// the board's captain. A failed settle is tried again on a later poll.
    func settleFinishedMissionMates() async {
        let t = now()
        for board in store.boards {
            for m in board.allMissions where !m.isOpen {
                guard let link = m.mate, !link.isSettled, t.timeIntervalSince(m.updatedAt) >= missionMateSettleDelay,
                      !mateOutbox.hasLive(for: link.threadID) else { continue }
                if link.effectiveRuntime == .rex {
                    (runtimes.runtime(for: .rex) as? RexRuntime)?.revokeCoordinator(link)
                } else {
                    guard canSettle() else { continue }
                    do { try await settleThread(link.threadID, true) } catch {
                        Self.log.error("Couldn't settle mission mate \(link.threadID, privacy: .public): \(error.localizedDescription, privacy: .public)")
                        continue
                    }
                }
                // Its dead letters go with it: nothing can be sent to a settled thread.
                prEvents.set(mateOutbox.drop(threadID: link.threadID), .dropped)
                syncDeadLetters()
                var done = link
                done.settled = true
                store.setMissionMate(done, missionID: m.id, boardID: board.id)
            }
        }
    }

    /// Send what's due, one message per coordinator thread: the lines queued since the last flush, and the batches
    /// whose earlier send failed and whose wait is over (`CoordinatorOutbox`). Sends run on their own so polling never
    /// waits on them. A failed send is never dropped: its batch waits and is sent again, up to
    /// `CoordinatorOutbox.maxAttempts` times, then is kept as a dead letter (`coordinatorDeadLetters`).
    /// Rex coordinator sends route through `RexRuntime.sendToCoordinator(..., automated: true)` which fails closed
    /// unless a present, fresh Tier 1 hook confirms `state != .waiting` (and `.completed` on `agy`).
    func flushMateOutbox() {
        mateFlush = nil
        dropOrphanedBatches()
        let batches = mateOutbox.takeDue(now: now())
        let send = sendToThread
        let rexRuntime = runtimes.runtime(for: .rex) as? RexRuntime
        // T3 down or restarting: hold T3 batches back instead of spending their attempts on sends that can't work.
        let t3Open = outboxT3Gate?() ?? (t3Reachable != false)
        for batch in batches {
            let liveLines: [String]
            if let cardIDs = batch.lineCardIDs {
                let aligned = CoordinatorOutbox.alignedCardIDs(cardIDs, count: batch.lines.count)
                liveLines = zip(batch.lines, aligned).compactMap { line, cid in
                    CardAutomationGate.allows(.mateEvent, cardID: cid, in: store) ? line : nil
                }
            } else {
                liveLines = batch.lines
            }
            guard !liveLines.isEmpty else {
                mateOutbox.succeeded(batch.id)
                prEvents.set(batch.prEventIDs, .dropped)
                continue
            }
            var message = MateNotifications.message(lines: liveLines)
            // A send that failed (a 60s timeout, say) may still have arrived: say so, so nothing is acted on twice.
            if batch.failedSends > 0 { message = CoordinatorOutbox.retriedNote + "\n" + message }
            let thread = batch.threadID, id = batch.id
            if let rexLink = rexCoordinator(for: thread) {
                guard let rexRuntime else { settleBatch(id, .failed("Rex runtime is not enabled.")); continue }
                prEvents.set(batch.prEventIDs, .sending)
                Task.detached { [weak self] in
                    do {
                        // External prose is already fenced at the field level in each line; send without whole-message wrap.
                        try await rexRuntime.sendToCoordinator(rexLink, message: message, automated: true)
                        await self?.settleBatch(id, .delivered)
                    } catch RexClient.ClientError.automatedSendBlocked(let reason) {
                        // The pane is busy, waits on the user or has no fresh hook state: nothing was sent.
                        await self?.settleBatch(id, .deferred(reason))
                    } catch {
                        Self.log.error("Rex captain update failed for \(thread, privacy: .public): \(error.localizedDescription, privacy: .public)")
                        await self?.settleBatch(id, .failed(error.localizedDescription))
                    }
                }
            } else {
                guard t3Open else { settleBatch(id, .deferred("T3 isn't reachable")); continue }
                prEvents.set(batch.prEventIDs, .sending)
                Task.detached { [weak self] in
                    do {
                        try await send(thread, message)
                        await self?.settleBatch(id, .delivered)
                    } catch {
                        Self.log.error("Couldn't notify captain thread \(thread, privacy: .public): \(error.localizedDescription, privacy: .public)")
                        await self?.settleBatch(id, .failed(error.localizedDescription))
                    }
                }
            }
        }
    }

    /// How one send of an outbox batch ended.
    enum SendOutcome {
        case delivered
        /// The send was tried and failed: costs the batch an attempt.
        case failed(String)
        /// Nothing was sent, because the thread can't take a message now: costs no attempt.
        case deferred(String)
    }

    /// Records how the send of batch `id` went. A failed batch waits for its next attempt or becomes a dead letter;
    /// a deferred one waits `CoordinatorOutbox.deferDelay` and keeps its attempts.
    private func settleBatch(_ id: UUID, _ outcome: SendOutcome) {
        guard let batch = mateOutbox.inFlight.first(where: { $0.id == id }) else { return }
        switch outcome {
        case .delivered:
            mateOutbox.succeeded(id)
            prEvents.set(batch.prEventIDs, .delivered)
            // Lines queued for this thread while the send was in flight waited for it.
            scheduleMateFlush()
        case .deferred(let reason):
            prEvents.set(batch.prEventIDs, .queued)
            mateOutbox.deferred(id, reason: reason, now: now())
            scheduleMateRetry()
        case .failed(let error):
            prEvents.set(batch.prEventIDs, .failed)
            switch mateOutbox.failed(id, error: error, now: now()) {
            case .retry: scheduleMateRetry()
            case .deadLettered:
                Self.log.error("Gave up sending to \(batch.threadID, privacy: .public) after \(CoordinatorOutbox.maxAttempts) attempts; kept as a dead letter")
                syncDeadLetters()
                // Lines queued behind it go out on their own.
                scheduleMateFlush()
            case .gone: break
            }
        }
    }

    /// Drops what waits for a thread that is no longer any board's captain, minion or mission mate (the user picked
    /// another thread, removed the coordinator, or deleted the board): nothing reads that thread for this board any
    /// more, and its dead letters would belong to no board, so no pill would ever show them.
    private func dropOrphanedBatches() {
        let threads = mateOutbox.threadIDs
        guard !threads.isEmpty else { return }
        var known: Set<String> = []
        for board in store.storage.boards { known.formUnion(board.coordinatorRoles.keys) }
        for thread in threads where !known.contains(thread) {
            Self.log.notice("Dropping the outbox of \(thread, privacy: .public): it is no longer a coordinator thread")
            prEvents.set(mateOutbox.drop(threadID: thread), .dropped)
        }
        syncDeadLetters()
    }

    /// Sleeps until the earliest failed batch may be sent again, then flushes.
    private func scheduleMateRetry() {
        mateRetry?.cancel()
        mateRetry = nil
        guard let at = mateOutbox.nextRetryAt else { return }
        let delay = max(0, at.timeIntervalSince(now()))
        mateRetry = Task { [weak self] in
            try? await Task.sleep(for: .seconds(delay))
            guard !Task.isCancelled, let self else { return }
            self.flushMateOutbox()
            self.scheduleMateRetry()
        }
    }

    private func syncDeadLetters() {
        guard coordinatorDeadLetters != mateOutbox.deadLetters else { return }
        coordinatorDeadLetters = mateOutbox.deadLetters
        refreshObligations()
    }

    /// Works out every board's open obligations again and publishes them when they changed. Called on each poll
    /// (items stall by the clock), when a dead letter appears or goes, and after the pill's actions. Reads only
    /// what's in memory: the store, the dead letters and the captain runs the digest loop already read.
    func refreshObligations() {
        let t = now()
        var next: [UUID: [CoordinatorObligations.Obligation]] = [:]
        for board in store.storage.boards {
            let open = obligations(for: board, at: t)
            if !open.isEmpty { next[board.id] = open }
        }
        if next != obligationsByBoard { obligationsByBoard = next }
    }

    // MARK: Coordinator obligations

    /// What this board's coordinators are still owed (`CoordinatorObligations`): dead-lettered sends, inbox items
    /// the captain hasn't triaged, mission decisions nobody answered. Derived each time from live state.
    func obligations(for board: Board, at t: Date? = nil) -> [CoordinatorObligations.Obligation] {
        CoordinatorObligations.open(board: board, deadLetters: coordinatorDeadLetters,
                                    mateRun: mateRuns[board.id], now: t ?? now())
    }

    /// Retry outbox: sends this board's dead letters again, with a fresh set of attempts. Returns how many batches
    /// went back in line.
    @discardableResult
    func retryDeadLetters(boardID: UUID) -> Int {
        guard let board = store.board(boardID) else { return 0 }
        let revived = mateOutbox.retryDeadLetters(for: Set(board.coordinatorRoles.keys), now: now())
        guard revived > 0 else { return 0 }
        syncDeadLetters()
        flushMateOutbox()
        return revived
    }

    /// Re-send inbox digest: sends the captain the open items it hasn't finished triaging, now, without waiting for a
    /// lull, and restarts their triage clock. Never notifies the user: an item still notifies only once the captain
    /// has reviewed it (`InboxActions.shouldNotify`). Returns an error message when the send failed.
    /// `only`: send just these items. `automatic`: Clawban is sending on its own (`resendAfterFailedTriage`).
    @discardableResult
    func resendInboxDigest(boardID: UUID, only: Set<String>? = nil, automatic: Bool = false) async -> String? {
        guard let board = store.board(boardID), let mate = board.mate else { return "This board has no captain." }
        let items = board.openInbox.filter { board.isPendingMateReview($0) && (only?.contains($0.id) ?? true) }
        guard !items.isEmpty else { return nil }
        digestAttempts[boardID] = now()
        let message = InboxActions.digestMessage(items, boardID: boardID, cards: store.cards(in: boardID), resend: true)
        do { try await sendToCoordinator(mate, message) } catch {
            Self.log.error("Couldn't re-send the inbox digest to \(mate.threadID, privacy: .public): \(error.localizedDescription, privacy: .public)")
            return error.localizedDescription
        }
        store.markInboxDigested(Set(items.map(\.id)), boardID: boardID, at: now(), again: true, automatic: automatic)
        refreshObligations()
        return nil
    }

    /// The captain's run ended badly (failed, cancelled, interrupted) after it got these items, so its review won't
    /// come on its own: sends them to it one more time. At most once per item (`InboxItem.autoResentAt`); after
    /// that a failed triage stays in the obligations pill for the user. A send that fails is tried again on the
    /// next check, `InboxActions.digestSpacing` apart. Never notifies the user: `InboxActions.shouldNotify` still
    /// waits for the captain's review.
    private func resendAfterFailedTriage(_ due: [(boardID: UUID, itemIDs: Set<String>)]) async {
        for item in due {
            await resendInboxDigest(boardID: item.boardID, only: item.itemIDs, automatic: true)
        }
    }

    /// Reads the outbox saved at `url` by an earlier run and saves every later change there. What it held goes out
    /// again: batches that were waiting (or mid-send when Clawban quit) are due at once, dead letters show in the
    /// obligations pill. A batch for a thread that is no longer a coordinator is dropped at the first flush.
    func loadOutbox(from url: URL) {
        outboxURL = url
        if let loaded = CoordinatorOutbox.load(from: url) {
            savedOutbox = loaded.snapshot
            mateOutbox = loaded
        } else {
            savedOutbox = CoordinatorOutbox.Snapshot()
        }
        syncDeadLetters()
        scheduleMateFlush()
        scheduleMateRetry()
    }

    private func saveOutbox() {
        guard let outboxURL else { return }
        let snapshot = mateOutbox.snapshot
        guard snapshot != savedOutbox else { return }
        savedOutbox = snapshot
        outboxPersistence.enqueue(snapshot, to: outboxURL, writer: outboxWriter)
    }

    /// Waits for all queued off-main outbox persistence writes to finish (for deterministic tests).
    func flushOutboxPersistence() async {
        await outboxPersistence.flush()
    }

    /// Synchronously drains pending off-main outbox writes. Called from the quit handler (`AppDelegate.onTerminate`).
    func flushOutboxSync() {
        outboxPersistence.flushSync()
    }

    /// Adds a dead letter for `threadID` as if its sends had failed (`-demo-obligations`, tests).
    func seedDeadLetter(threadID: String, lines: [String], error: String, failedAt: Date) {
        mateOutbox.addDeadLetter(threadID: threadID, lines: lines, error: error, failedAt: failedAt)
        syncDeadLetters()
    }

    /// Seeds context health for a thread (used by `-demo` mode and unit tests).
    func seedContextHealth(_ health: ContextHealth?, for threadID: String) {
        contextHealthByThread[threadID] = health
    }

    /// Snapshot of pending, retrying, and dead-lettered coordinator outbox batches (for tests & diagnostics).
    var outboxSnapshot: CoordinatorOutbox.Snapshot { mateOutbox.snapshot }

    /// Atomically migrates in-memory coordinator state (`CoordinatorOutbox` + `awaitingReply`) when a session is
    /// recycled from `oldThreadID` to `newThreadID`. Called synchronously right after `MateLink` swap and `PRWatches` re-key.
    func migrateCoordinatorThread(from oldThreadID: String, to newThreadID: String) {
        guard oldThreadID != newThreadID else { return }
        mateOutbox.move(from: oldThreadID, to: newThreadID)
        for (agentThread, wait) in awaitingReply where wait.asker == oldThreadID {
            awaitingReply[agentThread] = (asker: newThreadID, at: wait.at)
        }
        contextHealthByThread.removeValue(forKey: oldThreadID)
        let tracker = contextTracker
        Task { await tracker.invalidate(threadID: oldThreadID) }
        syncDeadLetters()
        scheduleMateFlush()
        scheduleMateRetry()
    }

    /// Refreshes compaction-aware context health for active board coordinators off MainActor.
    func refreshContextPressure(force: Bool = false, turnCompletedThreads: Set<String> = []) async {
        guard !ClawbanApp.isDemo || contextPressureReader != nil else { return }
        let t = now()
        if !force, turnCompletedThreads.isEmpty, let last = lastContextCheck,
           t.timeIntervalSince(last) < Self.contextCheckInterval {
            return
        }
        lastContextCheck = t

        var requests: [ContextPressureRequest] = []
        var activeIDs = Set<String>()
        for board in store.storage.boards where !board.isCompleted {
            let repoRoot = board.rex?.repoPath ?? board.t3?.workspaceRoot
            if let mate = board.mate, !mate.isSettled {
                let model = mate.rex?.model ?? T3Client.configuredModel(for: .mate, board: board)?.model
                let provider = mate.rex?.cli.rawValue ?? T3Client.configuredModel(for: .mate, board: board)?.provider
                requests.append(ContextPressureRequest(
                    threadID: mate.threadID,
                    runtime: mate.effectiveRuntime,
                    modelSlug: model,
                    provider: provider,
                    rex: mate.rex,
                    workspaceRoot: repoRoot,
                    turnCompleted: turnCompletedThreads.contains(mate.threadID)
                ))
                activeIDs.insert(mate.threadID)
            }
            if let minion = board.minion, !minion.isSettled {
                let model = minion.rex?.model ?? T3Client.configuredModel(for: .minion, board: board)?.model
                let provider = minion.rex?.cli.rawValue ?? T3Client.configuredModel(for: .minion, board: board)?.provider
                requests.append(ContextPressureRequest(
                    threadID: minion.threadID,
                    runtime: minion.effectiveRuntime,
                    modelSlug: model,
                    provider: provider,
                    rex: minion.rex,
                    workspaceRoot: repoRoot,
                    turnCompleted: turnCompletedThreads.contains(minion.threadID)
                ))
                activeIDs.insert(minion.threadID)
            }
            for mission in board.allMissions where mission.isOpen {
                if let own = mission.mate, !own.isSettled {
                    let model = own.rex?.model ?? T3Client.configuredModel(for: .mate, board: board)?.model
                    let provider = own.rex?.cli.rawValue ?? T3Client.configuredModel(for: .mate, board: board)?.provider
                    requests.append(ContextPressureRequest(
                        threadID: own.threadID,
                        runtime: own.effectiveRuntime,
                        modelSlug: model,
                        provider: provider,
                        rex: own.rex,
                        workspaceRoot: repoRoot,
                        turnCompleted: turnCompletedThreads.contains(own.threadID)
                    ))
                    activeIDs.insert(own.threadID)
                }
            }
        }
        guard !requests.isEmpty else {
            if !contextHealthByThread.isEmpty { contextHealthByThread = [:] }
            return
        }

        let measured: [String: ContextHealth]
        if let reader = contextPressureReader {
            measured = await reader(requests)
        } else {
            let telemetry = rexRuntime?.telemetry
            measured = await contextTracker.measureBatch(requests, rexTelemetry: telemetry)
        }

        var next = contextHealthByThread.filter { activeIDs.contains($0.key) }
        for (tid, health) in measured {
            next[tid] = health
        }
        if next != contextHealthByThread {
            contextHealthByThread = next
        }
    }

    /// Auto-move as the agent progresses. (Notifications are `notifyChanges`.)
    private func transitions(card: Card, old: CardAgent, new: CardAgent) {
        guard store.effectiveAutoMoveCards(for: card) else { return }
        guard CardAutomationGate.allows(.autoMove, cardID: card.id, in: store) else {
            if let live = store.card(card.id), let board = store.board(live.boardID) {
                CardAutomationGate.logSuppressed(.autoMove, card: live, boardName: board.name, detail: "agent transition")
            }
            return
        }
        if new.status.isActive, !old.status.isActive { advance(card.id, to: .inProgress, why: "its agent started running") }
        if old.isSettled, !new.isSettled, !unsettlingCardIDs.contains(card.id) {
            reopen(card.id, why: "its thread was unsettled in T3")
        }
        // Its work had merged, and the thread has since opened another PR: out of Done, back to review.
        if old.allPRsDone, new.hasOpenPR { returnToReview(card.id) }
        // The agent isn't done yet (running, or e.g. watching its PR's checks): the card stays where it is,
        // and moves on once the work ends.
        if new.isWorking { return }
        let released = old.isWorking
        if new.allPRsDone && (!old.allPRsDone || released) {
            advance(card.id, to: .done, why: "all its PRs merged or closed")
        } else if new.hasOpenPR && (!old.hasOpenPR || released) {
            advance(card.id, to: .review, why: "its agent opened a PR")
        } else if released, new.pullRequests.isEmpty, !new.needsInput,
                  new.status == .completed || new.status == .idle,
                  store.effectiveMovesToReviewOnFinish(for: card) {
            advance(card.id, to: .review, why: "its agent finished")
        }
    }

    private static let roleRank: [ColumnRole: Int] = [
        .triage: 0, .backlog: 1, .todo: 2, .inProgress: 3, .review: 4, .done: 5, .canceled: 6,
    ]

    /// Move a card forward only: never pull a card back out of a column the user put it in. Never moves a card
    /// whose auto-move the user turned off or whose hands-off lock is ON.
    private func advance(_ cardID: UUID, to role: ColumnRole, why: String) {
        guard let card = store.card(cardID), card.movesWithAgent, let board = store.board(card.boardID) else { return }
        guard CardAutomationGate.allows(.autoMove, on: card) else {
            CardAutomationGate.logSuppressed(.autoMove, card: card, boardName: board.name, detail: why)
            return
        }
        guard let current = board.columns.first(where: { $0.id == card.columnID }),
              (Self.roleRank[current.role] ?? 0) < (Self.roleRank[role] ?? 0) else { return }
        // Boards without a review column go straight on to the next one that exists.
        if board.column(for: role) == nil, role == .review { return }
        store.moveCard(cardID, toRole: role, by: "auto-move: \(why)")
    }

    /// Move a card in Done back to Review (In Progress on boards without one) when a new PR opens after its work
    /// merged. Honors the card's auto-move and hands-off gate, and leaves auto-move on.
    private func returnToReview(_ cardID: UUID) {
        guard let card = store.card(cardID), card.movesWithAgent, let board = store.board(card.boardID) else { return }
        guard CardAutomationGate.allows(.returnToReview, on: card) else {
            CardAutomationGate.logSuppressed(.returnToReview, card: card, boardName: board.name)
            return
        }
        guard board.columns.first(where: { $0.id == card.columnID })?.role == .done else { return }
        let role: ColumnRole = board.column(for: .review) == nil ? .inProgress : .review
        store.moveCard(cardID, toRole: role, by: "auto-move: its agent opened another PR after its work merged")
    }

    /// Move a card back to In Progress from any other column (the only backward auto-move). An unsettle is the
    /// user's own signal, so it reopens the card even when the card's auto-move is off (the board's switch and
    /// hands-off lock still gate it).
    private func reopen(_ cardID: UUID, why: String) {
        guard let card = store.card(cardID), let board = store.board(card.boardID) else { return }
        guard CardAutomationGate.allows(.reopen, on: card) else {
            CardAutomationGate.logSuppressed(.reopen, card: card, boardName: board.name, detail: why)
            return
        }
        guard board.columns.first(where: { $0.id == card.columnID })?.role != .inProgress else { return }
        store.moveCard(cardID, toRole: .inProgress, by: "auto-move: \(why)")
        // Reopened work goes back to Done only by hand, like a card the user dragged out of Done.
        store.stopAutoMoveAfterReopen(cardID: cardID)
    }

    /// `t3Link`: clicking goes straight to the T3 session instead of the card (for "Your turn").
    private func notify(title: String, body: String, id: String, cardID: UUID, t3Link: String? = nil) {
        postNotification(title, body, id, cardID, t3Link)
    }

    /// Posts a macOS notification. With a card, clicking it opens the card; without one (Settings' test
    /// notification) it just brings the app forward.
    static func deliverNotification(title: String, body: String, id: String, cardID: UUID?) {
        deliverNotification(title: title, body: body, id: id, link: cardID.map { .card($0) }, urgent: false)
    }

    /// Builds the `UNMutableNotificationContent` (pure helper for unit tests verifying `userInfo`). With an `origin`
    /// the subtitle names the board and who is asking, and notifications group by board in Notification Center.
    static func notificationContent(
        title: String,
        body: String,
        link: DeepLink?,
        urgent: Bool,
        t3Link: String? = nil,
        rexSession: String? = nil,
        rexBlock: String? = nil,
        origin: NotificationOrigin? = nil
    ) -> UNMutableNotificationContent {
        let content = UNMutableNotificationContent()
        if let link { content.userInfo = ["url": link.string] }
        if let t3Link { content.userInfo["t3url"] = t3Link }
        if let rexSession, let rexBlock {
            content.userInfo["rexSession"] = rexSession
            content.userInfo["rexBlock"] = rexBlock
        }
        if let origin {
            content.subtitle = origin.subtitle
            if let raw = NotificationTap.encodeOrigin(origin) { content.userInfo["origin"] = raw }
            if let board = origin.boardID { content.threadIdentifier = "board-\(board.uuidString)" }
        }
        content.title = title
        content.body = body
        content.sound = .default
        if urgent { content.interruptionLevel = .timeSensitive }
        return content
    }

    /// Posts a macOS notification that opens `link` when clicked. `urgent` ones (the captain needs the user) are
    /// time-sensitive, so they break through Focus. If macOS won't show the alert (permission off, or alert style
    /// "None"), the Dock icon bounces and a sound plays so it isn't lost silently.
    /// Without an `origin`, the one `link` points at is used (a card's agent, a mission, the captain or the inbox).
    static func deliverNotification(title: String, body: String, id: String, link: DeepLink?, urgent: Bool,
                                    t3Link: String? = nil, rexSession: String? = nil, rexBlock: String? = nil,
                                    origin: NotificationOrigin? = nil) {
        let origin = origin ?? link.flatMap { l in Navigator.store.flatMap { NotificationOrigin.of(l, in: $0) } }
        let content = notificationContent(title: title, body: body, link: link, urgent: urgent,
                                          t3Link: t3Link, rexSession: rexSession, rexBlock: rexBlock, origin: origin)
        let center = UNUserNotificationCenter.current()
        center.add(UNNotificationRequest(identifier: id + "-\(Date.now.timeIntervalSince1970)",
                                         content: content, trigger: nil)) { error in
            if let error { AgentMonitor.log.error("Couldn't post notification: \(error.localizedDescription, privacy: .public)") }
        }
        Task {
            let settings = await center.notificationSettings()
            let shown = (settings.authorizationStatus == .authorized || settings.authorizationStatus == .provisional)
                && settings.alertSetting != .disabled && settings.alertStyle != .none
            guard !shown else { return }
            AgentMonitor.log.notice("macOS won't show alerts for Clawban; bouncing the Dock icon instead")
            await MainActor.run {
                NSSound.beep()
                NSApp.requestUserAttention(urgent ? .criticalRequest : .informationalRequest)
            }
        }
    }
}
