import Foundation
import Observation
import os

// MARK: Model

/// A PR's check runs and status contexts folded into one state.
enum PRChecks: String, Codable, Sendable {
    case passing, failing, pending, none
}

/// GitHub's `reviewDecision`.
enum PRReview: String, Codable, Sendable {
    case approved, changesRequested = "changes_requested", reviewRequired = "review_required", none
}

/// What the UI shows for one PR: GitHub's state when `gh` told us, otherwise T3's.
enum PRState: String, Sendable {
    case open, draft, merged, closed, unknown

    /// Still in flight: open, draft, or a state T3 didn't report.
    var isLive: Bool { self == .open || self == .draft || self == .unknown }
}

/// Extra PR data from `gh pr view`. Kept in `PullRequestCache` by URL, never in store.json.
struct PRDetails: Codable, Hashable, Sendable {
    var url: String
    var number: Int
    var title: String
    /// open, merged or closed (lowercased).
    var state: String
    var isDraft: Bool
    var review: PRReview
    var checks: PRChecks
    var additions: Int?
    var deletions: Int?
    var headRefName: String?
    var mergedAt: Date?
    /// In GitHub's merge queue (only fetched for open, non-draft PRs).
    var inMergeQueue = false
    /// 1-based place in the queue, when GitHub reports one.
    var queuePosition: Int?
    /// Auto-merge is enabled: it merges once checks and reviews pass.
    var autoMerge = false
}

/// The color a card's PR stage takes for all its PRs together.
enum PRAggregate: Sendable {
    case none, failing, merged, open, draft, closed
}

enum PRFilter: String, CaseIterable, Identifiable, Sendable {
    case open = "Open", needsReview = "Needs review", failing = "Failing", merged = "Merged", all = "All"
    var id: String { rawValue }
}

/// One PR on the board, with the card it belongs to.
struct PRItem: Identifiable, Hashable, Sendable {
    var cardID: UUID
    var ref: PullRequestRef
    var details: PRDetails?
    var id: String { "\(cardID.uuidString)|\(ref.url)" }
}

struct PRGroup: Identifiable, Hashable, Sendable {
    var cardID: UUID
    var items: [PRItem]
    var id: UUID { cardID }
}

// MARK: Pure logic

enum PRLogic {
    /// "#25120": built from a String so no locale grouping separator sneaks in ("#25,120").
    static func numberLabel(_ number: Int) -> String { "#" + String(number) }

    /// "#25120 · title · open" for a menu row.
    static func menuTitle(_ pr: PullRequestRef, title: String?) -> String {
        [numberLabel(pr.number), title.flatMap { $0.isEmpty ? nil : $0 }, pr.state ?? "open"].compactMap { $0 }.joined(separator: " · ")
    }

    /// The card's one-line PR status from T3's PR states: "PR #1 open", "Merged · PR #1", "2 PRs open",
    /// "1 open · 1 merged". nil when no PR is open or merged.
    static func statusSummary(_ prs: [PullRequestRef]) -> (text: String, anyOpen: Bool)? {
        let open = prs.filter { $0.state == "open" }
        let merged = prs.filter { $0.state == "merged" }
        switch (open.count, merged.count) {
        case (0, 0): return nil
        case (0, 1): return ("Merged · PR " + numberLabel(merged[0].number), false)
        case (1, 0): return ("PR " + numberLabel(open[0].number) + " open", true)
        case (let o, 0): return ("\(o) PRs open", true)
        case (0, let m): return ("\(m) PRs merged", false)
        case (let o, let m): return ("\(o) open · \(m) merged", true)
        }
    }

    static let ghFields = "number,title,state,isDraft,reviewDecision,statusCheckRollup,additions,deletions,headRefName,mergedAt,url,autoMergeRequest"

    /// Parses `gh pr view --json <ghFields>` output.
    static func parse(ghJSON data: Data) -> PRDetails? {
        guard let o = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        return parse(o)
    }

