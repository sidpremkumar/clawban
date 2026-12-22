import Foundation

/// Where a mission is in its life. A mission is planned before anything is built (see docs/missions.md): the mate
/// proposes it, the user starts planning, and the mate asks one decision at a time. Approve, build and the closing
/// checks come later; until they exist a mission stays in planning.
enum MissionPhase: String, Codable, CaseIterable {
    case proposed, planning, approve, build, checks, done, cancelled

    var label: String {
        switch self {
        case .proposed: "Proposed"
        case .planning: "Plan"
        case .approve: "Approve"
        case .build: "Build"
        case .checks: "Checks"
        case .done: "Done"
        case .cancelled: "Cancelled"
        }
    }

    /// The four steps a mission walks through, in order.
    static let steps: [MissionPhase] = [.planning, .approve, .build, .checks]

    /// Still running: not finished and not turned down.
    var isOpen: Bool { self != .done && self != .cancelled }
}

/// How far the mate may go before it stops for the user. Merging and anything outward-facing is always the user's call.
enum MissionAutonomy: String, Codable, CaseIterable {
    case pauseEachStage = "pause_each_stage"
    case runToEnd = "run_to_end"

    var label: String { self == .pauseEachStage ? "Pause after each stage" : "Run to the end" }
}

/// What the user decided, in their words. Numbered D1, D2, ... per mission; only the user's words get a number.
struct MissionDecision: Codable, Hashable, Identifiable {
    var number: Int
    var question: String
    var answer: String
    var answeredAt: Date = .now

    var id: String { tag }
    var tag: String { "D\(number)" }
}

/// A decision the mate is waiting on, shown in the mission's thread as a card the user answers in place.
struct MissionQuestion: Codable, Hashable, Identifiable {
    var id: UUID = UUID()
    var question: String
    /// Why it matters and a concrete example, the way the mate would explain it to a colleague.
    var context: String?
    var options: [String] = []
    /// The card this blocks, as the mate named it.
    var blocks: String?
    var askedAt: Date = .now
}

/// One stage of an approved plan: one card, one PR. Tagged S1, S2, ... by position.
struct MissionStage: Codable, Hashable, Identifiable {
    var id: UUID = UUID()
    var title: String
    /// The card brief the stage's agent gets (Goal, Context, Steps, Done when, Verify, Out of scope).
    var brief: String
    /// The card made from this stage when the user approved the plan.
    var cardID: UUID?
    /// What was shown working in the running app before this stage's PR (steps, what was seen, a screenshot path).
    /// Recorded by the mate with `clawban_stage_proof`, or taken from the PR description's Proof section (`PRProof`).
    /// Optional so older saved missions decode.
    var proof: String?
    var provedAt: Date?
    /// Where `proof` came from: "pr" when Clawban took it from the PR description, "mate" (or nil, older data) when the
    /// mate recorded it. A proof from the PR follows later edits of the description; the mate's is never overwritten.
    var proofSource: String?
    /// Commit SHA (`headRefOid`) the proof was captured or recorded against; nil when unknown (older missions or uncached PRs).
    var proofHeadSHA: String?
    /// PR URL the proof was captured from or recorded against; nil for older saved stages or PR-less stages.
    var proofPRURL: String?
    /// When Clawban told the mate this stage's PR is up (once per stage), so the checkpoint isn't repeated.
    var checkpointAt: Date?
    /// When the user pressed Continue to start this stage (autonomy: pause after each stage).
    var continuedAt: Date?
    /// When Clawban told the mate this stage merged and the next stage can start (once per stage).
    var mergedNoteAt: Date?
    /// Explicit prerequisite stage IDs (DAG edges). `nil` means legacy linear dependency on all earlier stages;
    /// empty `[]` means an explicit root stage (Wave 1, no prerequisites). Optional so older saved missions decode.
    var depStageIDs: [UUID]?
    /// Repo-relative glob patterns or `new: <path>` declarations owned by this stage. `nil` = unknown scope
    /// (serialized against any concurrent sibling). Optional so older saved missions decode.
    var writeScopes: [String]?
    /// Optional size tag (`XS`, `S`, `M`, `L`, `XL`). Optional so older saved missions decode.
    var size: String?

    var hasProof: Bool { !(proof ?? "").isEmpty }
    /// The proof was taken from the PR description rather than recorded by the mate.
    var proofFromPR: Bool { hasProof && proofSource == MissionStage.fromPR }

    static let fromPR = "pr"
    static let fromMate = "mate"

    static func shortSHA(_ sha: String) -> String {
        String(sha.trimmingCharacters(in: .whitespacesAndNewlines).prefix(7))
    }

    static func shasMatch(_ a: String, _ b: String) -> Bool {
        let la = a.lowercased(), lb = b.lowercased()
        if la == lb { return true }
        let (short, long) = la.count <= lb.count ? (la, lb) : (lb, la)
        return short.count >= 7 && long.hasPrefix(short)
    }

    /// True ONLY when the PR is open, proof is recorded, both SHAs are known, and HEAD has advanced past `proofHeadSHA`.
    /// Merged/closed PRs never stay stale, and missing SHAs remain explicitly unknown (false).
    func isProofStale(currentHeadSHA: String?, prIsOpen: Bool) -> Bool {
        guard prIsOpen, hasProof,
              let recorded = proofHeadSHA?.trimmingCharacters(in: .whitespacesAndNewlines), !recorded.isEmpty,
              let current = currentHeadSHA?.trimmingCharacters(in: .whitespacesAndNewlines), !current.isEmpty
        else { return false }
        return !Self.shasMatch(recorded, current)
    }

    /// Short SHA diff (e.g. `abc1234 → def5678`) when `isProofStale` is true; nil otherwise.
    func staleSHADiff(currentHeadSHA: String?, prIsOpen: Bool) -> String? {
        guard isProofStale(currentHeadSHA: currentHeadSHA, prIsOpen: prIsOpen),
              let recorded = proofHeadSHA, let current = currentHeadSHA else { return nil }
        return "\(Self.shortSHA(recorded)) → \(Self.shortSHA(current))"
    }
}

/// Where a stage's card stands in the build, derived from the card (nothing extra is stored).
enum StageStatus: String {
    case notStarted, working, prOpen, merged

    var label: String {
        switch self {
        case .notStarted: "Not started"
        case .working: "Agent working"
        case .prOpen: "PR open"
        case .merged: "Merged"
        }
    }
}

enum MissionVerdict: String, Codable, CaseIterable, Sendable {
    case pass, needsWork = "needs_work", blocked

    var label: String {
        switch self {
        case .pass: "PASS"
        case .needsWork: "NEEDS WORK"
        case .blocked: "BLOCKED"
        }
    }

    /// Severity rank used for max-severity rollup (`blocked > needsWork > pass`).
    var severity: Int {
        switch self {
        case .pass: 0
        case .needsWork: 1
        case .blocked: 2
        }
    }

    static func maxSeverity(_ a: MissionVerdict, _ b: MissionVerdict) -> MissionVerdict {
        a.severity >= b.severity ? a : b
    }
}

/// The five structured review lenses applied when vetting a mission plan before approval (S6).
enum MissionReviewLens: String, Codable, Hashable, CaseIterable, Identifiable, Sendable {
    case product, architecture, design, devex, security

    var id: String { rawValue }

    var shortLabel: String {
        switch self {
        case .product: "Product"
        case .architecture: "Arch"
        case .design: "Design"
        case .devex: "DevEx"
        case .security: "Security"
        }
    }

    var label: String {
        switch self {
        case .product: "Product"
        case .architecture: "Architecture"
        case .design: "Design"
        case .devex: "Developer experience"
        case .security: "Security"
        }
    }

    var systemImage: String {
        switch self {
        case .product: "target"
        case .architecture: "square.stack.3d.up"
        case .design: "paintbrush"
        case .devex: "wrench.and.screwdriver"
        case .security: "shield.lefthalf.filled"
        }
    }
}

/// Verdict, summary, and findings for one lens of a structured 5-lens mission plan review.
struct MissionLensVerdict: Codable, Hashable, Identifiable, Sendable {
    var lens: MissionReviewLens
    var verdict: MissionVerdict
    var summary: String
    var findings: [String] = []

    var id: MissionReviewLens { lens }

    init(lens: MissionReviewLens, verdict: MissionVerdict, summary: String, findings: [String] = []) {
        self.lens = lens
        self.verdict = verdict
        self.summary = summary
        self.findings = findings
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        lens = try c.decode(MissionReviewLens.self, forKey: .lens)
        verdict = try c.decode(MissionVerdict.self, forKey: .verdict)
        summary = try c.decode(String.self, forKey: .summary)
        findings = try c.decodeIfPresent([String].self, forKey: .findings) ?? []
    }
}

/// The vet pass on a submitted plan: one read by a thread that didn't write it (the minion, when the board has one).
/// New structured 5-lens fields (`lenses`, `disagreements`, `planRevision`) are Optional so legacy flat reviews decode.
struct MissionReview: Codable, Hashable, Sendable {
    var verdict: MissionVerdict
    var summary: String
    var findings: [String] = []
    /// "minion" or "mate".
    var by: String
    var at: Date = .now
    /// Structured 5-lens verdicts (`product`, `architecture`, `design`, `devex`, `security`). Optional for legacy flat reviews.
    var lenses: [MissionLensVerdict]? = nil
    /// Explicit cross-lens tensions or tradeoffs surfaced during review (max 10). Optional for legacy flat reviews.
    var disagreements: [String]? = nil
    /// `Mission.planRevision` this review was written against. Optional for legacy flat reviews.
    var planRevision: Int? = nil

    init(
        verdict: MissionVerdict,
        summary: String,
        findings: [String] = [],
        by: String,
        at: Date = .now,
        lenses: [MissionLensVerdict]? = nil,
        disagreements: [String]? = nil,
        planRevision: Int? = nil
    ) {
        self.verdict = verdict
        self.summary = summary
        self.findings = findings
        self.by = by
        self.at = at
        self.lenses = lenses
        self.disagreements = disagreements
        self.planRevision = planRevision
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        verdict = try c.decode(MissionVerdict.self, forKey: .verdict)
        summary = try c.decode(String.self, forKey: .summary)
        findings = try c.decodeIfPresent([String].self, forKey: .findings) ?? []
        by = try c.decode(String.self, forKey: .by)
        at = try c.decodeIfPresent(Date.self, forKey: .at) ?? .now
        lenses = try c.decodeIfPresent([MissionLensVerdict].self, forKey: .lenses)
        disagreements = try c.decodeIfPresent([String].self, forKey: .disagreements)
        planRevision = try c.decodeIfPresent(Int.self, forKey: .planRevision)
    }

    /// Max-severity rollup (`blocked > needsWork > pass`) across the overall `verdict` and every lens verdict.
    /// Never downgrades an overall `.blocked` verdict when individual lenses pass or need work.
    var effectiveVerdict: MissionVerdict {
        (lenses ?? []).reduce(verdict) { acc, item in
            MissionVerdict.maxSeverity(acc, item.verdict)
        }
    }

    var allLenses: [MissionLensVerdict] { lenses ?? [] }
    var allDisagreements: [String] { disagreements ?? [] }

    /// True when all 5 unique lenses are present.
    var isStructuredFiveLens: Bool {
        guard let lenses else { return false }
        return lenses.count == MissionReviewLens.allCases.count
            && Set(lenses.map(\.lens)) == Set(MissionReviewLens.allCases)
    }

    func lensVerdict(for lens: MissionReviewLens) -> MissionLensVerdict? {
        lenses?.first { $0.lens == lens }
    }
}

/// The two closing checks. They are checks, not PRs: read with fresh eyes, they never open, merge or push anything.
enum MissionCheckKind: String, Codable, CaseIterable {
    case performance, bugs

    var label: String { self == .performance ? "Performance sweep" : "Bug sweep" }
    /// The argument value of `clawban_check_result`.
    var tag: String { rawValue }
}

enum MissionCheckState: String, Codable {
    case pending, running, passed, failed
}

/// How a stored `by` ("minion" or "mate") reads to people and agents: the board's mate is the captain now, but saved
/// missions keep "mate".
enum RunnerName {
    static func shown(_ by: String) -> String { by == "mate" ? "captain" : by }
}

/// One closing check's state and what it found. Run by the board's minion, or the captain when there is none.
struct MissionCheck: Codable, Hashable, Identifiable {
    var kind: MissionCheckKind
    var state: MissionCheckState = .pending
    var summary: String = ""
    var findings: [String] = []
    /// "minion" or "mate": who runs it, then who reported it.
    var by: String?
    var at: Date?

    var id: String { kind.rawValue }
}

/// The Linear project milestone a mission mirrors on a Linear board with a project (docs/missions.md, "Linear").
/// Only the title and goal sync (as the milestone's name and description), and which issues are in it; the mission's
/// phase, stages and checks never go to Linear.
struct MissionLinear: Codable, Hashable {
    var milestoneID: String
    /// The project the milestone lives in. A board moved to another project gets a new milestone there.
    var projectID: String
    /// Where to open it (the project's page: milestones have no page of their own).
    var url: String?
    /// The name and description last written to or read from Linear. A side whose value differs from these changed
    /// it since, so no dirty flags are needed: Linear's change is taken unless the mission changed it too (local wins).
    var pushedName: String
    var pushedGoal: String
    var remoteUpdatedAt: Date?
}

// MARK: 4-Lens Scoping, Acceptance Chain, Amendments & Escapes (S5)

/// The four blast-radius lenses examined during mission scoping (adapted from Sindri SC5/SC7).
enum MissionScopeLens: String, Codable, Hashable, CaseIterable, Sendable {
    case code
    case productSurfaces = "product_surfaces"
    case relatedFeatures = "related_features"
    case history

    var label: String {
        switch self {
        case .code: "Code"
        case .productSurfaces: "Product surfaces"
        case .relatedFeatures: "Related features"
        case .history: "History"
        }
    }

    var shortLabel: String {
        switch self {
        case .code: "Code"
        case .productSurfaces: "Surfaces"
        case .relatedFeatures: "Related"
        case .history: "History"
        }
    }

    var systemImage: String {
        switch self {
        case .code: "chevron.left.forwardslash.chevron.right"
        case .productSurfaces: "macwindow"
        case .relatedFeatures: "point.3.connected.trianglepath.dotted"
        case .history: "clock.arrow.circlepath"
        }
    }
}

/// Coverage outcome for a single scoping lens.
enum MissionScopeStatus: String, Codable, Hashable, CaseIterable, Sendable {
    case covered
    case nothingFound = "nothing_found"
    case notSearched = "not_searched"

    var label: String {
        switch self {
        case .covered: "Covered"
        case .nothingFound: "Nothing found"
        case .notSearched: "Not searched"
        }
    }
}

/// Blast-radius coverage record for one scoping lens.
struct MissionScopeCoverage: Codable, Hashable, Identifiable, Sendable {
    var lens: MissionScopeLens
    var status: MissionScopeStatus
    var citations: [String] = []
    var limitReason: String? = nil

    var id: MissionScopeLens { lens }

    init(lens: MissionScopeLens, status: MissionScopeStatus, citations: [String] = [], limitReason: String? = nil) {
        self.lens = lens
        self.status = status
        self.citations = citations
        self.limitReason = limitReason
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        lens = try c.decode(MissionScopeLens.self, forKey: .lens)
        status = try c.decode(MissionScopeStatus.self, forKey: .status)
        citations = try c.decodeIfPresent([String].self, forKey: .citations) ?? []
        limitReason = try c.decodeIfPresent(String.self, forKey: .limitReason)
    }
}

/// Lifecycle state of an immutable acceptance criterion (`AC-1..N`).
enum MissionAcceptanceStatus: String, Codable, Hashable, CaseIterable, Sendable {
    case failing
    case passing
    case superseded

    var label: String {
        switch self {
        case .failing: "Failing"
        case .passing: "Passing"
        case .superseded: "Superseded"
        }
    }
}