    static func parse(_ o: [String: Any]) -> PRDetails? {
        guard let number = o["number"] as? Int, let url = o["url"] as? String else { return nil }
        let review: PRReview = switch (o["reviewDecision"] as? String ?? "").uppercased() {
        case "APPROVED": .approved
        case "CHANGES_REQUESTED": .changesRequested
        case "REVIEW_REQUIRED": .reviewRequired
        default: .none
        }
        let mergedAt = (o["mergedAt"] as? String).flatMap { ISO8601DateFormatter().date(from: $0) }
        return PRDetails(url: url, number: number, title: o["title"] as? String ?? "",
                         state: (o["state"] as? String ?? "open").lowercased(), isDraft: o["isDraft"] as? Bool ?? false,
                         review: review, checks: foldChecks(o["statusCheckRollup"] as? [[String: Any]] ?? []),
                         additions: o["additions"] as? Int, deletions: o["deletions"] as? Int,
                         headRefName: o["headRefName"] as? String, mergedAt: mergedAt,
                         autoMerge: !(o["autoMergeRequest"] is NSNull) && o["autoMergeRequest"] != nil)
    }

    /// `gh api graphql` query for merge queue state; variables o, r, n.
    static let queueQuery = "query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){pullRequest(number:$n){isInMergeQueue mergeQueueEntry{position} autoMergeRequest{enabledAt}}}}"

    /// (owner, repo, number) from "https://github.com/o/r/pull/1".
    static func repoParts(_ url: String) -> (String, String, Int)? {
        let parts = (URL(string: url)?.pathComponents ?? []).filter { $0 != "/" }
        guard parts.count >= 4, parts[2] == "pull", let n = Int(parts[3]) else { return nil }
        return (parts[0], parts[1], n)
    }

    /// Folds the `queueQuery` response into `d`. Returns d unchanged if the JSON isn't what we expect.
    static func applyQueue(_ data: Data, to d: PRDetails) -> PRDetails {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let pr = ((root["data"] as? [String: Any])?["repository"] as? [String: Any])?["pullRequest"] as? [String: Any]
        else { return d }
        var out = d
        let entry = pr["mergeQueueEntry"] as? [String: Any]
        out.inMergeQueue = (pr["isInMergeQueue"] as? Bool ?? false) || entry != nil
        out.queuePosition = out.inMergeQueue ? entry?["position"] as? Int : nil
        if let a = pr["autoMergeRequest"] { out.autoMerge = !(a is NSNull) }
        return out
    }

    /// What a card shows for its PRs' approval and queue state, e.g. "Approved", "In merge queue #2".
    enum Badge: Hashable, Sendable {
        case approved(Int), changesRequested(Int), queued(position: Int?, count: Int), autoMerge(Int)
    }

    /// Badges for the open PRs of a card. Several PRs: "2 approved", "1 in queue" by count; one PR: exact.
    static func badges(_ prs: [(PullRequestRef, PRDetails?)]) -> [Badge] {
        let live = prs.filter { state($0.0, $0.1) == .open }.compactMap(\.1)
        var out: [Badge] = []
        let queued = live.filter(\.inMergeQueue)
        if !queued.isEmpty { out.append(.queued(position: queued.count == 1 ? queued[0].queuePosition : nil, count: queued.count)) }
        let approved = live.filter { $0.review == .approved }.count
        if approved > 0 { out.append(.approved(approved)) }
        let changes = live.filter { $0.review == .changesRequested }.count
        if changes > 0 { out.append(.changesRequested(changes)) }
        let auto = live.filter { $0.autoMerge && !$0.inMergeQueue }.count
        if auto > 0 { out.append(.autoMerge(auto)) }
        return out
    }

    /// Any failure wins, then anything still running, then passing. No checks at all is `.none`.
    static func foldChecks(_ rollup: [[String: Any]]) -> PRChecks {
        guard !rollup.isEmpty else { return .none }
        var pending = false
        for c in rollup {
            if (c["__typename"] as? String) == "StatusContext" || (c["status"] == nil && c["state"] != nil) {
                switch (c["state"] as? String ?? "").uppercased() {
                case "FAILURE", "ERROR": return .failing
                case "SUCCESS": break
                default: pending = true      // PENDING, EXPECTED
                }
            } else {
                let status = (c["status"] as? String ?? "").uppercased()
                let conclusion = (c["conclusion"] as? String ?? "").uppercased()
                if !status.isEmpty && status != "COMPLETED" { pending = true; continue }
                switch conclusion {
                case "FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE": return .failing
                case "": pending = true
                default: break               // SUCCESS, NEUTRAL, SKIPPED, STALE
                }
            }
        }
        return pending ? .pending : .passing
    }

    static func state(_ ref: PullRequestRef, _ d: PRDetails?) -> PRState {
        switch (d?.state ?? ref.state ?? "").lowercased() {
        case "merged": .merged
        case "closed": .closed
        case "open": d?.isDraft == true ? .draft : .open
        default: .unknown
        }
    }

    static func isFailing(_ ref: PullRequestRef, _ d: PRDetails?) -> Bool {
        state(ref, d).isLive && d?.checks == .failing
    }

    /// Open, not a draft, checks not failing, and nobody has approved it or asked for changes.
    /// Without `gh` every open PR counts.
    static func needsReview(_ ref: PullRequestRef, _ d: PRDetails?) -> Bool {
        guard state(ref, d) == .open, d?.checks != .failing else { return false }
        guard let d else { return true }
        return d.review == .reviewRequired || d.review == .none
    }

    static func aggregate(_ prs: [(PullRequestRef, PRDetails?)]) -> PRAggregate {
        guard !prs.isEmpty else { return .none }
        if prs.contains(where: { isFailing($0.0, $0.1) }) { return .failing }
        let states = prs.map { state($0.0, $0.1) }
        if states.allSatisfy({ $0 == .merged }) { return .merged }
        if states.contains(.open) || states.contains(.unknown) { return .open }
        if states.contains(.draft) { return .draft }
        return states.contains(.merged) ? .merged : .closed
    }

    static func matches(_ item: PRItem, _ filter: PRFilter) -> Bool {
        switch filter {
        case .open: state(item.ref, item.details).isLive
        case .needsReview: needsReview(item.ref, item.details)
        case .failing: isFailing(item.ref, item.details)
        case .merged: state(item.ref, item.details) == .merged
        case .all: true
        }
    }

    /// Failing first, then waiting on review, then the rest of what's open, then drafts, merged and closed.
    static func rank(_ item: PRItem) -> Int {
        let (r, d) = (item.ref, item.details)
        if isFailing(r, d) { return 0 }
        if needsReview(r, d) { return 1 }
        switch state(r, d) {
        case .open: return d?.review == .changesRequested ? 2 : 3
        case .unknown: return 3
        case .draft: return 4
        case .merged: return 5
        case .closed: return 6
        }
    }

    static func sorted(_ items: [PRItem]) -> [PRItem] {
        items.enumerated().sorted { a, b in
            let (ra, rb) = (rank(a.element), rank(b.element))
            if ra != rb { return ra < rb }
            if a.element.ref.number != b.element.ref.number { return a.element.ref.number > b.element.ref.number }
            return a.offset < b.offset
        }.map(\.element)
    }

    /// Filtered, sorted, and grouped by card. Groups are ordered by their most urgent PR, then by first appearance.
    static func groups(_ items: [PRItem], filter: PRFilter) -> [PRGroup] {
        let kept = sorted(items.filter { matches($0, filter) })
        var order: [UUID] = []
        var byCard: [UUID: [PRItem]] = [:]
        for item in kept {
            if byCard[item.cardID] == nil { order.append(item.cardID) }
            byCard[item.cardID, default: []].append(item)
        }
        // `kept` is sorted by rank, so first appearance already orders groups by their best PR.
        return order.map { PRGroup(cardID: $0, items: byCard[$0] ?? []) }
    }

    static func count(_ items: [PRItem], _ filter: PRFilter) -> Int { items.filter { matches($0, filter) }.count }

    /// Open (including drafts) PRs, for badges.
    static func openCount(_ items: [PRItem]) -> Int {
        items.filter { let s = state($0.ref, $0.details); return s == .open || s == .draft }.count
    }
}

// MARK: Cache

/// One PR's details. Views read through a box so a refresh only redraws the rows showing that PR.
@MainActor
@Observable
final class PRDetailsBox {
    fileprivate(set) var details: PRDetails?
}

/// `gh pr view` results by PR URL: refreshed about every minute while a PR is open, and on demand.
/// Without `gh` (or not signed in) nothing is fetched and the UI uses what T3 reports.
@MainActor
@Observable
final class PullRequestCache {
    enum GH: Equatable { case unknown, missing, signedOut, ready }

    private(set) var gh: GH = .unknown
    private(set) var isRefreshing = false