/// One acceptance criterion in the immutable `AC-1..N` chain. Starts `failing` and flips to `passing`
/// ONLY with explicit per-AC `evidence` and `proofHeadSHA`, or to `superseded` via a UI-approved amendment.
struct MissionAcceptanceItem: Codable, Hashable, Identifiable, Sendable {
    var id: String
    var text: String
    var stageTag: String
    var proofSignal: String
    var status: MissionAcceptanceStatus = .failing
    var supersededBy: String? = nil
    var evidence: String? = nil
    var proofHeadSHA: String? = nil
    var verifiedAt: Date? = nil

    init(
        id: String,
        text: String,
        stageTag: String,
        proofSignal: String,
        status: MissionAcceptanceStatus = .failing,
        supersededBy: String? = nil,
        evidence: String? = nil,
        proofHeadSHA: String? = nil,
        verifiedAt: Date? = nil
    ) {
        self.id = id
        self.text = text
        self.stageTag = stageTag
        self.proofSignal = proofSignal
        self.status = status
        self.supersededBy = supersededBy
        self.evidence = evidence
        self.proofHeadSHA = proofHeadSHA
        self.verifiedAt = verifiedAt
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        text = try c.decode(String.self, forKey: .text)
        stageTag = try c.decode(String.self, forKey: .stageTag)
        proofSignal = try c.decode(String.self, forKey: .proofSignal)
        status = try c.decodeIfPresent(MissionAcceptanceStatus.self, forKey: .status) ?? .failing
        supersededBy = try c.decodeIfPresent(String.self, forKey: .supersededBy)
        evidence = try c.decodeIfPresent(String.self, forKey: .evidence)
        proofHeadSHA = try c.decodeIfPresent(String.self, forKey: .proofHeadSHA)
        verifiedAt = try c.decodeIfPresent(Date.self, forKey: .verifiedAt)
    }

    /// True ONLY when this passing AC's linked stage has an open PR whose `headRefOid` advanced past
    /// the AC's recorded `proofHeadSHA` (falling back to the stage's `proofHeadSHA` when absent).
    func isProofStale(stageProofHeadSHA: String? = nil, currentHeadSHA: String?, prIsOpen: Bool) -> Bool {
        guard status == .passing, prIsOpen,
              let current = currentHeadSHA?.trimmingCharacters(in: .whitespacesAndNewlines), !current.isEmpty
        else { return false }
        let rawRecorded = (proofHeadSHA?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false)
            ? proofHeadSHA
            : stageProofHeadSHA
        guard let recorded = rawRecorded?.trimmingCharacters(in: .whitespacesAndNewlines), !recorded.isEmpty
        else { return false }
        return !MissionStage.shasMatch(recorded, current)
    }

    /// Short SHA diff (e.g. `abc1234 → def5678`) when `isProofStale` is true; nil otherwise.
    func staleSHADiff(stageProofHeadSHA: String? = nil, currentHeadSHA: String?, prIsOpen: Bool) -> String? {
        guard isProofStale(stageProofHeadSHA: stageProofHeadSHA, currentHeadSHA: currentHeadSHA, prIsOpen: prIsOpen),
              let current = currentHeadSHA else { return nil }
        let rawRecorded = (proofHeadSHA?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false)
            ? proofHeadSHA
            : stageProofHeadSHA
        guard let recorded = rawRecorded else { return nil }
        return "\(MissionStage.shortSHA(recorded)) → \(MissionStage.shortSHA(current))"
    }
}

/// Named Codable replacement entry inside a `MissionAmendment` superseding an existing AC item.
struct MissionACSupersession: Codable, Hashable, Identifiable, Sendable {
    var id: String
    var replacementID: String
    var replacementText: String
    var stageTag: String
    var proofSignal: String
}

/// Named Codable stage brief update carried by a `MissionAmendment` and applied only upon UI human approval.
struct MissionStageBriefUpdate: Codable, Hashable, Identifiable, Sendable {
    var stageTag: String
    var brief: String

    var id: String { stageTag }
}

/// Approval state of a frozen-plan amendment. MCP can only create `.pending`; only SwiftUI can resolve it.
enum MissionAmendmentStatus: String, Codable, Hashable, CaseIterable, Sendable {
    case pending
    case approved
    case rejected

    var label: String {
        switch self {
        case .pending: "Pending"
        case .approved: "Approved"
        case .rejected: "Rejected"
        }
    }
}

/// A proposed or resolved amendment to a frozen mission plan.
struct MissionAmendment: Codable, Hashable, Identifiable, Sendable {
    var seq: Int
    var reason: String
    var affectedStages: [String]
    var summary: String
    var supersedesAC: [MissionACSupersession]? = nil
    var updatedBriefs: [MissionStageBriefUpdate]? = nil
    var status: MissionAmendmentStatus = .pending
    var proposedAt: Date = .now
    var approvedAt: Date? = nil

    var id: Int { seq }

    init(
        seq: Int,
        reason: String,
        affectedStages: [String],
        summary: String,
        supersedesAC: [MissionACSupersession]? = nil,
        updatedBriefs: [MissionStageBriefUpdate]? = nil,
        status: MissionAmendmentStatus = .pending,
        proposedAt: Date = .now,
        approvedAt: Date? = nil
    ) {
        self.seq = seq
        self.reason = reason
        self.affectedStages = affectedStages
        self.summary = summary
        self.supersedesAC = supersedesAC
        self.updatedBriefs = updatedBriefs
        self.status = status
        self.proposedAt = proposedAt
        self.approvedAt = approvedAt
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        seq = try c.decode(Int.self, forKey: .seq)
        reason = try c.decode(String.self, forKey: .reason)
        affectedStages = try c.decodeIfPresent([String].self, forKey: .affectedStages) ?? []
        summary = try c.decode(String.self, forKey: .summary)
        supersedesAC = try c.decodeIfPresent([MissionACSupersession].self, forKey: .supersedesAC)
        updatedBriefs = try c.decodeIfPresent([MissionStageBriefUpdate].self, forKey: .updatedBriefs)
        status = try c.decodeIfPresent(MissionAmendmentStatus.self, forKey: .status) ?? .pending
        proposedAt = try c.decodeIfPresent(Date.self, forKey: .proposedAt) ?? .now
        approvedAt = try c.decodeIfPresent(Date.self, forKey: .approvedAt)
    }
}

/// Category of an escape discovered during Build (something missed during scoping, design, or planning).
enum MissionEscapeKind: String, Codable, Hashable, CaseIterable, Sendable {
    case scope
    case design
    case plan

    var label: String {
        switch self {
        case .scope: "Scope"
        case .design: "Design"
        case .plan: "Plan"
        }
    }
}

/// A recorded escape discovered during a stage's execution.
struct MissionEscape: Codable, Hashable, Identifiable, Sendable {
    var id: UUID = UUID()
    var stageTag: String
    var kind: MissionEscapeKind
    var description: String
    var recordedAt: Date = .now

    init(id: UUID = UUID(), stageTag: String, kind: MissionEscapeKind, description: String, recordedAt: Date = .now) {
        self.id = id
        self.stageTag = stageTag
        self.kind = kind
        self.description = description
        self.recordedAt = recordedAt
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(UUID.self, forKey: .id) ?? UUID()
        stageTag = try c.decode(String.self, forKey: .stageTag)
        kind = try c.decode(MissionEscapeKind.self, forKey: .kind)
        description = try c.decode(String.self, forKey: .description)
        recordedAt = try c.decodeIfPresent(Date.self, forKey: .recordedAt) ?? .now
    }
}

/// A goal on one board: planned with the user, then built as cards. See docs/missions.md.
struct Mission: Codable, Hashable, Identifiable {
    var id: UUID = UUID()
    var title: String
    var goal: String
    var phase: MissionPhase = .proposed
    var autonomy: MissionAutonomy = .pauseEachStage
    /// A Linear milestone or project the mission follows, by name.
    var milestone: String?
    var decisions: [MissionDecision] = []
    /// What the mate had to assume. Kept apart from decisions until the user decides them.
    var agentDefaults: [String] = []
    var questions: [MissionQuestion] = []
    /// The mate's working notes for this mission.
    var notes: String?
    /// The submitted plan: a short summary, then the stages that become cards on approval.
    var plan: String?
    /// Monotonic plan submission revision, incremented on every `clawban_submit_plan`. Optional so older saved missions decode.
    var planRevision: Int?
    var stages: [MissionStage] = []
    var review: MissionReview?
    /// When Clawban asked a second thread to vet the plan; cleared when the plan changes.
    var reviewRequestedAt: Date?
    /// The closing checks (performance sweep, bug sweep), once the mission reaches Checks.
    var checks: [MissionCheck] = []
    /// When Clawban asked the minion (or captain) to run the checks; nil until the request has been sent, so a failed send
    /// is tried again. Cleared by Run checks again.
    var checkRequestedAt: Date?
    /// The branch this mission's cards start their worktrees from, in place of the board's base branch; nil uses the
    /// board's. A mission that lands staged PRs on an integration branch sets it to that branch.
    var baseBranch: String?
    /// The Linear milestone this mission mirrors, once made (see `MissionLinear`).
    var linear: MissionLinear?
    /// Mirror the mission to a Linear milestone (on a Linear board with a project). Opt in: off until the user turns it
    /// on in the mission's header, and nothing is written to Linear for the mission before that. Turning it off stops
    /// syncing and leaves the milestone in Linear as it is.
    var syncToLinear: Bool = false
    /// Why sync stopped on its own (the milestone was deleted in Linear), shown until the user turns it on again.
    var linearNote: String?
    /// The mission's canvas (a `MateCanvas` id on the board): the high-level plan the mate keeps current. The chat
    /// shows only a compact list and links to it.
    var canvasID: String?
    /// The mission's own mate: a thread started at Start planning (or handed the mission when its tab first opens) that
    /// holds the whole conversation about this mission, so the board's captain stays free for the rest of the board. nil
    /// until one is started; older saved missions have none and the board captain keeps them until handed off.
    var mate: MateLink?
    /// 4-lens blast-radius scoping coverage recorded during Plan. Optional so older saved missions decode.
    var scoping: [MissionScopeCoverage]?
    /// Immutable `AC-1..N` acceptance chain. Optional so older saved missions decode.
    var acceptance: [MissionAcceptanceItem]?
    /// Canonical SHA-256 digest of the plan frozen at human approval (`approveMission`). Immutable once set.
    var originalPlanDigest: String?
    /// Canonical SHA-256 digest replaying approved amendments in `seq` order. Equals `originalPlanDigest` until amended.
    var effectivePlanDigest: String?
    /// When the plan was frozen by the user's approval.
    var frozenAt: Date?
    /// Proposed and human-resolved amendments against the frozen plan.
    var amendments: [MissionAmendment]?
    /// Escapes discovered during Build (scope, design, or plan gaps).
    var escapes: [MissionEscape]?
    /// Explicit session-bound provenance for this mission's latest handoff digest. Never bumped by proof arrival.
    /// Optional so older saved missions decode.
    var handoffDigest: HandoffDigestProvenance? = nil
    var createdAt: Date = .now
    var updatedAt: Date = .now

    var isOpen: Bool { phase.isOpen }
    var isFrozen: Bool { originalPlanDigest != nil }
    var allScoping: [MissionScopeCoverage] { scoping ?? [] }
    var allAcceptance: [MissionAcceptanceItem] { acceptance ?? [] }
    var allAmendments: [MissionAmendment] { amendments ?? [] }
    var pendingAmendments: [MissionAmendment] { allAmendments.filter { $0.status == .pending } }
    var allEscapes: [MissionEscape] { escapes ?? [] }
    var isWaitingOnUser: Bool { phase == .proposed || phase == .approve || !questions.isEmpty || !pendingAmendments.isEmpty }

    /// The build found something the plan didn't settle: the mate asked a new decision, so the mission shows Plan again
    /// until the user answers. The stored phase stays Build (the cards already exist).
    var isReplanning: Bool { phase == .build && !questions.isEmpty }
    /// The step the stepper highlights.
    var shownPhase: MissionPhase { isReplanning ? .planning : phase }

    /// True when a completed review exists for the current `planRevision` (or any review on legacy unversioned missions).
    var hasCompletedReviewForCurrentRevision: Bool {
        guard let review else { return false }
        if let current = planRevision {
            return review.planRevision == current
        }
        return true
    }

    /// True when a minion board is waiting on a review for the current `planRevision` (missing, running, or stale),
    /// and the current review is not `.blocked`.
    func isWaitingForMinionReview(hasMinion: Bool) -> Bool {
        guard hasMinion, phase == .approve, !stages.isEmpty else { return false }
        guard review?.effectiveVerdict != .blocked else { return false }
        return !hasCompletedReviewForCurrentRevision
    }

    /// The user can approve the plan (minionless context): it has stages and the effective vet verdict didn't block it.
    var canApprove: Bool {
        canApprove(hasMinion: false, overridePendingReview: false)
    }

    /// Whether Approve is allowed given whether the board has a minion and whether the user explicitly chose
    /// "Approve anyway" while a minion review is pending or missing. `.blocked` is never overridable.
    func canApprove(hasMinion: Bool, overridePendingReview: Bool = false) -> Bool {
        guard phase == .approve, !stages.isEmpty else { return false }
        guard review?.effectiveVerdict != .blocked else { return false }
        if hasMinion && !overridePendingReview {
            return hasCompletedReviewForCurrentRevision
        }
        return true
    }

    /// Whether the secondary "Approve anyway" override should be offered on the Approve card
    /// (minion boards while the current `planRevision` review is pending or missing; never when `.blocked`).
    func canApproveAnyway(hasMinion: Bool) -> Bool {
        isWaitingForMinionReview(hasMinion: hasMinion)
    }

    /// Both closing checks passed.
    var allChecksPassed: Bool { !checks.isEmpty && Set(checks.map(\.kind)) == Set(MissionCheckKind.allCases) && checks.allSatisfy { $0.state == .passed } }
    var anyCheckFailed: Bool { checks.contains { $0.state == .failed } }
    /// A check hasn't reported yet (not started, or running).
    var anyCheckUnfinished: Bool {
        MissionCheckKind.allCases.contains { k in checks.first { $0.kind == k }.map { $0.state == .pending || $0.state == .running } ?? true }
    }
    /// The user may close a mission in Checks without waiting for every check to pass.
    var canFinishAnyway: Bool { phase == .checks && (anyCheckFailed || anyCheckUnfinished) }

    func check(_ kind: MissionCheckKind) -> MissionCheck? { checks.first { $0.kind == kind } }

    /// Both checks present, in order (a mission that reached Checks some other way may have none yet).
    mutating func ensureChecks() {
        for kind in MissionCheckKind.allCases where !checks.contains(where: { $0.kind == kind }) {
            checks.append(MissionCheck(kind: kind))
        }
        checks.sort { MissionCheckKind.allCases.firstIndex(of: $0.kind)! < MissionCheckKind.allCases.firstIndex(of: $1.kind)! }
    }

    static func stageTag(_ index: Int) -> String { "S\(index + 1)" }

    /// The next free decision number.
    var nextDecisionNumber: Int { (decisions.map(\.number).max() ?? 0) + 1 }

    /// Records the user's answer to `questionID` as the next numbered decision and removes the question.
    /// Returns the decision, or nil when that question is no longer pending.
    @discardableResult
    mutating func answer(_ questionID: UUID, with text: String, at date: Date = .now) -> MissionDecision? {
        let answer = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !answer.isEmpty, let i = questions.firstIndex(where: { $0.id == questionID }) else { return nil }
        let d = MissionDecision(number: nextDecisionNumber, question: questions[i].question, answer: answer, answeredAt: date)
        questions.remove(at: i)
        decisions.append(d)
        updatedAt = date
        return d
    }
}