    @ObservationIgnored private var boxes: [String: PRDetailsBox] = [:]
    @ObservationIgnored private var fetchedAt: [String: Date] = [:]
    @ObservationIgnored private var failedAt: [String: Date] = [:]
    @ObservationIgnored private var inFlight: Set<String> = []
    @ObservationIgnored private var ghPath: String?
    @ObservationIgnored private var ghCheckedAt: Date?
    @ObservationIgnored private var loop: Task<Void, Never>?
    /// Fetching is off until `start` (so demo runs and tests never call gh).
    @ObservationIgnored private(set) var isLive = false
    @ObservationIgnored private var urls: () -> [String] = { [] }
    nonisolated private static let log = Logger(subsystem: "Clawban", category: "PullRequests")

    static let openTTL: TimeInterval = 60
    static let closedTTL: TimeInterval = 30 * 60
    static let failureBackoff: TimeInterval = 5 * 60

    func box(_ url: String) -> PRDetailsBox {
        if let b = boxes[url] { return b }
        let b = PRDetailsBox()
        boxes[url] = b
        return b
    }

    func details(_ url: String) -> PRDetails? { box(url).details }

    func items(for cards: [Card]) -> [PRItem] {
        cards.flatMap { c in (c.agent?.pullRequests ?? []).map { PRItem(cardID: c.id, ref: $0, details: details($0.url)) } }
    }

    /// Puts details in without fetching (demo data, tests).
    func seed(_ list: [PRDetails]) {
        for d in list { store(d, for: d.url) }
    }

    private func store(_ d: PRDetails, for url: String) {
        let b = box(url)
        if b.details != d { b.details = d }
        fetchedAt[url] = .now
        failedAt[url] = nil
    }

    /// Polls the PRs `urls` returns, every 15 s, fetching the stale ones.
    func start(urls: @escaping () -> [String]) {
        self.urls = urls
        isLive = true
        loop?.cancel()
        loop = Task { [weak self] in
            while !Task.isCancelled {
                await self?.refreshStale()
                try? await Task.sleep(for: .seconds(15))
            }
        }
    }

    func refreshStale() async {
        await refresh(urls(), force: false)
    }

    /// Fetch now (e.g. when a PR list opens). Returns at once if gh isn't usable.
    func refreshAll() {
        Task { await refresh(urls(), force: true) }
    }

    func refresh(_ list: [String], force: Bool) async {
        guard isLive else { return }
        let now = Date.now
        let due = Array(Set(list)).filter { url in
            guard !inFlight.contains(url) else { return false }
            if let f = failedAt[url], now.timeIntervalSince(f) < Self.failureBackoff, !force { return false }
            guard let at = fetchedAt[url] else { return true }
            if force { return now.timeIntervalSince(at) > 5 }
            let live = boxes[url]?.details.map { PRLogic.state(PullRequestRef(number: $0.number, url: url), $0).isLive } ?? true
            return now.timeIntervalSince(at) > (live ? Self.openTTL : Self.closedTTL)
        }
        guard !due.isEmpty, let gh = await usableGH() else { return }
        inFlight.formUnion(due)
        isRefreshing = true
        defer {
            inFlight.subtract(due)
            isRefreshing = !inFlight.isEmpty
        }
        // A few at a time: each gh call is a GraphQL round trip.
        for chunk in stride(from: 0, to: due.count, by: 4).map({ Array(due[$0..<min($0 + 4, due.count)]) }) {
            let results = await withTaskGroup(of: (String, PRDetails?).self) { group in
                for url in chunk { group.addTask { (url, await Self.fetch(gh: gh, url: url)) } }
                var out: [(String, PRDetails?)] = []
                for await r in group { out.append(r) }
                return out
            }
            for (url, d) in results {
                if let d { store(d, for: url) } else { failedAt[url] = .now }
            }
        }
    }

    // MARK: gh

    /// The gh binary when it's installed and signed in. Rechecked every 10 minutes while it isn't, or at once
    /// with `recheck`. Never runs gh before `start` (demo runs and tests).
    func usableGH(recheck: Bool = false) async -> String? {
        guard isLive else { return nil }
        if gh == .ready, let ghPath { return ghPath }
        if !recheck, let at = ghCheckedAt, Date.now.timeIntervalSince(at) < 600 { return nil }
        ghCheckedAt = .now
        guard let path = await Self.findGH() else { gh = .missing; return nil }
        let (status, _) = await Self.run(path, ["auth", "status"], timeout: 15)
        ghPath = path
        gh = status == 0 ? .ready : .signedOut
        return gh == .ready ? path : nil
    }