extension Mission {
    /// Every field but the id, title and goal may be missing from saved data (older builds didn't write them).
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(UUID.self, forKey: .id) ?? UUID()
        title = try c.decode(String.self, forKey: .title)
        goal = try c.decode(String.self, forKey: .goal)
        phase = try c.decodeIfPresent(MissionPhase.self, forKey: .phase) ?? .proposed
        autonomy = try c.decodeIfPresent(MissionAutonomy.self, forKey: .autonomy) ?? .pauseEachStage
        milestone = try c.decodeIfPresent(String.self, forKey: .milestone)
        decisions = try c.decodeIfPresent([MissionDecision].self, forKey: .decisions) ?? []
        agentDefaults = try c.decodeIfPresent([String].self, forKey: .agentDefaults) ?? []
        questions = try c.decodeIfPresent([MissionQuestion].self, forKey: .questions) ?? []
        notes = try c.decodeIfPresent(String.self, forKey: .notes)
        plan = try c.decodeIfPresent(String.self, forKey: .plan)
        planRevision = try c.decodeIfPresent(Int.self, forKey: .planRevision)
        stages = try c.decodeIfPresent([MissionStage].self, forKey: .stages) ?? []
        review = try c.decodeIfPresent(MissionReview.self, forKey: .review)
        reviewRequestedAt = try c.decodeIfPresent(Date.self, forKey: .reviewRequestedAt)
        checks = try c.decodeIfPresent([MissionCheck].self, forKey: .checks) ?? []
        checkRequestedAt = try c.decodeIfPresent(Date.self, forKey: .checkRequestedAt)
        baseBranch = try c.decodeIfPresent(String.self, forKey: .baseBranch)
        linear = try c.decodeIfPresent(MissionLinear.self, forKey: .linear)
        syncToLinear = try c.decodeIfPresent(Bool.self, forKey: .syncToLinear) ?? false
        linearNote = try c.decodeIfPresent(String.self, forKey: .linearNote)
        canvasID = try c.decodeIfPresent(String.self, forKey: .canvasID)
        mate = try c.decodeIfPresent(MateLink.self, forKey: .mate)
        scoping = try c.decodeIfPresent([MissionScopeCoverage].self, forKey: .scoping)
        acceptance = try c.decodeIfPresent([MissionAcceptanceItem].self, forKey: .acceptance)
        originalPlanDigest = try c.decodeIfPresent(String.self, forKey: .originalPlanDigest)
        effectivePlanDigest = try c.decodeIfPresent(String.self, forKey: .effectivePlanDigest)
        frozenAt = try c.decodeIfPresent(Date.self, forKey: .frozenAt)
        amendments = try c.decodeIfPresent([MissionAmendment].self, forKey: .amendments)
        escapes = try c.decodeIfPresent([MissionEscape].self, forKey: .escapes)
        handoffDigest = try c.decodeIfPresent(HandoffDigestProvenance.self, forKey: .handoffDigest)
        createdAt = try c.decodeIfPresent(Date.self, forKey: .createdAt) ?? .now
        updatedAt = try c.decodeIfPresent(Date.self, forKey: .updatedAt) ?? .now
    }
}

enum Missions {
    /// Most missions a board keeps open at once.
    static let openLimit = 8
    /// Most decisions waiting on the user at once in one mission; more would bury the thread.
    static let pendingQuestionLimit = 3
    static let maxOptions = 4
    /// Most stages in one plan. A bigger job is two missions.
    static let maxStages = 12
    /// Settings key for how many mission stages may run at once (Settings → Captain & Daily → Missions).
    static let maxParallelStagesKey = "missionMaxParallelStages"
    /// How many stages run at once when the user hasn't chosen.
    static let defaultMaxParallelStages = 2
    /// Maximum number of mission stages allowed to run concurrently in isolated worktrees: the user's setting,
    /// else `defaultMaxParallelStages`. Stages still only run together when their write scopes don't overlap.
    static var maxParallelStages: Int { maxParallelStages(.standard) }

    static func maxParallelStages(_ defaults: UserDefaults) -> Int {
        maxParallelStages(chosen: defaults.integer(forKey: maxParallelStagesKey))
    }

    /// The limit for a stored value. Views that show the limit pass their `@AppStorage(maxParallelStagesKey)` value,
    /// so they redraw when the setting changes and still show what the start gate enforces.
    static func maxParallelStages(chosen: Int) -> Int {
        guard chosen > 0 else { return defaultMaxParallelStages }
        return min(chosen, maxStages)
    }
    /// Maximum number of cross-lens disagreements recorded per mission plan review.
    static let maxReviewDisagreements = 10
    /// Maximum number of acceptance criteria accepted on a mission plan.
    static let maxAcceptanceItems = 40
    /// Maximum number of frozen-plan amendments tracked per mission.
    static let maxAmendments = 30
    /// Maximum number of `supersedes_ac` entries per amendment.
    static let maxSupersedesPerAmendment = 20
    /// Maximum number of recorded build escapes per mission.
    static let maxEscapes = 50
    /// Maximum character length for a stage brief supplied in `updated_briefs`.
    static let maxStageBriefLength = 16_000
    /// The checks a mission runs after its cards are done. They are checks, not PRs.
    static let closingChecks = ["Performance sweep", "Bug sweep"]

    /// The mission named by `value` (id, or title or goal matched loosely), among `list`.
    static func find(_ value: String?, in list: [Mission], live: UUID?) -> Mission? {
        let raw = (value ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if raw.isEmpty {
            if let live, let m = list.first(where: { $0.id == live && $0.isOpen }) { return m }
            let open = list.filter(\.isOpen)
            return open.count == 1 ? open[0] : nil
        }
        if let id = UUID(uuidString: raw), let m = list.first(where: { $0.id == id }) { return m }
        let n = normalize(raw)
        let exact = list.filter { normalize($0.title) == n }
        if exact.count == 1 { return exact[0] }
        let partial = list.filter { normalize($0.title).contains(n) || normalize($0.goal).contains(n) }
        return partial.count == 1 ? partial[0] : nil
    }

    static func normalize(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }

    /// A short name from a goal: its first words.
    static func title(from goal: String) -> String {
        let words = goal.split(whereSeparator: \.isWhitespace).prefix(6).joined(separator: " ")
        return words.count > 40 ? String(words.prefix(40)) + "…" : words
    }

    /// Cards in `mission` that are in a Done column, and how many it has.
    static func progress(of mission: Mission, cards: [Card], board: Board) -> (done: Int, total: Int) {
        let doneColumns = Set(board.columns.lazy.filter { $0.role == .done }.map(\.id))
        var done = 0, total = 0
        for c in cards where c.missionID == mission.id && !c.pendingArchive {
            total += 1
            if doneColumns.contains(c.columnID) { done += 1 }
        }
        return (done, total)
    }

    /// Progress for every mission on `board` in a single O(C_b + K) pass.
    static func progressByMission(cards: [Card], board: Board) -> [UUID: (done: Int, total: Int)] {
        let doneColumns = Set(board.columns.lazy.filter { $0.role == .done }.map(\.id))
        var out: [UUID: (done: Int, total: Int)] = [:]
        for c in cards where !c.pendingArchive {
            guard let mid = c.missionID else { continue }
            var p = out[mid] ?? (0, 0)
            p.total += 1
            if doneColumns.contains(c.columnID) { p.done += 1 }
            out[mid] = p
        }
        return out
    }

    // MARK: Board filter

    /// The board's cards when it shows only `missionID`'s ("Show on board"); nil shows them all. One comparison per
    /// card, nothing else, since it runs whenever a column lays out.
    static func filter(cards: [Card], missionID: UUID?) -> [Card] {
        guard let missionID else { return cards }
        return cards.filter { $0.missionID == missionID }
    }

    /// The mission the board is filtered to: `id`, while it is an open mission of `missions` (a proposal can't be).
    static func boardFilter(_ id: UUID?, in missions: [Mission]) -> Mission? {
        guard let id else { return nil }
        return missions.first { $0.id == id && $0.isOpen && $0.phase != .proposed }
    }

    /// The ids of `missions` a board filter may stay on.
    static func filterable(_ missions: [Mission]) -> Set<UUID> {
        Set(missions.filter { $0.isOpen && $0.phase != .proposed }.map(\.id))
    }

    // MARK: Build

    /// The card behind stage `stage`.
    static func card(for stage: MissionStage, in cards: [Card]) -> Card? {
        stage.cardID.flatMap { id in cards.first { $0.id == id && !$0.pendingArchive } }
    }

    /// Pre-index active cards by id once so stage/build loops stay O(1) per stage.
    static func activeCardsByID(_ cards: [Card]) -> [UUID: Card] {
        var map: [UUID: Card] = [:]
        map.reserveCapacity(cards.count)
        for c in cards where !c.pendingArchive { map[c.id] = c }
        return map
    }

    static func doneColumnIDs(in board: Board) -> Set<UUID> {
        var set = Set<UUID>()
        for col in board.columns where col.role == .done { set.insert(col.id) }
        return set
    }

    /// A stage's status, from its card: in a Done column (or all its PRs merged) is merged; an open PR is PR open;
    /// an agent on the card is working; otherwise not started.
    static func stageStatus(_ stage: MissionStage, card: Card?, board: Board) -> StageStatus {
        stageStatus(stage, card: card, doneColumns: doneColumnIDs(in: board))
    }

    static func stageStatus(_ stage: MissionStage, card: Card?, doneColumns: Set<UUID>) -> StageStatus {
        guard let card else { return .notStarted }
        if doneColumns.contains(card.columnID) || card.agent?.allPRsDone == true { return .merged }
        guard let agent = card.agent else { return .notStarted }
        return agent.hasOpenPR ? .prOpen : .working
    }

    /// The PR to show for a stage: its open one, else the latest.
    static func pullRequest(of card: Card?) -> PullRequestRef? {
        let prs = card?.agent?.pullRequests ?? []
        return prs.last { $0.state == "open" } ?? prs.last
    }

    static func statuses(of mission: Mission, cards: [Card], board: Board) -> [StageStatus] {
        let byID = activeCardsByID(cards)
        return statuses(of: mission, cardsByID: byID, doneColumns: doneColumnIDs(in: board))
    }

    static func statuses(of mission: Mission, cardsByID: [UUID: Card], doneColumns: Set<UUID>) -> [StageStatus] {
        mission.stages.map { stage in
            let c = stage.cardID.flatMap { cardsByID[$0] }
            return stageStatus(stage, card: c, doneColumns: doneColumns)
        }
    }

    // MARK: DAG & Waves

    /// 1-based Wave numbers aligned with `mission.stages.indices`.
    static func waves(of mission: Mission) -> [Int] {
        MissionPlanValidator.waveNumbers(for: mission.stages)
    }

    /// Stages grouped into ascending 1-based Waves, preserving stage order within each Wave.
    static func waveGroups(of mission: Mission) -> [(wave: Int, indices: [Int])] {
        MissionPlanValidator.waveGroups(for: mission.stages)
    }

    /// True when at least one Wave contains more than one stage (parallel execution).
    static func hasParallelWaves(_ mission: Mission) -> Bool {
        waveGroups(of: mission).contains { $0.indices.count > 1 }
    }

    /// True when any stage declares explicit DAG metadata (`depStageIDs`, `writeScopes`, or `size`).
    static func hasDAGMetadata(_ mission: Mission) -> Bool {
        mission.stages.contains { $0.depStageIDs != nil || !($0.writeScopes ?? []).isEmpty || $0.size != nil }
    }

    /// Explicit DAG dependency tags (e.g. `["S1", "S2"]`) for `stageIndex`, or empty for legacy linear / root stages.
    static func dependencyTags(of stageIndex: Int, in mission: Mission) -> [String] {
        guard mission.stages.indices.contains(stageIndex),
              let depIDs = mission.stages[stageIndex].depStageIDs, !depIDs.isEmpty else { return [] }
        let indexByID = Dictionary(uniqueKeysWithValues: mission.stages.enumerated().map { ($0.element.id, $0.offset) })
        let indices = Array(Set(depIDs.compactMap { indexByID[$0] }.filter { $0 != stageIndex })).sorted()
        return indices.map { Mission.stageTag($0) }
    }

    /// Direct prerequisite stage indices of `stageIndex`: explicit `depStageIDs` when set, else `[stageIndex - 1]` for legacy linear stages.
    static func directPrerequisites(of stageIndex: Int, in mission: Mission) -> [Int] {
        guard mission.stages.indices.contains(stageIndex) else { return [] }
        if let depIDs = mission.stages[stageIndex].depStageIDs {
            let indexByID = Dictionary(uniqueKeysWithValues: mission.stages.enumerated().map { ($0.element.id, $0.offset) })
            return Array(Set(depIDs.compactMap { indexByID[$0] }.filter { $0 != stageIndex })).sorted()
        }
        return stageIndex > 0 ? [stageIndex - 1] : []
    }

    /// The lowest 1-based Wave that still has an unmerged stage, or nil when all stages are merged.
    static func currentWave(of mission: Mission, cards: [Card], board: Board) -> Int? {
        let st = statuses(of: mission, cards: cards, board: board)
        return waveGroups(of: mission).first { group in group.indices.contains { st[$0] != .merged } }?.wave
    }

    /// The first unmerged stage in Wave order (preserves linear order for legacy missions).
    static func currentStage(of mission: Mission, cards: [Card], board: Board) -> Int? {
        let st = statuses(of: mission, cards: cards, board: board)
        for group in waveGroups(of: mission) {
            if let idx = group.indices.first(where: { st[$0] != .merged }) {
                return idx
            }
        }
        return nil
    }

    /// The next Wave eligible for Continue under `pause_each_stage`: all earlier waves have PRs up or merged,
    /// and this Wave (`wave >= 2`) has at least one `.notStarted` stage. One Continue authorizes the whole Wave.
    struct ContinuableWave: Equatable {
        /// 1-based Wave number (>= 2).
        var wave: Int
        /// Stage indices in this Wave that are still `.notStarted` (ascending).
        var stageIndices: [Int]
        /// All stage indices belonging to this Wave (ascending).
        var allWaveStageIndices: [Int]
        /// Direct prerequisite stage indices in earlier waves for `stageIndices` (ascending).
        var prerequisiteIndices: [Int]
        /// True when every prerequisite of `stageIndices` is merged.
        var prerequisitesMerged: Bool
        /// True when at least one stage in `stageIndices` has `continuedAt == nil` (still needs user's Continue).
        var needsContinue: Bool

        var primaryStageIndex: Int { stageIndices[0] }
        var isMultiStage: Bool { allWaveStageIndices.count > 1 || stageIndices.count > 1 }
        var stageTagsLabel: String { stageIndices.map { Mission.stageTag($0) }.joined(separator: ", ") }
        var targetLabel: String {
            isMultiStage ? "Wave \(wave) (\(stageTagsLabel))" : Mission.stageTag(primaryStageIndex)
        }
    }

    /// With autonomy "pause after each stage", the next Wave the user can authorize with a single Continue.
    static func continuableWave(_ mission: Mission, cards: [Card], board: Board) -> ContinuableWave? {
        guard mission.phase == .build, mission.autonomy == .pauseEachStage, mission.questions.isEmpty else { return nil }
        return continuableWave(mission, statuses: statuses(of: mission, cards: cards, board: board))
    }

    static func continuableWave(_ mission: Mission, statuses st: [StageStatus]) -> ContinuableWave? {
        guard mission.phase == .build, mission.autonomy == .pauseEachStage, mission.questions.isEmpty else { return nil }
        let groups = waveGroups(of: mission)
        for group in groups {
            let notStarted = group.indices.filter { st[$0] == .notStarted }
            if notStarted.isEmpty {
                // Earlier wave must have every stage at least PR open or merged before offering the next wave.
                guard group.indices.allSatisfy({ st[$0] == .prOpen || st[$0] == .merged }) else { return nil }
                continue
            }
            // Wave 1 is authorized upon plan approval and never waits on Continue (including slot-refill siblings).
            guard group.wave >= 2 else { return nil }
            var prereqSet = Set<Int>()
            for idx in notStarted {
                for p in directPrerequisites(of: idx, in: mission) { prereqSet.insert(p) }
            }
            let prereqs = prereqSet.sorted()
            let prereqsMerged = prereqs.allSatisfy { st[$0] == .merged }
            let needsContinue = notStarted.contains { mission.stages[$0].continuedAt == nil }
            return ContinuableWave(
                wave: group.wave,
                stageIndices: notStarted,
                allWaveStageIndices: group.indices,
                prerequisiteIndices: prereqs,
                prerequisitesMerged: prereqsMerged,
                needsContinue: needsContinue
            )
        }
        return nil
    }

    /// With autonomy "pause after each stage", the primary stage index of the next continuable Wave (nil when none).
    static func continuable(_ mission: Mission, cards: [Card], board: Board) -> Int? {
        continuableWave(mission, cards: cards, board: board)?.primaryStageIndex
    }

    static func continuable(_ mission: Mission, statuses st: [StageStatus]) -> Int? {
        continuableWave(mission, statuses: st)?.primaryStageIndex
    }

    /// What Clawban owes the mate about a mission's build right now: a stage's PR just came up, a stage merged and the next
    /// stage(s) can start, or every stage merged.
    struct BuildNote: Equatable {
        enum Kind: Equatable { case checkpoint(stageID: UUID), merged(stageID: UUID), allMerged }
        var missionID: UUID
        var kind: Kind
        var message: String
        /// A notification for the user when the build now waits on them (a paused wave asks them to Continue).
        var userNote: String? = nil
    }

    /// Stage indices that must be merged before `stageIndex` may start.
    /// Legacy stages (`depStageIDs == nil`) depend on all earlier stages (`0..<stageIndex`); explicit DAG stages depend on `depStageIDs`.
    static func prerequisites(of stageIndex: Int, in mission: Mission) -> [Int] {
        guard mission.stages.indices.contains(stageIndex) else { return [] }
        if let depIDs = mission.stages[stageIndex].depStageIDs {
            let indexByID = Dictionary(uniqueKeysWithValues: mission.stages.enumerated().map { ($0.element.id, $0.offset) })
            return Array(Set(depIDs.compactMap { indexByID[$0] }.filter { $0 != stageIndex })).sorted()
        }
        return stageIndex > 0 ? Array(0..<stageIndex) : []
    }

    /// Whether a prerequisite stage is confirmed merged:
    /// - PR-backed stages require confirmed merged PR state (at least one merged, none open/draft/unknown),
    ///   rather than merely being dragged to Done.
    /// - PR-less stages accept being in a Done column.
    static func isPrerequisiteMerged(_ stage: MissionStage, card: Card?, doneColumns: Set<UUID>,
                                     details: (String) -> PRDetails? = { _ in nil }) -> Bool {
        guard let card else { return false }
        let prs = card.agent?.pullRequests ?? []
        if prs.isEmpty {
            return doneColumns.contains(card.columnID)
        }
        var anyMerged = false
        for pr in prs {
            switch PRLogic.state(pr, details(pr.url)) {
            case .merged:
                anyMerged = true
            case .closed:
                break
            case .open, .draft, .unknown:
                return false
            }
        }
        return anyMerged
    }

    /// Effective worktree isolation setting for `card` on `board`, honoring explicit `useWorktree`.
    private static func effectiveUsesWorktree(card: Card?, board: Board, requested: Bool?) -> Bool {
        if let requested { return requested }
        if let card, (card.effectiveRuntime ?? board.effectiveRuntime) == .rex {
            return AppStore.effectiveRex(card, board)?.usesWorktrees ?? true
        }
        if let card {
            return AppStore.effectiveT3(card, board)?.usesWorktrees ?? true
        }
        if board.effectiveRuntime == .rex {
            return board.rex?.usesWorktrees ?? true
        }
        return board.t3?.usesWorktrees ?? true
    }

    /// Stage indices on `mission` that are currently active (live agent or starting in flight).
    static func activeMissionStageIndices(
        in mission: Mission,
        cardsByID: [UUID: Card],
        startingCardIDs: Set<UUID> = []
    ) -> [Int] {
        mission.stages.indices.filter { idx in
            guard let cid = mission.stages[idx].cardID else { return false }
            if startingCardIDs.contains(cid) { return true }
            return cardsByID[cid]?.agent?.isLive == true
        }
    }

    /// Selects up to `maxParallelStages - activeIndices.count` compatible stages from `candidates` that can run concurrently
    /// with `activeIndices` and with each other (serializing stages with nil/empty `writeScopes`).
    static func selectDispatchBatch(
        from candidates: [Int],
        in mission: Mission,
        activeIndices: [Int]
    ) -> (startNow: [Int], queued: [Int]) {
        let cap = maxParallelStages
        var selected: [Int] = []
        var queued: [Int] = []
        let activeHasUnknownScope = activeIndices.contains { (mission.stages[$0].writeScopes ?? []).isEmpty }

        for idx in candidates {
            if activeIndices.count + selected.count >= cap {
                queued.append(idx)
                continue
            }
            let running = activeIndices + selected
            if running.isEmpty {
                selected.append(idx)
                continue
            }
            let scopes = mission.stages[idx].writeScopes ?? []
            if activeHasUnknownScope || scopes.isEmpty || selected.contains(where: { (mission.stages[$0].writeScopes ?? []).isEmpty }) {
                queued.append(idx)
                continue
            }
            let conflicts = running.contains { other in
                let otherScopes = mission.stages[other].writeScopes ?? []
                return MissionPlanValidator.scopesOverlap(
                    scopes, stageA: Mission.stageTag(idx),
                    otherScopes, stageB: Mission.stageTag(other)
                ) != nil
            }
            if conflicts {
                queued.append(idx)
            } else {
                selected.append(idx)
            }
        }
        return (selected, queued)
    }

    /// Normalizes a stage brief / card notes string for frozen brief-drift comparisons.
    static func normalizeBrief(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// True when `mission` has a human-approved amendment (`status == .approved && approvedAt != nil`)
    /// covering `stageTag` (case-insensitive).
    static func hasApprovedAmendment(for stageTag: String, in mission: Mission) -> Bool {
        mission.allAmendments.contains { a in
            a.status == .approved && a.approvedAt != nil
                && a.affectedStages.contains { $0.caseInsensitiveCompare(stageTag) == .orderedSame }
        }
    }

    /// Returns a refusal reason when `clawban_start_agent` must not start `cardID` for `mission`, or nil when allowed.
    /// Enforces:
    /// 1. `isReplanning == false`
    /// 2. Frozen stage brief-drift guard (`card.notes` matches the stage's approved frozen brief)
    /// 3. All DAG/linear `prerequisites` confirmed merged
    /// 4. Active + `startingCardIDs` mission stages `< maxParallelStages`
    /// 5. When launching a parallel sibling (`activeOthers >= 1`): isolated worktrees enabled (`worktree != false`),
    ///    non-empty `writeScopes` on both stages (unknown scopes serialize), and non-overlapping `writeScopes`.
    static func startGateRefusal(
        for cardID: UUID,
        in mission: Mission,
        cards: [Card],
        board: Board,
        startingCardIDs: Set<UUID> = [],
        useWorktree: Bool? = nil,
        details: (String) -> PRDetails? = { _ in nil }
    ) -> String? {
        if mission.isReplanning {
            let count = mission.questions.count
            return "Mission \"\(mission.title)\" is replanning (\(count) unanswered decision\(count == 1 ? "" : "s") waiting on the user). "
                + "Don't start new stage agents until the user answers."
        }
        guard let stageIndex = mission.stages.firstIndex(where: { $0.cardID == cardID }) else { return nil }
        let byID = activeCardsByID(cards)
        let doneCols = doneColumnIDs(in: board)
        let targetStage = mission.stages[stageIndex]
        let targetTag = Mission.stageTag(stageIndex)

        // 0. Frozen brief-drift guard: card.notes must match the stage's approved frozen brief.
        if mission.isFrozen, let targetCard = byID[cardID] {
            if normalizeBrief(targetCard.notes) != normalizeBrief(targetStage.brief) {
                return "Cannot start \(targetTag) \"\(targetStage.title)\" on mission \"\(mission.title)\": "
                    + "card notes drifted from the approved frozen brief. Restore the card's notes to match the frozen stage brief, "
                    + "or propose a plan amendment (`clawban_update_mission` with `pending_amendment` + `updated_briefs`) "
                    + "for the user to approve in the Clawban UI."
            }
        }

        // 1. Prerequisite merge gate (DAG-aware).
        let prereqs = prerequisites(of: stageIndex, in: mission)
        if !prereqs.isEmpty {
            var unmerged: [String] = []
            for idx in prereqs {
                guard mission.stages.indices.contains(idx) else { continue }
                let st = mission.stages[idx]
                let c = st.cardID.flatMap { byID[$0] }
                if !isPrerequisiteMerged(st, card: c, doneColumns: doneCols, details: details) {
                    let tag = Mission.stageTag(idx)
                    if let pr = pullRequest(of: c) {
                        let prState = PRLogic.state(pr, details(pr.url)).rawValue
                        unmerged.append("\(tag) \"\(st.title)\" (PR #\(pr.number) is \(prState))")
                    } else {
                        unmerged.append("\(tag) \"\(st.title)\" (not merged)")
                    }
                }
            }
            if !unmerged.isEmpty {
                return "Cannot start \(targetTag) \"\(targetStage.title)\" on mission \"\(mission.title)\": "
                    + "prerequisite stage\(unmerged.count == 1 ? "" : "s") not yet merged: "
                    + unmerged.joined(separator: ", ") + ". Wait for the user to merge before starting dependent stages."
            }
        }

        // 2. Parallel concurrency cap (active + startingCardIDs < maxParallelStages).
        let activeOthers = activeMissionStageIndices(in: mission, cardsByID: byID, startingCardIDs: startingCardIDs)
            .filter { $0 != stageIndex }
        guard !activeOthers.isEmpty else { return nil }
        let activeLabels = activeOthers.map { "\(Mission.stageTag($0)) \"\(mission.stages[$0].title)\"" }.joined(separator: ", ")
        if activeOthers.count >= maxParallelStages {
            return "Cannot start \(targetTag) \"\(targetStage.title)\" on mission \"\(mission.title)\": "
                + "parallel stage cap (\(maxParallelStages)) reached (\(activeLabels) already active or starting). "
                + "Wait for an active stage to finish before starting another."
        }

        // 3. Parallel sibling safety: isolated worktree required.
        let targetCard = byID[cardID]
        if !effectiveUsesWorktree(card: targetCard, board: board, requested: useWorktree) {
            return "Cannot start \(targetTag) \"\(targetStage.title)\" in parallel with \(activeLabels): "
                + "isolated worktrees must be enabled (`worktree` cannot be false) when running concurrent mission stages."
        }

        // 4. Parallel sibling safety: unknown writeScopes serialize, overlapping writeScopes refuse.
        let targetScopes = targetStage.writeScopes ?? []
        if targetScopes.isEmpty {
            return "Cannot start \(targetTag) \"\(targetStage.title)\" in parallel with \(activeLabels): "
                + "\(targetTag) has unknown write_scopes and must run serialized (wait for active stage to finish)."
        }
        for otherIdx in activeOthers {
            let otherTag = Mission.stageTag(otherIdx)
            let otherScopes = mission.stages[otherIdx].writeScopes ?? []
            if otherScopes.isEmpty {
                return "Cannot start \(targetTag) \"\(targetStage.title)\" in parallel with \(otherTag) \"\(mission.stages[otherIdx].title)\": "
                    + "\(otherTag) has unknown write_scopes and must run serialized."
            }
            if let overlap = MissionPlanValidator.scopesOverlap(targetScopes, stageA: targetTag, otherScopes, stageB: otherTag) {
                return "Cannot start \(targetTag) \"\(targetStage.title)\" in parallel with \(otherTag): \(overlap)"
            }
        }
        return nil
    }

    /// Resolves the stage's current PR head SHA and whether that PR is open, for `MissionStage.isProofStale`.
    static func proofPRState(for stage: MissionStage, card: Card?, details: (String) -> PRDetails?) -> (currentHeadSHA: String?, prIsOpen: Bool) {
        let prs = card?.agent?.pullRequests ?? []
        let pr: PullRequestRef?
        if let url = stage.proofPRURL, let matched = prs.first(where: { $0.url == url }) {
            pr = matched
        } else {
            pr = pullRequest(of: card)
        }
        guard let pr else {
            if let url = stage.proofPRURL, let d = details(url) {
                return (d.headSHA, d.state.lowercased() == "open")
            }
            return (nil, false)
        }
        let d = details(pr.url)
        let state = PRLogic.state(pr, d)
        return (d?.headSHA, state == .open || state == .draft)
    }

    /// Maps uppercased AC id -> stale SHA diff (`abc1234 → def5678`) for passing ACs whose linked stage
    /// has an open PR whose `headRefOid` advanced past the recorded proof SHA.
    static func staleAcceptanceDiffs(
        for mission: Mission,
        cardLookup: (UUID) -> Card?,
        details: (String) -> PRDetails?
    ) -> [String: String] {
        guard !mission.allAcceptance.isEmpty, !mission.stages.isEmpty else { return [:] }
        var prStateByStageTag: [String: (stageProofSHA: String?, currentHeadSHA: String?, prIsOpen: Bool)] = [:]
        prStateByStageTag.reserveCapacity(mission.stages.count)
        for (idx, st) in mission.stages.enumerated() {
            let stageCard = st.cardID.flatMap { cardLookup($0) }.flatMap { $0.pendingArchive ? nil : $0 }
            let prState = proofPRState(for: st, card: stageCard, details: details)
            prStateByStageTag[Mission.stageTag(idx).uppercased()] = (st.proofHeadSHA, prState.currentHeadSHA, prState.prIsOpen)
        }
        var out: [String: String] = [:]
        for item in mission.allAcceptance where item.status == .passing {
            guard let state = prStateByStageTag[item.stageTag.uppercased()] else { continue }
            if let diff = item.staleSHADiff(
                stageProofHeadSHA: state.stageProofSHA,
                currentHeadSHA: state.currentHeadSHA,
                prIsOpen: state.prIsOpen
            ) {
                out[item.id.uppercased()] = diff
            }
        }
        return out
    }

    /// Pure: the notes due for `board`'s missions in Build. Each is due once.
    /// - Checkpoint: a stage's PR is up (its agent isn't mid-run). Under `pause_each_stage`, once a Wave's stages all
    ///   have PRs up or merged, asks the user for one Continue authorizing the entire next Wave.
    /// - Merged: a stage merged and unblocked one or more authorized dependent stages (or freed a parallel slot inside an
    ///   already-authorized Wave for a queued sibling).
    /// - All merged: one note, and the mission moves to Checks.
    /// None while a decision waits on the user. Merging itself is never automated.
    static func buildNotes(board: Board, cards: [Card], startingCardIDs: Set<UUID> = [],
                           details: (String) -> PRDetails? = { _ in nil }) -> [BuildNote] {
        buildNotes(board: board, cardsByID: activeCardsByID(cards), doneColumns: doneColumnIDs(in: board),
                   startingCardIDs: startingCardIDs, details: details)
    }

    static func buildNotes(board: Board, cardsByID: [UUID: Card], doneColumns: Set<UUID>,
                           startingCardIDs: Set<UUID> = [],
                           details: (String) -> PRDetails? = { _ in nil }) -> [BuildNote] {
        var notes: [BuildNote] = []
        for m in board.allMissions where m.phase == .build && !m.stages.isEmpty && m.stages.allSatisfy({ $0.cardID != nil }) {
            guard m.questions.isEmpty else { continue }
            let st = statuses(of: m, cardsByID: cardsByID, doneColumns: doneColumns)
            if st.allSatisfy({ $0 == .merged }) {
                notes.append(BuildNote(missionID: m.id, kind: .allMerged,
                                       message: allMergedMessage(m, runner: board.minion != nil ? "minion" : "mate")))
                continue
            }
            let waveNums = waves(of: m)
            let cw = continuableWave(m, statuses: st)
            let activeIndices = activeMissionStageIndices(in: m, cardsByID: cardsByID, startingCardIDs: startingCardIDs)

            // Ready, authorized `.notStarted` stages in wave order.
            let readyAuthorized: [Int] = waveGroups(of: m).flatMap(\.indices).filter { idx in
                guard st[idx] == .notStarted else { return false }
                let authorized = waveNums[idx] == 1 || m.autonomy == .runToEnd || m.stages[idx].continuedAt != nil
                guard authorized else { return false }
                return prerequisites(of: idx, in: m).allSatisfy { st[$0] == .merged }
            }

            var claimedForStart = Set<Int>()
            var continueNotified = false

            for (i, stage) in m.stages.enumerated() {
                let card = stage.cardID.flatMap { cardsByID[$0] }
                var emittedMerge = false

                if st[i] == .merged, stage.mergedNoteAt == nil {
                    // 1. Stages directly unlocked by stage `i` (where `i` is the canonical highest-index prereq carrier).
                    let unlocked = readyAuthorized.filter { k in
                        guard !claimedForStart.contains(k) else { return false }
                        let prereqs = directPrerequisites(of: k, in: m)
                        return prereqs.max() == i
                    }
                    // 2. Slot-refill stages in the same Wave whose earlier-wave prereqs already sent their merge note (or Wave 1).
                    let refills = readyAuthorized.filter { k in
                        guard !claimedForStart.contains(k), !unlocked.contains(k) else { return false }
                        guard waveNums[k] == waveNums[i] else { return false }
                        let prereqs = directPrerequisites(of: k, in: m)
                        return prereqs.isEmpty || prereqs.contains(where: { m.stages[$0].mergedNoteAt != nil })
                    }
                    let candidates = unlocked + refills
                    if !candidates.isEmpty {
                        let batch = selectDispatchBatch(from: candidates, in: m, activeIndices: activeIndices)
                        if !batch.startNow.isEmpty {
                            for k in batch.startNow { claimedForStart.insert(k) }
                            notes.append(BuildNote(
                                missionID: m.id,
                                kind: .merged(stageID: stage.id),
                                message: mergedMessage(m, stageIndex: i, startNow: batch.startNow, queued: batch.queued, card: card)
                            ))
                            emittedMerge = true
                        }
                    }
                }

                if !emittedMerge, stage.checkpointAt == nil, st[i] == .prOpen || st[i] == .merged {
                    if st[i] == .prOpen, card?.agent?.status.isActive == true { continue }
                    let asksContinue = (cw != nil && cw!.needsContinue && !continueNotified && cw!.wave > waveNums[i])
                    // A stage found already merged only needs a checkpoint when the user must press Continue for the next wave.
                    if st[i] == .merged, !asksContinue { continue }
                    if asksContinue { continueNotified = true }
                    let prState = proofPRState(for: stage, card: card, details: details)
                    let currentHeadSHA = (st[i] != .merged && prState.prIsOpen) ? prState.currentHeadSHA : nil
                    notes.append(BuildNote(
                        missionID: m.id,
                        kind: .checkpoint(stageID: stage.id),
                        message: checkpointMessage(
                            m, stageIndex: i, card: card, merged: st[i] == .merged,
                            continuableWave: asksContinue ? cw : nil,
                            statuses: st, currentHeadSHA: currentHeadSHA
                        ),
                        userNote: asksContinue ? continueNote(m, stageIndex: i, wave: cw!, merged: st[i] == .merged) : nil
                    ))
                }
            }
        }
        return notes
    }

    // MARK: Proof from the PR

    /// Proof captured atomically from a stage's PR description together with its source PR URL and head SHA.
    struct CapturedProof: Equatable, Hashable, Sendable {
        var text: String
        var prURL: String
        var headSHA: String?
    }

    /// Pure: the proofs to take from the stages' PR descriptions, by stage id. A stage with no proof gets its PR's Proof
    /// section; one whose proof came from the PR gets the section again ONLY when the description text changed (never
    /// stamping a newer SHA onto unchanged proof text). Proof the mate recorded is never replaced. Reads only PR details
    /// already fetched (no GitHub calls of its own).
    static func capturedProofs(_ m: Mission, cards: [Card], details: (String) -> PRDetails?) -> [UUID: CapturedProof] {
        guard m.phase == .build else { return [:] }
        return capturedProofs(m, cardsByID: activeCardsByID(cards), details: details)
    }

    static func capturedProofs(_ m: Mission, cardsByID: [UUID: Card], details: (String) -> PRDetails?) -> [UUID: CapturedProof] {
        guard m.phase == .build else { return [:] }
        var out: [UUID: CapturedProof] = [:]
        for stage in m.stages {
            guard !stage.hasProof || stage.proofFromPR,
                  let card = stage.cardID.flatMap({ cardsByID[$0] }) else { continue }
            // The PR the Build card shows first, then the card's other PRs, newest first.
            let prs = card.agent?.pullRequests ?? []
            let shown = pullRequest(of: card)
            let ordered = (shown.map { [$0] } ?? []) + prs.reversed().filter { $0.url != shown?.url }
            var hit: CapturedProof?
            for ref in ordered {
                if let d = details(ref.url), let text = d.proofText, !text.isEmpty {
                    hit = CapturedProof(text: text, prURL: ref.url, headSHA: d.headSHA)
                    break
                }
            }
            guard let hit, hit.text != stage.proof else { continue }
            out[stage.id] = hit
        }
        return out
    }

    // MARK: Messages to the mate

    /// The proof line of a note to the mate: stale warning on open PRs, recorded, taken from the PR, or record it now.
    static func proofLine(_ stage: MissionStage, tag: String, currentHeadSHA: String? = nil, prIsOpen: Bool = false) -> String {
        if let diff = stage.staleSHADiff(currentHeadSHA: currentHeadSHA, prIsOpen: prIsOpen) {
            return "Proof stale for \(tag) (\(diff); commits were pushed after proof was recorded). "
                + "Re-verify in the running app and update `## Proof` on the PR or call `clawban_stage_proof`. "
        }
        return stage.proofFromPR
            ? "Its proof was taken from the PR description. "
            : stage.hasProof
            ? "Its proof is recorded. "
            : "No proof is recorded for \(tag) yet: record it now with `clawban_stage_proof` (stage \(tag): the steps run in the "
                + "running app, what was seen, and a screenshot path; ask its agent if you don't have them). The user sees it missing "
                + "on the Build card. "
    }

    /// A stage's PR is up (or merged): record proof if it's missing, then stop or wait, by the mission's autonomy and DAG waves.
    static func checkpointMessage(
        _ m: Mission,
        stageIndex i: Int,
        card: Card?,
        merged: Bool,
        continuableWave cw: ContinuableWave? = nil,
        statuses st: [StageStatus]? = nil,
        currentHeadSHA: String? = nil
    ) -> String {
        let tag = Mission.stageTag(i), stage = m.stages[i]
        let pr = pullRequest(of: card)
        let waveNums = waves(of: m)
        let myWave = waveNums[i]
        var s = "[Clawban] Mission \"\(m.title)\": \(tag) \"\(stage.title)\" "
        if let pr { s += "has PR #\(pr.number) \(merged ? "merged" : "up") (\(pr.url)). " } else { s += merged ? "is merged. " : "has its PR up. " }
        s += proofLine(stage, tag: tag, currentHeadSHA: currentHeadSHA, prIsOpen: !merged)

        // Dependent stages directly waiting on stage `i` (or later waves).
        let directDeps = m.stages.indices.filter { directPrerequisites(of: $0, in: m).contains(i) }
        let laterWaveExists = waveNums.contains { $0 > myWave }
        let sameWaveUnfinished = st.map { statuses in
            m.stages.indices.filter { $0 != i && waveNums[$0] == myWave && (statuses[$0] == .working || statuses[$0] == .notStarted) }
        } ?? []

        if m.autonomy == .pauseEachStage, let cw {
            let target = cw.targetLabel
            let continueArg = cw.isMultiStage ? "W\(cw.wave)" : Mission.stageTag(cw.primaryStageIndex)
            let cardTitle = cw.isMultiStage ? "\"Continue to Wave \(cw.wave)\"" : "\"Continue to \(Mission.stageTag(cw.primaryStageIndex))\""
            s += "Autonomy is pause after each stage: STOP here and tell the user \(tag) is ready for them"
                + (merged ? "" : " to review and merge")
                + ". Clawban asks them in the chat with a \(cardTitle) card and a notification, so point them at "
                + "that card; never just tell them to go press Continue. If they tell you in the chat to go on, call "
                + "`clawban_update_mission` {continue: \"\(continueArg)\"} for them (one Continue authorizes \(target)). "
                + "Don't start \(target) until it's pressed (you'll get a [Clawban] message)."
        } else if !sameWaveUnfinished.isEmpty {
            let siblings = sameWaveUnfinished.map { Mission.stageTag($0) }.joined(separator: ", ")
            s += "Tell the user \(tag)'s PR is ready for them to merge. Wave \(myWave) still has \(siblings) in progress; "
                + "don't start dependent stages until their prerequisites merge."
        } else if !laterWaveExists && directDeps.isEmpty {
            s += "That is the last stage: tell the user it is ready for them to merge. The closing checks start once every stage is merged."
        } else if m.autonomy == .pauseEachStage {
            let nextTags = directDeps.isEmpty
                ? (i + 1 < m.stages.count ? Mission.stageTag(i + 1) : "the next wave")
                : directDeps.map { Mission.stageTag($0) }.joined(separator: ", ")
            s += "Autonomy is pause after each stage: STOP here and tell the user \(tag) is ready for them"
                + (merged ? "" : " to review and merge")
                + ". Don't start \(nextTags) until the user presses Continue."
        } else {
            let nextTags = directDeps.isEmpty
                ? (i + 1 < m.stages.count ? Mission.stageTag(i + 1) : "dependent stages")
                : directDeps.map { Mission.stageTag($0) }.joined(separator: ", ")
            let verb = directDeps.count > 1 ? "build" : "builds"
            s += "Autonomy is run to the end: tell the user \(tag)'s PR is ready for them to merge. \(nextTags) \(verb) on \(tag), so "
                + "don't start \(directDeps.count > 1 ? "them" : "it") yet; Clawban tells you when \(tag) is merged."
        }
        return s + " Never merge; merging is the user's call."
    }

    /// The notification for a paused wave: what's ready, and that the next stage/wave waits on their Continue.
    static func continueNote(_ m: Mission, stageIndex i: Int, wave cw: ContinuableWave? = nil, merged: Bool) -> String {
        let tag = Mission.stageTag(i)
        let target: String
        if let cw {
            target = cw.isMultiStage ? "Wave \(cw.wave) (\(cw.stageTagsLabel))" : Mission.stageTag(cw.primaryStageIndex)
        } else if i + 1 < m.stages.count {
            target = Mission.stageTag(i + 1)
        } else {
            target = "the next wave"
        }
        return "\(tag) \"\(MateNotifications.oneLine(m.stages[i].title, limit: 80))\" is "
            + (merged ? "merged" : "ready to review and merge") + ". Continue to \(target) when you're ready."
    }

    /// Run to the end (or Continue already pressed for the Wave): a stage merged, so ready stage(s) can start now.
    static func mergedMessage(_ m: Mission, stageIndex i: Int, startNow: [Int]? = nil, queued: [Int] = [], card: Card?) -> String {
        let tag = Mission.stageTag(i), stage = m.stages[i]
        let targets = startNow ?? (i + 1 < m.stages.count ? [i + 1] : [])
        var s = "[Clawban] Mission \"\(m.title)\": \(tag) \"\(stage.title)\" is merged. "
        if !stage.hasProof { s += proofLine(stage, tag: tag) }
        if targets.count == 1, let k = targets.first {
            let nextTag = Mission.stageTag(k)
            s += "Start \(nextTag) \"\(m.stages[k].title)\"'s agent now with `clawban_start_agent`"
            s += m.stages[k].cardID.map { " (card \($0.uuidString)). " } ?? ". "
        } else if targets.count > 1 {
            let list = targets.map { k in
                let c = m.stages[k].cardID.map { " (card \($0.uuidString))" } ?? ""
                return "\(Mission.stageTag(k)) \"\(m.stages[k].title)\"\(c)"
            }.joined(separator: "; ")
            s += "Start these \(targets.count) non-overlapping stages in parallel now with `clawban_start_agent` (isolated worktrees): \(list). "
        }
        if !queued.isEmpty {
            let qTags = queued.map { Mission.stageTag($0) }.joined(separator: ", ")
            s += "Remaining authorized stage\(queued.count == 1 ? "" : "s") (\(qTags)) wait for a parallel slot (cap \(maxParallelStages)) and will refill automatically as siblings merge — no extra Continue needed. "
        }
        s += "It must show the change working in the running app before its PR and put that in the PR's `## Proof` section, which "
            + "Clawban records; if it doesn't, record it with `clawban_stage_proof`. Clawban tells you when its PR is up. Never merge."
        return s
    }

    /// The user pressed Continue for a Wave (authorizing every `.notStarted` stage in that Wave): start ready stages
    /// (up to `maxParallelStages` in isolated worktrees) and wait for prerequisite merges on any remaining ones.
    static func continueMessage(
        _ m: Mission,
        wave cw: ContinuableWave,
        statuses st: [StageStatus],
        activeIndices: [Int] = []
    ) -> String {
        if !cw.isMultiStage, let i = cw.stageIndices.first, cw.prerequisiteIndices.count == 1, let prevIdx = cw.prerequisiteIndices.first {
            return continueMessage(m, stageIndex: i, cardID: m.stages[i].cardID, previousMerged: st[prevIdx] == .merged, previousIndex: prevIdx)
        }
        let allTags = cw.stageTagsLabel
        let ready = cw.stageIndices.filter { idx in
            prerequisites(of: idx, in: m).allSatisfy { st[$0] == .merged }
        }
        let waiting = cw.stageIndices.filter { !ready.contains($0) }
        let batch = selectDispatchBatch(from: ready, in: m, activeIndices: activeIndices)

        var s = "[Clawban] The user pressed Continue on mission \"\(m.title)\" for Wave \(cw.wave) (\(allTags)). "
            + "This authorizes the entire Wave \(cw.wave) (no separate Continue needed for siblings). "
        if !batch.startNow.isEmpty {
            let list = batch.startNow.map { k in
                let c = m.stages[k].cardID.map { " (card \($0.uuidString))" } ?? ""
                return "\(Mission.stageTag(k)) \"\(m.stages[k].title)\"\(c)"
            }.joined(separator: "; ")
            if batch.startNow.count == 1 {
                s += "Start \(list)'s agent now with `clawban_start_agent`. "
            } else {
                s += "Start up to \(batch.startNow.count) ready non-overlapping stages in parallel now with `clawban_start_agent` (isolated worktrees): \(list). "
            }
        }
        if !batch.queued.isEmpty {
            let qTags = batch.queued.map { Mission.stageTag($0) }.joined(separator: ", ")
            s += "Queued authorized Wave \(cw.wave) stage\(batch.queued.count == 1 ? "" : "s") (\(qTags)) wait for a parallel slot (cap \(maxParallelStages)) and will refill as siblings merge. "
        }
        if !waiting.isEmpty {
            let waitTags = waiting.map { Mission.stageTag($0) }.joined(separator: ", ")
            let unmergedPrereqs = Array(Set(waiting.flatMap { directPrerequisites(of: $0, in: m) }.filter { st[$0] != .merged })).sorted()
            let prereqTags = unmergedPrereqs.map { Mission.stageTag($0) }.joined(separator: ", ")
            s += "\(waitTags) wait\(waiting.count == 1 ? "s" : "") on \(prereqTags) to merge first (merging is the user's call); Clawban tells you as \(unmergedPrereqs.count == 1 ? "it merges" : "they merge"). "
        }
        s += "Show the change working in the running app before each PR, in the PR's `## Proof` section (Clawban records it; if it "
            + "isn't there, record it with `clawban_stage_proof`). Never merge."
        return s
    }

    /// Single-stage Continue message (linear missions and single-stage waves).
    static func continueMessage(_ m: Mission, stageIndex i: Int, cardID: UUID?, previousMerged: Bool, previousIndex: Int? = nil) -> String {
        let tag = Mission.stageTag(i)
        let prevIdx = previousIndex ?? max(0, i - 1)
        let prev = Mission.stageTag(prevIdx)
        var s = "[Clawban] The user pressed Continue on mission \"\(m.title)\" for \(tag) \"\(m.stages[i].title)\". "
        let start = "`clawban_start_agent`" + (cardID.map { " (card \($0.uuidString))" } ?? "")
        if previousMerged {
            s += "\(prev) is merged: start \(tag)'s agent now with \(start). "
        } else {
            s += "\(tag) builds on \(prev), and \(prev)'s PR hasn't merged yet. Start \(tag)'s agent with \(start) only after \(prev) "
                + "has merged. Until then tell the user \(tag) is waiting on that merge (merging is their call). Clawban tells you once "
                + "\(prev) merges. "
        }
        s += "Show the change working in the running app before its PR, in the PR's `## Proof` section (Clawban records it; if it "
            + "isn't there, record it with `clawban_stage_proof`). Never merge."
        return s
    }

    /// Every stage merged: the mission moves to Checks, and Clawban asks `runner` (the minion, else the captain) for the sweeps.
    static func allMergedMessage(_ m: Mission, runner: String = "mate") -> String {
        "[Clawban] Every stage of mission \"\(m.title)\" is merged; it moves to Checks. Clawban has asked the \(RunnerName.shown(runner)) "
            + (runner == "mate" ? "(you) " : "")
            + "to run the closing checks: " + closingChecks.joined(separator: " and ").lowercased()
            + " (they are checks, not PRs; don't open cards or PRs for them yourself). "
            + "Tell the user the build is merged and the checks are running."
    }

    // MARK: Closing checks

    /// What each sweep means, as the thread that runs it reads it.
    static func sweepMeaning(_ kind: MissionCheckKind) -> String {
        switch kind {
        case .performance:
            "Performance sweep (`performance`): look at the mission's merged PRs for regressions (main-thread work, extra "
                + "redraws, repeated network or disk work, unbounded lists, memory), and measure in the running app where you can; "
                + "report numbers when you have them."
        case .bugs:
            "Bug sweep (`bugs`): read every merged PR's diff together for bugs, edge cases and error paths, and for how the "
                + "stages fit together; run the tests."
        }
    }

    /// One line per stage for the sweeps: its card, its PR and its recorded proof.
    static func stageLines(_ m: Mission, cards: [Card], proofLimit: Int = 300, nonce: String? = nil) -> [String] {
        m.stages.enumerated().map { i, st in
            let card = card(for: st, in: cards)
            var s = "\(Mission.stageTag(i)) \"\(st.title)\""
            if let id = st.cardID { s += " (card \(id.uuidString))" }
            if let pr = pullRequest(of: card) { s += ", PR #\(pr.number) \(pr.url)" } else { s += ", no PR recorded" }
            if st.hasProof {
                let raw = String((st.proof ?? "").prefix(proofLimit))
                let rendered = nonce.map { MCPFencing.wrapInline(raw, nonce: $0) } ?? raw
                s += (st.proofFromPR ? ", proof (from PR): " : ", proof: ") + rendered
            } else {
                s += ", no proof recorded"
            }
            return s
        }
    }

    /// Asks the minion (else the captain) to run both closing checks, reading the build cold.
    static func checkRequest(_ m: Mission, cards: [Card], toMinion: Bool) -> String {
        let proofNonce = m.stages.contains(where: \.hasProof) ? MCPFencing.randomNonce() : nil
        var s = "[Clawban] Run the closing checks for mission \"\(m.title)\" (id \(m.id.uuidString)). Every stage is merged. "
        s += toMinion
            ? "You didn't build it, so read it with fresh eyes, as a reviewer looking for what the build got wrong. "
            : "This board has no minion, so run them yourself, rereading the build cold as a reviewer would. "
        s += "Goal: \(m.goal)."
        if !m.decisions.isEmpty {
            s += " The user's decisions (binding): " + m.decisions.map { "\($0.tag) \($0.answer)" }.joined(separator: "; ") + "."
        }
        s += " Stages: " + stageLines(m, cards: cards, nonce: proofNonce).joined(separator: " | ") + "."
        if let proofNonce {
            s += "\n" + MCPFencing.instruction(nonce: proofNonce) + "\n"
        } else {
            s += " "
        }
        s += "The checks: " + MissionCheckKind.allCases.map { sweepMeaning($0) }.joined(separator: " ")
        s += " Call `clawban_check_result` with only `mission` to read every stage, PR, proof and decision again. Then call it once "
            + "per check with `check` (performance or bugs), `result` (pass or fail), a one-line `summary`, and `findings` (each one "
            + "sentence, naming the stage and the file or number). Fail only for something that should be fixed before the mission "
            + "is called done. These are checks, not PRs: don't change code, and never open, merge or push anything. The user sees "
            + "each result on the mission's Checks card."
        return s
    }

    private static func resultLine(_ c: MissionCheck) -> String {
        let word = c.state == .passed ? "PASS" : c.state == .failed ? "FAIL" : "not reported yet"
        return "\(c.kind.label) \(word)" + (c.summary.isEmpty ? "" : ": " + c.summary)
    }

    /// Tells the captain what a sweep found (when the minion ran it).
    static func checkResultMessage(_ m: Mission, _ c: MissionCheck) -> String {
        var s = "[Clawban] The \(RunnerName.shown(c.by ?? "minion")) ran the \(c.kind.label.lowercased()) for mission \"\(m.title)\": "
            + (c.state == .passed ? "PASS" : "FAIL") + ". \(c.summary)"
        if !c.findings.isEmpty { s += " Findings: " + c.findings.joined(separator: " | ") }
        if c.state == .failed {
            s += " Tell the user what it found and propose fixes. Fixes are new cards: make them with `clawban_add_cards` and attach "
                + "them with `clawban_update_mission` add_cards; start their agents only once the user agrees. Never merge. "
                + "When the fix PRs have merged the user presses Run checks again; the mission is done only when both checks pass "
                + "or the user finishes it."
        } else if let other = MissionCheckKind.allCases.first(where: { $0 != c.kind }).flatMap({ m.check($0) }), other.state != .passed {
            s += " " + resultLine(other) + "."
        }
        return s
    }

    /// Both checks passed: the mission is done. The mate says so in the chat, so the user sees it before the tab goes away.
    static func doneMessage(_ m: Mission) -> String {
        "[Clawban] Mission \"\(m.title)\" is done: both closing checks passed. "
            + m.checks.map { resultLine($0) + "." }.joined(separator: " ")
            + " Its tab closes. Tell the user in the chat now that the mission is done, in a sentence or two, with what each check found."
            + " Don't start anything more for it."
    }

    /// The user pressed Finish anyway with a check failed or unfinished.
    static func finishedAnywayMessage(_ m: Mission) -> String {
        var s = "[Clawban] The user pressed Finish anyway on mission \"\(m.title)\": it is done, though not every check passed. "
            + m.checks.map { resultLine($0) + "." }.joined(separator: " ")
        let open = m.checks.filter { $0.state != .passed }.flatMap(\.findings)
        if !open.isEmpty { s += " Left open: " + open.joined(separator: " | ") + "." }
        return s + " Its tab closes. Confirm to the user in the chat that it is closed and what was left open. "
            + "Don't add cards or run the checks again unless they ask."
    }

    /// The user pressed Run checks again.
    static func rerunMessage(_ m: Mission, runner: String) -> String {
        "[Clawban] The user pressed Run checks again on mission \"\(m.title)\" (after fixes). Clawban has asked the \(RunnerName.shown(runner)) "
            + (runner == "mate" ? "(you) " : "") + "to run both checks again from the start; earlier results are cleared. "
            + "Tell the user they are running."
    }

    /// Tells the mate the user turned a proposal into a plan.
    static func startedMessage(_ m: Mission) -> String {
        "[Clawban] The user started planning mission \"\(m.title)\" (\(m.goal)). Autonomy: \(m.autonomy.label.lowercased()). "
            + "You are in the Plan phase: don't create cards or start agents for it yet. Ask one decision at a time with "
            + "`clawban_mission_ask`, and keep what you assume in `clawban_update_mission` agent_defaults. When the decisions are in, submit "
            + "the plan as stages with `clawban_submit_plan`; the cards are made only when the user approves it."
    }

    /// The user asked for the mission's canvas (it has none yet).
    static func canvasRequest(_ m: Mission) -> String {
        "[Clawban] The user asked for a canvas for mission \"\(m.title)\" (id \(m.id.uuidString)). Publish it with "
            + "`clawban_canvas_publish` {mission: \"\(m.id.uuidString)\", title, description, html}: the goal in one line, a "
            + "diagram of the stages and how they connect, the decisions so far, what's assumed, and where each stage "
            + "stands. Keep it current from now on, and reply in one line."
    }

    /// The user asked for the board's canvas (it has none yet), or for it to be brought up to date.
    static func boardCanvasRequest(_ board: Board, refresh: Bool) -> String {
        let main = board.mainCanvas
        let how = "`clawban_canvas_publish` {board: \"\(board.name)\", " + (main.map { "id: \"\($0.id)\", " } ?? "")
            + "title, description, favorite: true, html}"
        if refresh, let main {
            return "[Clawban] The user asked you to bring the board's canvas \"\(main.title)\" up to date. Read it with "
                + "`clawban_canvas_get` {id: \"\(main.id)\"}, check `clawban_board_status`, and publish it again with \(how): "
                + "what's running, what waits on the user, what's blocked, where each mission stands. Reply in one line."
        }
        return "[Clawban] The user asked for a canvas for the board: the page shown beside the board chat. Publish it with "
            + "\(how): the board's goal in one line, what's running, what waits on the user, what's blocked and by what, "
            + "where each mission stands, with a diagram of the plan. Keep it current after every `[Clawban]` event from "
            + "now on, and reply in one line."
    }

    static func declinedMessage(_ m: Mission) -> String {
        "[Clawban] The user said not now to mission \"\(m.title)\". Drop it; don't propose it again unless they ask."
    }

    /// The user pressed Cancel mission… on an open mission past Proposed. Running agents and open PRs were left alone;
    /// `keptCards` names the kept cards whose agent is still running, so the mate can tell the user.
    static func cancelledMessage(_ m: Mission, deletedCards: Int, keptCards: [String]) -> String {
        var s = "[Clawban] The user cancelled mission \"\(m.title)\" (it was in \(m.shownPhase.label)). Stop work on it: "
            + "start no more agents for it, add no cards, and don't propose it again unless they ask. Its cards are no "
            + "longer part of any mission."
        if deletedCards > 0 {
            s += " \(deletedCards) unstarted card\(deletedCards == 1 ? " was" : "s were") deleted."
        }
        if !keptCards.isEmpty {
            s += " These cards still have a running agent, which Clawban did not stop: "
                + keptCards.map { "\"\($0)\"" }.joined(separator: ", ")
                + ". Tell the user, and leave stopping them to them."
        }
        return s + " Confirm to the user in one line that the mission is cancelled."
    }

    /// A mission card that cancelling the mission may delete: nothing was ever started on it. No agent was ever
    /// attached (no agent thread now or before, so no branch or worktree), it has no PR, the user hasn't taken it
    /// hands-off, and it isn't in a Done column. Everything else stays on the board when a mission is cancelled.
    static func isUnstarted(_ card: Card, board: Board) -> Bool {
        guard card.agent == nil, (card.pastThreadIDs ?? []).isEmpty, (card.labelledPRs ?? []).isEmpty,
              !card.isHandsOff, !card.pendingArchive else { return false }
        return board.columns.first(where: { $0.id == card.columnID })?.role != .done
    }

    /// What cancelling `m` would touch, for the confirmation: its cards, the ones it may delete, and the agents and
    /// PRs it leaves alone.
    struct CancelPreview: Equatable {
        var cardIDs: [UUID] = []
        var unstartedIDs: [UUID] = []
        /// Titles of the mission's cards whose agent is still working or waiting.
        var runningTitles: [String] = []
        var openPRs = 0
        /// Unstarted cards synced with Linear: deleting them archives their issues there.
        var unstartedLinear = 0

        var runningAgents: Int { runningTitles.count }
    }

    static func cancelPreview(_ m: Mission, cards: [Card], board: Board) -> CancelPreview {
        var p = CancelPreview()
        for c in cards where c.missionID == m.id && !c.pendingArchive {
            p.cardIDs.append(c.id)
            if isUnstarted(c, board: board) {
                p.unstartedIDs.append(c.id)
                if c.linear != nil && !c.isLocalOnly { p.unstartedLinear += 1 }
            }
            if let a = c.agent {
                if a.settled != true, a.status.isActive || a.status == .waiting { p.runningTitles.append(c.title) }
                p.openPRs += a.pullRequests.filter { $0.state != "merged" && $0.state != "closed" }.count
            }
        }
        return p
    }

    static func answerMessage(_ m: Mission, _ d: MissionDecision) -> String {
        "[Clawban] Decision \(d.tag) on mission \"\(m.title)\" (the user's words): \(d.question) -> \(d.answer)"
    }

    /// A pending question's tag for the mate: Q1, Q2, ... by position.
    static func questionTag(_ index: Int) -> String { "Q\(index + 1)" }

    /// The pending question `ref` names: its tag (Q1), its id, or its exact text (case and spacing ignored).
    static func findQuestion(_ ref: String, in m: Mission) -> MissionQuestion? {
        let raw = ref.trimmingCharacters(in: .whitespacesAndNewlines)
        if raw.uppercased().hasPrefix("Q"), let n = Int(raw.dropFirst()), m.questions.indices.contains(n - 1) {
            return m.questions[n - 1]
        }
        if let id = UUID(uuidString: raw) { return m.questions.first { $0.id == id } }
        let key = normalize(raw)
        return m.questions.first { normalize($0.question) == key }
    }

    /// The first line of the note Clawban appends to what the user sends a mission's mate while question cards wait
    /// on them. The chat hides it from the user's bubble (`MateTranscript.stripInboxNote`).
    static let questionsNoteMarker = "[Clawban] Question cards still waiting"

    /// The mission's pending question cards, appended to the user's message to its mate, so an answer typed in the
    /// chat (instead of on the card) clears the card. Empty when none wait.
    static func questionsNote(_ m: Mission) -> String {
        guard !m.questions.isEmpty else { return "" }
        let lines = m.questions.enumerated().map { i, q in "- \(questionTag(i)) \(MateNotifications.oneLine(q.question, limit: 200))" }
        return "\n\n\(questionsNoteMarker) on the user (don't re-ask them. If the message above answers one, record it "
            + "with clawban_update_mission {decided: [{question: \"Q1\", answer: their words}]}: it becomes the next "
            + "decision and the card goes away):\n" + lines.joined(separator: "\n")
    }

    /// One mission's next waiting decision, as the Board tab shows it: where the user is looking is where they're asked.
    struct WaitingAsk: Identifiable, Equatable {
        var mission: Mission
        var question: MissionQuestion
        /// How many of the mission's decisions wait, this one included.
        var waiting: Int
        var id: UUID { question.id }
    }

    /// Each open mission's first waiting decision, in board order: the Board tab asks these in place, so a user in
    /// the board's chat is asked there instead of having to find the mission's tab. One per mission, since a mission
    /// asks one decision at a time.
    static func waitingAsks(on board: Board) -> [WaitingAsk] {
        board.allMissions.compactMap { m in
            guard m.isOpen, m.phase != .proposed, let q = m.questions.first else { return nil }
            return WaitingAsk(mission: m, question: q, waiting: m.questions.count)
        }
    }

    /// A paused mission whose next Wave waits on the user's Continue, as the Board tab asks it.
    /// Keyed by mission + wave + primary stage ID so SwiftUI distinguishes Waves cleanly.
    struct ContinueAsk: Identifiable, Equatable {
        var mission: Mission
        /// 1-based Wave number that Continue authorizes.
        var wave: Int
        /// All `.notStarted` stage indices in this Wave (1 for linear, 1+ for parallel DAG).
        var stageIndices: [Int]
        /// Direct prerequisite stage indices in earlier waves for `stageIndices`.
        var prerequisiteIndices: [Int]
        /// Whether all prerequisites of `stageIndices` have merged; if not, dependent stages start once they merge.
        var previousMerged: Bool

        /// The first stage index in this continuable Wave.
        var stageIndex: Int { stageIndices[0] }
        var isMultiStage: Bool { stageIndices.count > 1 }
        var id: String { "\(mission.id.uuidString)-w\(wave)-\(mission.stages[stageIndex].id.uuidString)" }
    }

    /// Each paused mission (autonomy "pause after each stage") whose next Wave the user can authorize now and hasn't: the
    /// Board tab asks it as a card, so the user is prompted where they're looking instead of hunting for the Build card.
    static func continueAsks(on board: Board, cards: [Card]) -> [ContinueAsk] {
        continueAsks(on: board, cardsByID: activeCardsByID(cards), doneColumns: doneColumnIDs(in: board))
    }

    static func continueAsks(on board: Board, cardsByID: [UUID: Card], doneColumns: Set<UUID>) -> [ContinueAsk] {
        board.allMissions.compactMap { m in
            guard m.isOpen, m.phase == .build, !m.isReplanning else { return nil }
            let st = statuses(of: m, cardsByID: cardsByID, doneColumns: doneColumns)
            guard let cw = continuableWave(m, statuses: st), cw.needsContinue else { return nil }
            return ContinueAsk(
                mission: m,
                wave: cw.wave,
                stageIndices: cw.stageIndices,
                prerequisiteIndices: cw.prerequisiteIndices,
                previousMerged: cw.prerequisitesMerged
            )
        }
    }

    /// The first line of the note Clawban appends to what the user sends a mate while a paused mission's Continue waits.
    static let continueNoteMarker = "[Clawban] Missions waiting on Continue"

    /// Paused missions waiting on the user's Continue, appended to what the user sends the board's captain (every mission)
    /// or a mission's own mate (`only` its mission): the user is asked with a card in the chat, and may say "go on" instead.
    static func continueAsksNote(_ board: Board, cards: [Card], only missionID: UUID? = nil) -> String {
        let asks = continueAsks(on: board, cards: cards).filter { missionID == nil || $0.mission.id == missionID }
        guard !asks.isEmpty else { return "" }
        let lines = asks.map { a in
            if a.isMultiStage {
                let stageList = a.stageIndices.map { idx in
                    "\(Mission.stageTag(idx)) \"\(MateNotifications.oneLine(a.mission.stages[idx].title, limit: 80))\""
                }.joined(separator: ", ")
                return "- mission \"\(a.mission.title)\" (id \(a.mission.id.uuidString)): Continue to Wave \(a.wave) (\(stageList))"
            }
            return "- mission \"\(a.mission.title)\" (id \(a.mission.id.uuidString)): Continue to \(Mission.stageTag(a.stageIndex)) "
                + "\"\(MateNotifications.oneLine(a.mission.stages[a.stageIndex].title, limit: 120))\""
        }
        return "\n\n\(continueNoteMarker) on the user, shown as a \"Continue to …\" card on the Board tab (don't tell them "
            + "to go press Continue: point them at the card, or ask them. If the message above tells you to go on, press it "
            + "for them with clawban_update_mission {mission: \"<id>\", continue: \"S…\" or \"W…\"}):\n" + lines.joined(separator: "\n")
    }

    /// The first line of the note Clawban appends to what the user sends the board's captain while missions' question
    /// cards wait on them. The chat hides it from the user's bubble (`MateTranscript.stripInboxNote`).
    static let boardQuestionsNoteMarker = "[Clawban] Mission decisions waiting"

    /// Every open mission's waiting decisions, appended to the user's message to the board's captain: they're shown on
    /// the Board tab too, so the user may answer one there in their own words, or ask the board's captain about it.
    static func boardQuestionsNote(_ board: Board) -> String {
        let open = board.allMissions.filter { $0.isOpen && $0.phase != .proposed && !$0.questions.isEmpty }
        guard !open.isEmpty else { return "" }
        var lines: [String] = []
        for m in open {
            for (i, q) in m.questions.enumerated() {
                lines.append("- mission \"\(m.title)\" (id \(m.id.uuidString)) \(questionTag(i)) "
                             + MateNotifications.oneLine(q.question, limit: 200))
            }
        }
        return "\n\n\(boardQuestionsNoteMarker) on the user, shown as cards in this chat (don't re-ask them. If the "
            + "message above answers one, record it with clawban_update_mission {mission: \"<id>\", decided: [{question: "
            + "\"Q1\", answer: their words}]}: Clawban passes it to that mission's mate and the card goes away. If they "
            + "ask about one, help them decide; the mission's mate has the detail, reach it with "
            + "clawban_tell_mission_mate):\n" + lines.joined(separator: "\n")
    }

    /// The stages as the mate and the reviewer read them (includes Wave, deps, size and write_scopes when present).
    static func stageList(_ m: Mission) -> String {
        let waveNums = waves(of: m)
        let showDAG = hasDAGMetadata(m)
        return m.stages.enumerated().map { i, st in
            var s = showDAG ? "[W\(waveNums[i])] \(Mission.stageTag(i)) \(st.title)" : "\(Mission.stageTag(i)) \(st.title)"
            var meta: [String] = []
            let deps = dependencyTags(of: i, in: m)
            if !deps.isEmpty { meta.append("deps: \(deps.joined(separator: ", "))") }
            if let size = st.size, !size.isEmpty { meta.append("size: \(size)") }
            if let scopes = st.writeScopes, !scopes.isEmpty { meta.append("scopes: \(scopes.joined(separator: ", "))") }
            if !meta.isEmpty { s += " (\(meta.joined(separator: "; ")))" }
            return s
        }.joined(separator: "; ")
    }

    /// Asks the minion for the structured 5-lens vet pass. It reads the plan cold: it didn't write it.
    static func vetRequest(_ m: Mission) -> String {
        let rev = m.planRevision ?? 1
        var s = "[Clawban] Vet the plan for mission \"\(m.title)\" (plan_revision \(rev)) before the user approves it. You didn't write it, so read it "
            + "cold, as a reviewer looking for what would make the build go wrong. Goal: \(m.goal)."
        if let plan = m.plan, !plan.isEmpty { s += " Plan: \(plan)" }
        if !m.decisions.isEmpty {
            s += " The user's decisions (binding): " + m.decisions.map { "\($0.tag) \($0.answer)" }.joined(separator: "; ") + "."
        }
        if !m.agentDefaults.isEmpty { s += " Assumed, not decided: " + m.agentDefaults.joined(separator: "; ") + "." }
        s += " Stages (one card and one PR each): " + stageList(m) + "."
        s += " Read every stage's brief, deps, write_scopes, scoping, acceptance criteria, and `plan_revision` by calling "
            + "`clawban_review_plan` with only `mission`. Vet all 5 lenses (you may fan out to parallel read-only subagents, one per lens, then synthesize): "
            + "`product` (goal fit, scope, acceptance criteria), "
            + "`architecture` (stage DAG order, dependencies, write_scopes, failure modes), "
            + "`design` (UX clarity, empty/error/loading states, hierarchy), "
            + "`devex` (testability, debuggability, verification commands, maintainability), and "
            + "`security` (auth, trust boundaries, input/prose fencing, secrets, abuse cases). "
            + "Then call `clawban_review_plan` once with `plan_revision: \(rev)`, overall `verdict` (`pass`, `needs_work`, or `blocked`), "
            + "a one-line `summary`, `lenses` (all 5 unique lenses, each `{lens, verdict, summary, findings}`), "
            + "and `disagreements` (any tradeoffs or conflicts between lenses, e.g. \"Security vs DevEx: ...\"). "
            + "The effective verdict takes the max severity across overall `verdict` and every lens (`blocked > needs_work > pass`). "
            + "`blocked` is for a plan that would build the wrong thing or break something; don't edit the plan yourself."
        return s
    }

    /// Tells the mate what the reviewer found, always using `effectiveVerdict` and surfacing 5-lens results + disagreements.
    static func reviewMessage(_ m: Mission, _ r: MissionReview) -> String {
        let effective = r.effectiveVerdict
        let revSuffix = r.planRevision.map { " (rev \($0))" } ?? ""
        var s = "[Clawban] The \(RunnerName.shown(r.by)) vetted the plan for \"\(m.title)\"\(revSuffix): \(effective.label)."
        if effective != r.verdict {
            s += " (Rolled up from \(r.verdict.label) by max lens severity.)"
        }
        s += " \(r.summary)"
        if let lenses = r.lenses, !lenses.isEmpty {
            let breakdown = lenses.map { "\($0.lens.shortLabel) \($0.verdict.label)" }.joined(separator: ", ")
            s += " Lenses: \(breakdown)."
            let lensFindings = lenses.flatMap { lv in
                lv.findings.map { "[\(lv.lens.shortLabel)] \($0)" }
            }
            if !lensFindings.isEmpty {
                s += " Lens findings: " + lensFindings.joined(separator: " | ")
            }
        }
        if !r.findings.isEmpty { s += " Findings: " + r.findings.joined(separator: " | ") }
        if let disagreements = r.disagreements, !disagreements.isEmpty {
            s += " Disagreements: " + disagreements.joined(separator: " | ")
        }
        s += effective == .pass
            ? " The user sees it on the approve card."
            : " The user sees it on the approve card. Fix what you agree with and resubmit with `clawban_submit_plan`, "
                + "or tell the user why you'd keep it."
        return s
    }

    /// Tells the mate the plan is approved and the cards exist.
    static func approvedMessage(_ m: Mission, cards: [Card]) -> String {
        let waveNums = waves(of: m)
        let showDAG = hasDAGMetadata(m)
        let list = zip(m.stages.indices, cards).map { i, c -> String in
            let prefix = showDAG ? "[W\(waveNums[i])] " : ""
            let deps = dependencyTags(of: i, in: m)
            let depSuffix = deps.isEmpty ? "" : ", deps: \(deps.joined(separator: ", "))"
            return "\(prefix)\(Mission.stageTag(i)) \"\(c.title)\" (card \(c.id.uuidString)\(depSuffix))"
        }
        let wave1 = waveGroups(of: m).first?.indices ?? []
        let batch = selectDispatchBatch(from: wave1, in: m, activeIndices: [])
        let hasParallel = hasParallelWaves(m)
        var s = "[Clawban] The user approved the plan for mission \"\(m.title)\". Its cards now exist: "
            + list.joined(separator: "; ") + ". Build phase: one PR per card"
            + (hasParallel ? ", grouped into Waves (up to \(maxParallelStages) non-overlapping stages in parallel in isolated worktrees). " : ", in order. ")
            + "Each card's agent must show the change working in the running app before it opens its PR; green tests alone don't count. "
            + "The agent puts what was shown in its PR description under `## Proof` and Clawban records it for the stage; when a PR "
            + "has none, record it with `clawban_stage_proof`. Clawban tells you when each stage's PR is up. "
        if batch.startNow.count <= 1 {
            let startTag = batch.startNow.first.map { Mission.stageTag($0) } ?? "S1"
            s += m.autonomy == .pauseEachStage
                ? "Autonomy is pause after each stage: start \(startTag)'s agent with `clawban_start_agent`, and when its PR is up, stop and "
                    + "tell the user before starting the next" + (hasParallel ? " Wave (one Continue authorizes the whole next Wave)." : ".")
                : "Autonomy is run to the end: start \(startTag)'s agent with `clawban_start_agent`, and wait for Clawban's merge message "
                    + "before starting each dependent stage."
        } else {
            let startTags = batch.startNow.map { Mission.stageTag($0) }.joined(separator: ", ")
            let queuedNote = batch.queued.isEmpty ? "" : " (\(batch.queued.map { Mission.stageTag($0) }.joined(separator: ", ")) refill as slots open)."
            s += m.autonomy == .pauseEachStage
                ? "Autonomy is pause after each stage: start Wave 1's ready non-overlapping stages (\(startTags)) with `clawban_start_agent` in isolated worktrees\(queuedNote) When Wave 1's PRs are up, stop and wait for one Continue to authorize Wave 2."
                : "Autonomy is run to the end: start Wave 1's ready non-overlapping stages (\(startTags)) with `clawban_start_agent` in isolated worktrees\(queuedNote) Wait for Clawban's merge message before starting dependent stages."
        }
        s += " Never merge; merging is the user's call. If the build shows the plan is wrong (not a style or error-path issue), "
            + "stop that card and ask the user the new decision with `clawban_mission_ask`."
        return s
    }

    static func keepPlanningMessage(_ m: Mission, note: String?) -> String {
        var s = "[Clawban] The user wants to keep planning mission \"\(m.title)\" instead of approving it. It's back in Plan; "
            + "no cards were made."
        if let note, !note.isEmpty { s += " They said: \(note)" } else { s += " Ask them what's missing, one decision at a time." }
        return s + " Resubmit with `clawban_submit_plan` when it's ready."
    }

    /// Clean switching: the mate puts the mission it was on in its notes, then reads the new one.
    static func focusMessage(_ m: Mission, from old: Mission?) -> String {
        var s = "[Clawban] The user switched to mission \"\(m.title)\" (phase: \(m.phase.label))."
        if let old, old.id != m.id {
            s += " First save where \"\(old.title)\" stands in its notes with `clawban_update_mission`."
        }
        s += " Goal: \(m.goal)."
        if !m.decisions.isEmpty {
            s += " Decisions so far: " + m.decisions.map { "\($0.tag) \($0.answer)" }.joined(separator: "; ") + "."
        }
        if !m.questions.isEmpty { s += " \(m.questions.count) question(s) still wait on the user." }
        if let n = m.notes, !n.isEmpty { s += " Your notes: \(n)" }
        return s
    }

    /// Tells the mission's mate that the user approved or rejected a proposed plan amendment in the UI.
    static func amendmentResolvedMessage(_ m: Mission, _ a: MissionAmendment) -> String {
        let stages = a.affectedStages.joined(separator: ", ")
        if a.status == .approved {
            var s = "[Clawban] The user approved Amendment #\(a.seq) on mission \"\(m.title)\" (stages: \(stages)): \(a.summary)."
            if let eff = m.effectivePlanDigest {
                s += " Effective plan digest is now \(MissionPlanDigest.short(eff))."
            }
            if let sup = a.supersedesAC, !sup.isEmpty {
                let pairs = sup.map { "\($0.id) → \($0.replacementID)" }.joined(separator: ", ")
                s += " Superseded ACs: \(pairs)."
            }
            if let briefs = a.updatedBriefs, !briefs.isEmpty {
                let tags = briefs.map(\.stageTag).joined(separator: ", ")
                s += " Updated frozen stage brief(s) and card notes for: \(tags)."
            }
            return s
        }
        return "[Clawban] The user rejected Amendment #\(a.seq) on mission \"\(m.title)\" (stages: \(stages)): \(a.summary). "
            + "Keep the frozen plan as-is or propose a revised amendment if needed."
    }
}

extension AppStore {
    /// Takes proof from the PR descriptions of `boardID`'s missions in Build (`Missions.capturedProofs`). Returns how many
    /// stages changed; nothing is written when none did.
    @discardableResult
    func captureStageProofs(boardID: UUID, details: (String) -> PRDetails?, now: Date = .now) -> Int {
        guard let b = board(boardID) else { return 0 }
        let buildMissions = b.allMissions.filter { $0.phase == .build }
        guard !buildMissions.isEmpty else { return 0 }
        let byID = activeCardMap(in: boardID)
        var found: [UUID: [UUID: Missions.CapturedProof]] = [:]
        for m in buildMissions {
            let p = Missions.capturedProofs(m, cardsByID: byID, details: details)
            if !p.isEmpty { found[m.id] = p }
        }
        guard !found.isEmpty else { return 0 }
        var changed = 0
        updateMissions(boardID: boardID) { list in
            for k in list.indices {
                guard let proofs = found[list[k].id] else { continue }
                for i in list[k].stages.indices {
                    let st = list[k].stages[i]
                    // Checked again: the mate may have recorded proof since.
                    guard let captured = proofs[st.id], !st.hasProof || st.proofFromPR else { continue }
                    list[k].stages[i].proof = captured.text
                    list[k].stages[i].provedAt = now
                    list[k].stages[i].proofSource = MissionStage.fromPR
                    list[k].stages[i].proofPRURL = captured.prURL
                    list[k].stages[i].proofHeadSHA = captured.headSHA
                    // Explicit per-AC evidence only: structured AC pass lines in `## Proof` + non-empty headSHA.
                    if let sha = captured.headSHA?.trimmingCharacters(in: .whitespacesAndNewlines), !sha.isEmpty,
                       var items = list[k].acceptance, !items.isEmpty {
                        let stageTag = Mission.stageTag(i)
                        let extracted = PRProof.extractACEvidence(from: captured.text)
                        var acChanged = false
                        for entry in extracted {
                            if let acIdx = items.firstIndex(where: {
                                $0.id.caseInsensitiveCompare(entry.id) == .orderedSame
                                    && $0.stageTag.caseInsensitiveCompare(stageTag) == .orderedSame
                                    && $0.status != .superseded
                            }) {
                                items[acIdx].status = .passing
                                items[acIdx].evidence = String(entry.evidence.prefix(1000))
                                items[acIdx].proofHeadSHA = sha
                                items[acIdx].verifiedAt = now
                                acChanged = true
                            }
                        }
                        if acChanged { list[k].acceptance = items }
                    }
                    changed += 1
                }
                list[k].updatedAt = now
            }
        }
        return changed
    }

    /// The user pressed Continue: authorizes the entire next Wave (stamping `continuedAt` on all its `.notStarted` stages)
    /// and returns the message for the mate, or nil when nothing needs Continue.
    @discardableResult
    func continueMission(_ missionID: UUID, boardID: UUID, startingCardIDs: Set<UUID> = []) -> String? {
        guard let b = board(boardID), let m = b.allMissions.first(where: { $0.id == missionID }) else { return nil }
        let byID = activeCardMap(in: boardID)
        let st = Missions.statuses(of: m, cardsByID: byID, doneColumns: Missions.doneColumnIDs(in: b))
        guard let cw = Missions.continuableWave(m, statuses: st), cw.needsContinue else { return nil }
        let now = Date.now
        updateMissions(boardID: boardID) { list in
            guard let k = list.firstIndex(where: { $0.id == missionID }) else { return }
            for idx in cw.stageIndices where idx < list[k].stages.count {
                if list[k].stages[idx].continuedAt == nil {
                    list[k].stages[idx].continuedAt = now
                }
            }
            list[k].updatedAt = now
        }
        let activeIndices = Missions.activeMissionStageIndices(in: m, cardsByID: byID, startingCardIDs: startingCardIDs)
        return Missions.continueMessage(m, wave: cw, statuses: st, activeIndices: activeIndices)
    }

    /// The user approved `missionID`'s plan: one card per stage, in the board's first open column, linked to the
    /// mission, and the mission moves to Build. Returns the mission and its new cards, or nil when it can't be approved.
    /// On boards with a minion (`board.minion != nil`), requires a completed review for the current `planRevision`
    /// unless `overridePendingReview` is true (`.blocked` can never be overridden).
    @discardableResult
    func approveMission(_ missionID: UUID, boardID: UUID, overridePendingReview: Bool = false) -> (mission: Mission, cards: [Card])? {
        guard let b = board(boardID),
              let m = b.allMissions.first(where: { $0.id == missionID }),
              m.canApprove(hasMinion: b.minion != nil, overridePendingReview: overridePendingReview),
              let column = b.column(for: .todo) ?? b.column(for: .backlog) ?? b.columns.first(where: { !$0.hidden })
        else { return nil }
        let trimmedTitles = m.stages.map { $0.title.trimmingCharacters(in: .whitespacesAndNewlines) }
        guard trimmedTitles.allSatisfy({ !$0.isEmpty }) else { return nil }
        var made: [Card] = []
        var stages = m.stages
        var approved = m
        var anySyncs = false
        batch {
            var nextOrder = bottomSortOrder(in: boardID, column: column.id)
            for i in stages.indices {
                var card = Card(boardID: boardID, columnID: column.id, title: trimmedTitles[i],
                                notes: stages[i].brief, sortOrder: nextOrder)
                nextOrder += 1
                card.missionID = m.id
                card.dirty = Self.syncs(card, b)
                if card.dirty { anySyncs = true }
                appendCardDirect(card)
                stages[i].cardID = card.id
                made.append(card)
            }
            let approvedAt = Date.now
            updateMissions(boardID: boardID) { list in
                guard let i = list.firstIndex(where: { $0.id == missionID }) else { return }
                list[i].stages = stages
                list[i].phase = .build
                let digest = MissionPlanDigest.compute(for: list[i])
                list[i].originalPlanDigest = digest
                list[i].effectivePlanDigest = MissionPlanDigest.effectiveDigest(for: list[i])
                list[i].frozenAt = approvedAt
                list[i].updatedAt = approvedAt
                approved = list[i]
            }
            setLiveMission(missionID, boardID: boardID)
        }
        save()
        if b.isLinear && anySyncs { onLocalLinearChange?() }
        return (approved, made)
    }

    /// UI-only human resolution of a pending frozen-plan amendment. NEVER call from MCPTools.
    /// Approving stamps `approvedAt`, applies `supersedesAC` and `updatedBriefs` (syncing stage card notes),
    /// and recomputes `effectivePlanDigest` while keeping `originalPlanDigest` immutable.
    @discardableResult
    func resolveMissionAmendment(
        _ seq: Int,
        approved isApproved: Bool,
        missionID: UUID,
        boardID: UUID,
        now: Date = .now
    ) -> (mission: Mission, amendment: MissionAmendment)? {
        guard let b = board(boardID),
              let existing = b.allMissions.first(where: { $0.id == missionID }),
              existing.allAmendments.contains(where: { $0.seq == seq && $0.status == .pending })
        else { return nil }

        var result: (Mission, MissionAmendment)?
        var cardBriefUpdates: [(cardID: UUID, brief: String)] = []

        batch {
            updateMissions(boardID: boardID) { list in
                guard let mIdx = list.firstIndex(where: { $0.id == missionID }),
                      var amendments = list[mIdx].amendments,
                      let aIdx = amendments.firstIndex(where: { $0.seq == seq && $0.status == .pending })
                else { return }

                if isApproved {
                    amendments[aIdx].status = .approved
                    amendments[aIdx].approvedAt = now

                    // Replay ALL approved amendments in canonical ascending `seq` order so out-of-order UI
                    // approvals keep live `acceptance`, `stage.brief`, `card.notes`, and `effectivePlanDigest`
                    // 100% identical.
                    let approvedInSeqOrder = amendments
                        .filter { $0.status == .approved && $0.approvedAt != nil }
                        .sorted { $0.seq < $1.seq }

                    // Apply AC supersessions in canonical `seq` order while preserving runtime proof state on existing items.
                    let approvedReplacementIDs = Set(
                        approvedInSeqOrder.flatMap { ($0.supersedesAC ?? []).map { $0.replacementID.uppercased() } }
                    )
                    if !approvedReplacementIDs.isEmpty {
                        let existingItems = list[mIdx].acceptance ?? []
                        var existingByUpperID: [String: MissionAcceptanceItem] = [:]
                        existingByUpperID.reserveCapacity(existingItems.count)
                        for item in existingItems {
                            existingByUpperID[item.id.uppercased()] = item
                        }
                        var items = existingItems.filter { !approvedReplacementIDs.contains($0.id.uppercased()) }
                        for approved in approvedInSeqOrder {
                            guard let supersedes = approved.supersedesAC, !supersedes.isEmpty else { continue }
                            for s in supersedes {
                                if let acIdx = items.firstIndex(where: {
                                    $0.id.caseInsensitiveCompare(s.id) == .orderedSame
                                }) {
                                    items[acIdx].status = .superseded
                                    items[acIdx].supersededBy = s.replacementID
                                }
                                let repUpper = s.replacementID.uppercased()
                                if !items.contains(where: { $0.id.caseInsensitiveCompare(s.replacementID) == .orderedSame }) {
                                    if let preserved = existingByUpperID[repUpper] {
                                        items.append(preserved)
                                    } else {
                                        items.append(MissionAcceptanceItem(
                                            id: s.replacementID,
                                            text: s.replacementText,
                                            stageTag: s.stageTag.uppercased(),
                                            proofSignal: s.proofSignal,
                                            status: .failing
                                        ))
                                    }
                                }
                            }
                        }
                        list[mIdx].acceptance = items
                    }

                    // Apply approved brief updates in canonical `seq` order so higher-seq amendments always win,
                    // matching `MissionPlanDigest.effectiveDigest`, and queue linked card note sync.
                    var effectiveBriefByStageIndex: [Int: String] = [:]
                    for approved in approvedInSeqOrder {
                        guard let briefUpdates = approved.updatedBriefs, !briefUpdates.isEmpty else { continue }
                        for u in briefUpdates {
                            if let sIdx = list[mIdx].stages.indices.first(where: {
                                Mission.stageTag($0).caseInsensitiveCompare(u.stageTag) == .orderedSame
                            }) {
                                effectiveBriefByStageIndex[sIdx] = u.brief
                            }
                        }
                    }
                    for (sIdx, canonicalBrief) in effectiveBriefByStageIndex {
                        list[mIdx].stages[sIdx].brief = canonicalBrief
                        if let cid = list[mIdx].stages[sIdx].cardID {
                            cardBriefUpdates.append((cid, canonicalBrief))
                        }
                    }

                    list[mIdx].amendments = amendments
                    // Keep originalPlanDigest immutable; recompute effectivePlanDigest by replaying approved amendments.
                    list[mIdx].effectivePlanDigest = MissionPlanDigest.effectiveDigest(for: list[mIdx])
                } else {
                    amendments[aIdx].status = .rejected
                    amendments[aIdx].approvedAt = nil
                    list[mIdx].amendments = amendments
                }

                list[mIdx].updatedAt = now
                result = (list[mIdx], amendments[aIdx])
            }

            for update in cardBriefUpdates {
                if var c = card(update.cardID) {
                    c.notes = update.brief
                    updateCard(c)
                }
            }
        }
        save()
        return result
    }

    /// The user sent the plan back: the mission returns to Plan, keeping its stages for the mate to revise.
    @discardableResult
    func keepPlanning(_ missionID: UUID, boardID: UUID) -> Mission? {
        var back: Mission?
        updateMissions(boardID: boardID) { list in
            guard let i = list.firstIndex(where: { $0.id == missionID }), list[i].phase == .approve else { return }
            list[i].phase = .planning
            list[i].review = nil
            list[i].reviewRequestedAt = nil
            list[i].updatedAt = .now
            back = list[i]
        }
        return back
    }

    /// The mission reached Checks: both checks wait to be asked for. (The monitor sends the request.)
    func startChecks(_ missionID: UUID, boardID: UUID) {
        updateMissions(boardID: boardID) { list in
            guard let i = list.firstIndex(where: { $0.id == missionID }) else { return }
            list[i].phase = .checks
            list[i].checks = MissionCheckKind.allCases.map { MissionCheck(kind: $0) }
            list[i].checkRequestedAt = nil
            list[i].updatedAt = .now
        }
    }

    /// The user pressed Run checks again: both checks restart and the request goes out again. Only in Checks.
    @discardableResult
    func rerunChecks(_ missionID: UUID, boardID: UUID) -> Mission? {
        var out: Mission?
        updateMissions(boardID: boardID) { list in
            guard let i = list.firstIndex(where: { $0.id == missionID }), list[i].phase == .checks else { return }
            list[i].checks = MissionCheckKind.allCases.map { MissionCheck(kind: $0) }
            list[i].checkRequestedAt = nil
            list[i].updatedAt = .now
            out = list[i]
        }
        return out
    }

    /// Records one check's result. When both have passed the mission is done. Returns the mission and whether it just finished,
    /// or nil when it isn't in Checks.
    @discardableResult
    func recordCheck(_ missionID: UUID, boardID: UUID, _ result: MissionCheck) -> (mission: Mission, finished: Bool)? {
        var out: (Mission, Bool)?
        updateMissions(boardID: boardID) { list in
            guard let i = list.firstIndex(where: { $0.id == missionID }), list[i].phase == .checks else { return }
            list[i].ensureChecks()
            if let k = list[i].checks.firstIndex(where: { $0.kind == result.kind }) { list[i].checks[k] = result }
            let finished = list[i].allChecksPassed
            if finished { list[i].phase = .done }
            list[i].updatedAt = .now
            out = (list[i], finished)
        }
        return out
    }

    /// The user pressed Cancel mission… (any open phase; Proposed has "Not now"). The mission is Cancelled, its
    /// questions are dropped and pending amendments rejected, so nothing waits on the user. Every card leaves it,
    /// frozen stage cards too: this is the user's own act, so the MCP rule against detaching a frozen stage card
    /// doesn't apply. With `deleteUnstartedCards`, the cards `Missions.isUnstarted` allows are deleted; the rest stay
    /// on the board. Agents and PRs are left alone. Returns nil when the mission isn't open.
    @discardableResult
    func cancelMission(_ missionID: UUID, boardID: UUID, deleteUnstartedCards: Bool) -> Mission? {
        guard let b = board(boardID), let m = b.allMissions.first(where: { $0.id == missionID }), m.isOpen else { return nil }
        let preview = Missions.cancelPreview(m, cards: cards(in: boardID), board: b)
        var out: Mission?
        batch {
            updateMissions(boardID: boardID) { list in
                guard let i = list.firstIndex(where: { $0.id == missionID }), list[i].isOpen else { return }
                list[i].phase = .cancelled
                list[i].questions = []
                if var amendments = list[i].amendments {
                    for k in amendments.indices where amendments[k].status == .pending { amendments[k].status = .rejected }
                    list[i].amendments = amendments
                }
                for k in list[i].stages.indices { list[i].stages[k].cardID = nil }
                list[i].updatedAt = .now
                out = list[i]
            }
            guard out != nil else { return }
            let deleting = deleteUnstartedCards ? Set(preview.unstartedIDs) : []
            for id in preview.cardIDs {
                // Detached first, so a Linear card's tombstone (kept until its issue is archived) is mission-free too.
                if var c = card(id) {
                    c.missionID = nil
                    updateCard(c)
                }
                if deleting.contains(id) { deleteCard(id) }
            }
        }
        return out
    }

    /// The user pressed Finish anyway: done, with a check failed or unfinished. Only in Checks.
    @discardableResult
    func finishAnyway(_ missionID: UUID, boardID: UUID) -> Mission? {
        var out: Mission?
        updateMissions(boardID: boardID) { list in
            guard let i = list.firstIndex(where: { $0.id == missionID }), list[i].canFinishAnyway else { return }
            list[i].phase = .done
            list[i].updatedAt = .now
            out = list[i]
        }
        return out
    }
}