    nonisolated static func findGH() async -> String? {
        if let p = ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"].first(where: { FileManager.default.isExecutableFile(atPath: $0) }) {
            return p
        }
        // GUI apps get a minimal PATH; ask a login shell.
        let (status, out) = await run("/bin/zsh", ["-lc", "command -v gh"], timeout: 10)
        let path = out.trimmingCharacters(in: .whitespacesAndNewlines).components(separatedBy: "\n").last ?? ""
        return status == 0 && path.hasPrefix("/") && FileManager.default.isExecutableFile(atPath: path) ? path : nil
    }

    nonisolated static func fetch(gh: String, url: String) async -> PRDetails? {
        let (status, out) = await run(gh, ["pr", "view", url, "--json", PRLogic.ghFields], timeout: 30)
        guard status == 0 else {
            log.info("gh pr view \(url, privacy: .public) failed: \(out.prefix(200), privacy: .public)")
            return nil
        }
        guard let d = PRLogic.parse(ghJSON: Data(out.utf8)) else { return nil }
        // `gh pr view` has no merge queue field, so open PRs get one small GraphQL call. Failure is non-fatal.
        guard d.state == "open", !d.isDraft, let (o, r, n) = PRLogic.repoParts(url) else { return d }
        let (qs, qout) = await run(gh, ["api", "graphql", "-F", "o=\(o)", "-F", "r=\(r)", "-F", "n=\(n)",
                                        "-f", "query=\(PRLogic.queueQuery)"], timeout: 30)
        return qs == 0 ? PRLogic.applyQueue(Data(qout.utf8), to: d) : d
    }

    /// Runs a process off the main thread, in `cwd` when given. Returns its exit status and stdout (stderr when
    /// it failed).
    nonisolated static func run(_ exe: String, _ args: [String], cwd: String? = nil,
                                timeout: TimeInterval) async -> (Int32, String) {
        await withCheckedContinuation { cont in
            DispatchQueue.global(qos: .utility).async {
                let p = Process()
                p.executableURL = URL(fileURLWithPath: exe)
                p.arguments = args
                if let cwd { p.currentDirectoryURL = URL(fileURLWithPath: cwd, isDirectory: true) }
                var env = ProcessInfo.processInfo.environment
                env["PATH"] = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", env["PATH"] ?? ""].joined(separator: ":")
                env["NO_COLOR"] = "1"
                env["GH_PROMPT_DISABLED"] = "1"
                p.environment = env
                let out = Pipe(), err = Pipe()
                p.standardOutput = out
                p.standardError = err
                p.standardInput = FileHandle.nullDevice
                do { try p.run() } catch {
                    cont.resume(returning: (-1, error.localizedDescription))
                    return
                }
                let killer = DispatchWorkItem { if p.isRunning { p.terminate() } }
                DispatchQueue.global().asyncAfter(deadline: .now() + timeout, execute: killer)
                var errData = Data()
                let group = DispatchGroup()
                group.enter()
                DispatchQueue.global().async { errData = err.fileHandleForReading.readDataToEndOfFile(); group.leave() }
                let outData = out.fileHandleForReading.readDataToEndOfFile()
                group.wait()
                p.waitUntilExit()
                killer.cancel()
                let status = p.terminationStatus
                cont.resume(returning: (status, String(decoding: status == 0 ? outData : errData, as: UTF8.self)))
            }
        }
    }
}

// MARK: MCP

extension ToolRouter {
    /// A PR for MCP output: T3's fields plus gh's title, checks and review state when we have them.
    func pullRequestInfo(_ pr: PullRequestRef) -> [String: Any] {
        var d: [String: Any] = ["number": pr.number, "url": pr.url, "state": pr.state ?? "unknown"]
        guard let x = agents?.prs.details(pr.url) else { return d }
        d["state"] = PRLogic.state(pr, x).rawValue
        d["title"] = x.title
        d["checks"] = x.checks.rawValue
        d["review"] = x.review.rawValue
        if x.inMergeQueue { d["mergeQueue"] = x.queuePosition ?? 0 }
        if x.autoMerge { d["autoMerge"] = true }
        if let a = x.additions, let r = x.deletions { d["additions"] = a; d["deletions"] = r }
        return d
    }

    /// " — title [checks failing, review approved]" when gh details exist, else "".
    func pullRequestSuffix(_ pr: PullRequestRef) -> String {
        guard let x = agents?.prs.details(pr.url) else { return "" }
        return " — \(x.title) [checks \(x.checks.rawValue), review \(x.review.rawValue)\(x.isDraft ? ", draft" : "")]"
    }
}
