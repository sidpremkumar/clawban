import XCTest
@testable import Clawban

/// S6: Structured 5-lens plan review, max-severity rollup, revision-bound writes,
/// minion-board completed-review wait gate + Approve anyway override, and legacy flat compatibility.
@MainActor
final class MissionFiveLensReviewTests: XCTestCase {
    private var dir: URL!

    override func setUp() {
        super.setUp()
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-s6-review-\(UUID())")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    private final class SentLog: @unchecked Sendable {
        var items: [(thread: String, text: String)] = []
    }

    private let mate = ToolContext(t3ThreadID: "mate-1")
    private let minion = ToolContext(t3ThreadID: "minion-1")

    private static let goodBrief = """
    **Goal** Ship trail sharing links safely.
    **Context** Mission Trail sharing, decisions D1 and D2.
    **Steps** 1. Implement ShareLinkStore. 2. Add unit tests.
    **Done when**
    - [ ] Share links persist and open publicly
    **Verify** `swift test`
    **Out of scope** Accounts.
    **Proof** Run Clawban, create a link, open it without login, screenshot to /tmp/proof.png.
    """

    private func makeHarness(minion hasMinion: Bool = true) -> (AppStore, Board, ToolRouter, SentLog) {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let b = store.addBoard(Board(name: "Trailhead", columns: Board.personalColumns()))
        store.setMate(MateLink(threadID: "mate-1"), for: b.id)
        if hasMinion {
            store.setMinion(MateLink(threadID: "minion-1"), for: b.id)
        }
        var m = Mission(title: "Trail sharing", goal: "Share saved trails with a link")
        m.phase = .planning
        m.decisions = [MissionDecision(number: 1, question: "Public?", answer: "Anyone with link")]
        store.updateMissions(boardID: b.id) { $0 = [m] }
        store.setLiveMission(m.id, boardID: b.id)
        let sent = SentLog()
        let router = ToolRouter(store: store, linear: nil, agents: AgentMonitor(store: store))
        router.t3Send = { id, text in
            await MainActor.run { sent.items.append((id, text)) }
        }
        return (store, store.board(b.id)!, router, sent)
    }

    private func submitPlan(
        _ router: ToolRouter,
        summary: String = "Wave 1 store, Wave 2 public page and expiry.",
        withArtifacts: Bool = true
    ) async -> ToolResult {
        var args: [String: Any] = [
            "summary": summary,
            "stages": [
                [
                    "title": "Share link store",
                    "brief": Self.goodBrief,
                    "deps": [],
                    "write_scopes": ["Sources/Share/ShareLinkStore.swift"],
                    "size": "S"
                ],
                [
                    "title": "Public trail view",
                    "brief": Self.goodBrief,
                    "deps": ["S1"],
                    "write_scopes": ["Sources/Web/PublicTrailView.swift"],
                    "size": "M"
                ]
            ]
        ]
        if withArtifacts {
            args["scoping"] = [
                ["lens": "code", "status": "covered", "citations": ["Sources/Share/ShareLinkStore.swift"]],
                ["lens": "product_surfaces", "status": "covered", "citations": ["Share sheet"]],
                ["lens": "related_features", "status": "nothing_found"],
                ["lens": "history", "status": "not_searched", "limit_reason": "Greenfield feature"]
            ]
            args["acceptance"] = [
                ["id": "AC-1", "text": "Link stores random token", "stage": "S1", "proof_signal": "Unit test + live demo"],
                ["id": "AC-2", "text": "Public trail renders", "stage": "S2", "proof_signal": "Open in private window"]
            ]
        }
        return await router.call(name: "clawban_submit_plan", arguments: args, context: mate)
    }

    private func allFiveLenses(
        product: MissionVerdict = .pass,
        architecture: MissionVerdict = .pass,
        design: MissionVerdict = .pass,
        devex: MissionVerdict = .pass,
        security: MissionVerdict = .pass
    ) -> [[String: Any]] {
        [
            ["lens": "product", "verdict": product.rawValue, "summary": "Product fits goal.", "findings": product == .pass ? [] : ["S1: scope check"]],
            ["lens": "architecture", "verdict": architecture.rawValue, "summary": "DAG and scopes clean.", "findings": architecture == .pass ? [] : ["S2: arch issue"]],
            ["lens": "design", "verdict": design.rawValue, "summary": "UI states checked.", "findings": design == .pass ? [] : ["S2: missing 410 state"]],
            ["lens": "devex", "verdict": devex.rawValue, "summary": "Tests and verify solid.", "findings": devex == .pass ? [] : ["S1: inject clock"]],
            ["lens": "security", "verdict": security.rawValue, "summary": "Token entropy checked.", "findings": security == .pass ? [] : ["S1: use 128-bit token"]]
        ]
    }

    // MARK: 1. Max-Severity Rollup (effectiveVerdict)

    func testEffectiveVerdictNeverDowngradesBlockedAndRollsUpMaxLensSeverity() {
        // Overall BLOCKED + all 5 lenses PASS -> still BLOCKED (never downgrade!)
        let blockedOverallAllPassLenses = MissionReview(
            verdict: .blocked,
            summary: "Builds the wrong feature per user constraints.",
            by: "minion",
            lenses: MissionReviewLens.allCases.map {
                MissionLensVerdict(lens: $0, verdict: .pass, summary: "Looks fine locally.")
            },
            planRevision: 1
        )
        XCTAssertEqual(blockedOverallAllPassLenses.effectiveVerdict, .blocked)

        // Overall BLOCKED + lenses NEEDS WORK -> still BLOCKED
        let blockedOverallNeedsWorkLenses = MissionReview(
            verdict: .blocked,
            summary: "Hard blocker.",
            by: "minion",
            lenses: MissionReviewLens.allCases.map {
                MissionLensVerdict(lens: $0, verdict: .needsWork, summary: "Minor gap.")
            },
            planRevision: 1
        )
        XCTAssertEqual(blockedOverallNeedsWorkLenses.effectiveVerdict, .blocked)

        // Overall PASS + Security BLOCKED -> rolls up to BLOCKED
        let escalatedToBlocked = MissionReview(
            verdict: .pass,
            summary: "Mostly good.",
            by: "minion",
            lenses: [
                MissionLensVerdict(lens: .product, verdict: .pass, summary: "ok"),
                MissionLensVerdict(lens: .architecture, verdict: .pass, summary: "ok"),
                MissionLensVerdict(lens: .design, verdict: .pass, summary: "ok"),
                MissionLensVerdict(lens: .devex, verdict: .pass, summary: "ok"),
                MissionLensVerdict(lens: .security, verdict: .blocked, summary: "Unauthenticated write hole.", findings: ["S2: allows unauth POST"])
            ],
            planRevision: 1
        )
        XCTAssertEqual(escalatedToBlocked.effectiveVerdict, .blocked)

        // Overall PASS + Design NEEDS WORK -> rolls up to NEEDS WORK
        let escalatedToNeedsWork = MissionReview(
            verdict: .pass,
            summary: "Looks good overall.",
            by: "minion",
            lenses: [
                MissionLensVerdict(lens: .product, verdict: .pass, summary: "ok"),
                MissionLensVerdict(lens: .architecture, verdict: .pass, summary: "ok"),
                MissionLensVerdict(lens: .design, verdict: .needsWork, summary: "Missing empty state"),
                MissionLensVerdict(lens: .devex, verdict: .pass, summary: "ok"),
                MissionLensVerdict(lens: .security, verdict: .pass, summary: "ok")
            ],
            planRevision: 1
        )
        XCTAssertEqual(escalatedToNeedsWork.effectiveVerdict, .needsWork)

        // Overall NEEDS WORK + all lenses PASS -> stays NEEDS WORK
        let overallNeedsWork = MissionReview(
            verdict: .needsWork,
            summary: "Needs clearer rollout.",
            by: "minion",
            lenses: MissionReviewLens.allCases.map {
                MissionLensVerdict(lens: $0, verdict: .pass, summary: "ok")
            },
            planRevision: 1
        )
        XCTAssertEqual(overallNeedsWork.effectiveVerdict, .needsWork)

        // All PASS -> PASS
        let allPass = MissionReview(
            verdict: .pass,
            summary: "Ready to build.",
            by: "minion",
            lenses: MissionReviewLens.allCases.map {
                MissionLensVerdict(lens: $0, verdict: .pass, summary: "ok")
            },
            planRevision: 1
        )
        XCTAssertEqual(allPass.effectiveVerdict, .pass)
    }

    func testEffectiveVerdictPropagatesToCanApproveMCPInfoNotificationsAndMissionBrief() async throws {
        let (store, b, router, sent) = makeHarness(minion: true)
        let sub = await submitPlan(router)
        XCTAssertFalse(sub.isError, sub.text)

        // Minion submits overall "pass" while Security lens is "blocked" -> effectiveVerdict MUST be .blocked everywhere.
        let write = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 1,
            "verdict": "pass",
            "summary": "Overall pass except security.",
            "lenses": allFiveLenses(security: .blocked),
            "disagreements": ["Security vs Product: unauthenticated write vs frictionless UX"]
        ], context: minion)
        XCTAssertFalse(write.isError, write.text)
        XCTAssertTrue(write.text.contains("BLOCKED"), write.text)
        XCTAssertTrue(write.text.contains("rolled up"), write.text)

        let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(m.review?.verdict, .pass)
        XCTAssertEqual(m.review?.effectiveVerdict, .blocked)

        // canApprove & approveMission (even with overridePendingReview: true) MUST refuse!
        XCTAssertFalse(m.canApprove)
        XCTAssertFalse(m.canApprove(hasMinion: true, overridePendingReview: false))
        XCTAssertFalse(m.canApprove(hasMinion: true, overridePendingReview: true))
        XCTAssertFalse(m.canApproveAnyway(hasMinion: true))
        XCTAssertNil(store.approveMission(m.id, boardID: b.id, overridePendingReview: false))
        XCTAssertNil(store.approveMission(m.id, boardID: b.id, overridePendingReview: true))

        // MCPTools.missionInfo emits effective verdict ("blocked") under review.verdict
        let info = ToolRouter.missionInfo(m)
        let revDict = try XCTUnwrap(info["review"] as? [String: Any])
        XCTAssertEqual(revDict["verdict"] as? String, "blocked")
        XCTAssertEqual(revDict["raw_verdict"] as? String, "pass")
        XCTAssertEqual(revDict["plan_revision"] as? Int, 1)
        XCTAssertEqual((revDict["lenses"] as? [[String: Any]])?.count, 5)
        XCTAssertEqual((revDict["disagreements"] as? [String])?.count, 1)

        // Captain notification uses effective verdict (BLOCKED) and surfaces lenses + disagreements
        let captainMsg = try XCTUnwrap(sent.items.last)
        XCTAssertEqual(captainMsg.thread, "mate-1")
        XCTAssertTrue(captainMsg.text.contains("BLOCKED"), captainMsg.text)
        XCTAssertTrue(captainMsg.text.contains("Security BLOCKED"), captainMsg.text)
        XCTAssertTrue(captainMsg.text.contains("Disagreements:"), captainMsg.text)

        // MateSession.missionBrief uses effective verdict
        let brief = MateSession.missionBrief(m, board: b)
        XCTAssertTrue(brief.contains("BLOCKED"), brief)
        XCTAssertTrue(brief.contains("Disagreements: 1"), brief)
    }

    // MARK: 2. Revision-Bound Reviews & Stale Rejection

    func testPlanRevisionIncrementsReadReturnsMetadataAndStaleReviewsAreRejected() async throws {
        let (store, b, router, sent) = makeHarness(minion: true)

        // Submit v1
        let sub1 = await submitPlan(router, summary: "Plan v1")
        XCTAssertFalse(sub1.isError, sub1.text)
        let m1 = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(m1.planRevision, 1)
        let vet1 = try XCTUnwrap(sent.items.last)
        XCTAssertTrue(vet1.text.contains("plan_revision 1"), vet1.text)
        XCTAssertTrue(vet1.text.contains("`security`") && vet1.text.contains("`disagreements`"), vet1.text)

        // Read on v1 returns plan_revision, deps, write_scopes, scoping, acceptance, and briefs
        let read1 = await router.call(name: "clawban_review_plan", arguments: [:], context: minion)
        XCTAssertFalse(read1.isError, read1.text)
        let read1JSON = try XCTUnwrap(extractJSON(from: read1.text))
        XCTAssertEqual(read1JSON["plan_revision"] as? Int, 1)
        let stages = try XCTUnwrap(read1JSON["stages"] as? [[String: Any]])
        XCTAssertEqual(stages.count, 2)
        XCTAssertEqual(stages[0]["write_scopes"] as? [String], ["Sources/Share/ShareLinkStore.swift"])
        XCTAssertEqual(stages[1]["deps"] as? [String], ["S1"])
        XCTAssertEqual((read1JSON["scoping"] as? [[String: Any]])?.count, 4)
        XCTAssertEqual((read1JSON["acceptance"] as? [[String: Any]])?.count, 2)

        // Captain resubmits -> planRevision becomes 2, clearing old review
        let sub2 = await submitPlan(router, summary: "Plan v2 with stronger tokens")
        XCTAssertFalse(sub2.isError, sub2.text)
        let m2 = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(m2.planRevision, 2)
        XCTAssertNil(m2.review)

        // Delayed v1 review arrives -> MUST be rejected cleanly!
        let stale = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 1,
            "verdict": "pass",
            "summary": "Delayed v1 review",
            "lenses": allFiveLenses()
        ], context: minion)
        XCTAssertTrue(stale.isError, "Delayed v1 review must be rejected when plan is at v2")
        XCTAssertTrue(stale.text.contains("plan_revision 1") && stale.text.contains("plan_revision 2"), stale.text)
        XCTAssertNil(store.board(b.id)?.allMissions.first?.review, "Rejected stale review must not touch stored review")

        // Non-integer plan_revision rejected
        let badRev = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": true,
            "verdict": "pass",
            "summary": "Bad rev"
        ], context: minion)
        XCTAssertTrue(badRev.isError, "Boolean plan_revision must be rejected")

        // Review matching v2 succeeds
        let fresh = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 2,
            "verdict": "pass",
            "summary": "v2 looks solid across all 5 lenses.",
            "lenses": allFiveLenses()
        ], context: minion)
        XCTAssertFalse(fresh.isError, fresh.text)
        let saved = try XCTUnwrap(store.board(b.id)?.allMissions.first?.review)
        XCTAssertEqual(saved.planRevision, 2)
        XCTAssertEqual(saved.effectiveVerdict, .pass)
        XCTAssertTrue(saved.isStructuredFiveLens)
    }

    // MARK: 3. All-5-Unique Lens Validation & Disagreements Cap

    func testStructuredLensesRequireAllFiveUniqueAndCapDisagreementsAtTen() async throws {
        let (store, b, router, _) = makeHarness(minion: true)
        _ = await submitPlan(router)

        // Missing 1 lens (only 4 provided) -> rejected naming the missing lens
        var onlyFour = allFiveLenses()
        onlyFour.removeLast() // drops security
        let missing = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 1,
            "verdict": "pass",
            "summary": "Missing security",
            "lenses": onlyFour
        ], context: minion)
        XCTAssertTrue(missing.isError)
        XCTAssertTrue(missing.text.contains("security"), missing.text)

        // Duplicate lens (2 product, no security) -> rejected
        var duplicate = onlyFour
        duplicate.append(["lens": "product", "verdict": "pass", "summary": "Duplicate product"])
        let dupRes = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 1,
            "verdict": "pass",
            "summary": "Duplicate lens",
            "lenses": duplicate
        ], context: minion)
        XCTAssertTrue(dupRes.isError)
        XCTAssertTrue(dupRes.text.lowercased().contains("duplicate"), dupRes.text)

        // Unknown lens -> rejected
        var unknown = onlyFour
        unknown.append(["lens": "marketing", "verdict": "pass", "summary": "Unknown lens"])
        let unkRes = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 1,
            "verdict": "pass",
            "summary": "Unknown lens",
            "lenses": unknown
        ], context: minion)
        XCTAssertTrue(unkRes.isError)
        XCTAssertTrue(unkRes.text.contains("marketing"), unkRes.text)

        // Empty lens summary -> rejected
        var emptySummary = onlyFour
        emptySummary.append(["lens": "security", "verdict": "pass", "summary": "   "])
        let emptyRes = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 1,
            "verdict": "pass",
            "summary": "Empty lens summary",
            "lenses": emptySummary
        ], context: minion)
        XCTAssertTrue(emptyRes.isError)

        // Valid 5 lenses out of order + 13 disagreements -> canonical order + capped at 10 disagreements
        let reversedLenses = Array(allFiveLenses(design: .needsWork).reversed())
        let thirteenDisagreements = (1...13).map { "Tension #\($0): Security vs DevEx" }
        let ok = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 1,
            "verdict": "needs_work",
            "summary": "Design needs 410 state.",
            "lenses": reversedLenses,
            "disagreements": thirteenDisagreements
        ], context: minion)
        XCTAssertFalse(ok.isError, ok.text)
        let saved = try XCTUnwrap(store.board(b.id)?.allMissions.first?.review)
        XCTAssertEqual(saved.allLenses.map(\.lens), MissionReviewLens.allCases, "Stored lenses follow canonical 5-lens order")
        XCTAssertEqual(saved.allDisagreements.count, 10, "Disagreements capped at max 10")
    }

    // MARK: 4. Minion-Board Wait Gate + Explicit "Approve anyway" Override

    func testMinionBoardWaitsForCompletedReviewWithApproveAnywayOverride() async throws {
        let (store, b, router, _) = makeHarness(minion: true)
        _ = await submitPlan(router)
        let mID = try XCTUnwrap(store.board(b.id)?.allMissions.first?.id)

        // Before minion finishes review: primary Approve is gated, Approve anyway is available
        let pending = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertFalse(pending.hasCompletedReviewForCurrentRevision)
        XCTAssertTrue(pending.isWaitingForMinionReview(hasMinion: true))
        XCTAssertFalse(pending.canApprove(hasMinion: true, overridePendingReview: false))
        XCTAssertTrue(pending.canApprove(hasMinion: true, overridePendingReview: true))
        XCTAssertTrue(pending.canApproveAnyway(hasMinion: true))
        XCTAssertNil(store.approveMission(mID, boardID: b.id), "Primary approve must wait for minion review")

        // Stale review from older revision (v1 review on v2 plan) still waits!
        store.updateMissions(boardID: b.id) { list in
            list[0].planRevision = 2
            list[0].review = MissionReview(verdict: .pass, summary: "Old v1 pass", by: "minion", planRevision: 1)
        }
        let staleState = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertFalse(staleState.hasCompletedReviewForCurrentRevision)
        XCTAssertFalse(staleState.canApprove(hasMinion: true, overridePendingReview: false))
        XCTAssertTrue(staleState.canApproveAnyway(hasMinion: true))
        XCTAssertNil(store.approveMission(mID, boardID: b.id))

        // Completed review matching current planRevision (v2) with NEEDS WORK unlocks primary Approve
        store.updateMissions(boardID: b.id) { list in
            list[0].review = MissionReview(
                verdict: .needsWork,
                summary: "Minor design note.",
                by: "minion",
                lenses: MissionReviewLens.allCases.map {
                    MissionLensVerdict(lens: $0, verdict: $0 == .design ? .needsWork : .pass, summary: "ok")
                },
                planRevision: 2
            )
        }
        let reviewed = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertTrue(reviewed.hasCompletedReviewForCurrentRevision)
        XCTAssertFalse(reviewed.isWaitingForMinionReview(hasMinion: true))
        XCTAssertTrue(reviewed.canApprove(hasMinion: true, overridePendingReview: false))
        XCTAssertFalse(reviewed.canApproveAnyway(hasMinion: true))

        let approved = try XCTUnwrap(store.approveMission(mID, boardID: b.id))
        XCTAssertEqual(approved.mission.phase, .build)
        XCTAssertEqual(approved.cards.count, 2)
    }

    func testMinionBoardApproveAnywayOverrideSucceedsWhilePending() async throws {
        let (store, b, router, _) = makeHarness(minion: true)
        _ = await submitPlan(router)
        let mID = try XCTUnwrap(store.board(b.id)?.allMissions.first?.id)

        XCTAssertNil(store.approveMission(mID, boardID: b.id, overridePendingReview: false))
        let overridden = try XCTUnwrap(store.approveMission(mID, boardID: b.id, overridePendingReview: true))
        XCTAssertEqual(overridden.mission.phase, .build)
        XCTAssertEqual(overridden.cards.count, 2)
    }

    func testMinionlessBoardAllowsApproveWithoutReviewStillBlocksBlocked() async throws {
        let (store, b, router, _) = makeHarness(minion: false)
        _ = await submitPlan(router)
        let mID = try XCTUnwrap(store.board(b.id)?.allMissions.first?.id)
        let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)

        XCTAssertFalse(m.isWaitingForMinionReview(hasMinion: false))
        XCTAssertFalse(m.canApproveAnyway(hasMinion: false))
        XCTAssertTrue(m.canApprove(hasMinion: false, overridePendingReview: false))

        // Blocked review still disables Approve even on minionless board
        store.updateMissions(boardID: b.id) { list in
            list[0].review = MissionReview(verdict: .blocked, summary: "Wrong architecture", by: "mate", planRevision: 1)
        }
        XCTAssertNil(store.approveMission(mID, boardID: b.id))
        XCTAssertNil(store.approveMission(mID, boardID: b.id, overridePendingReview: true))

        // Clearing review allows Approve on minionless board
        store.updateMissions(boardID: b.id) { $0[0].review = nil }
        let done = try XCTUnwrap(store.approveMission(mID, boardID: b.id))
        XCTAssertEqual(done.mission.phase, .build)
    }

    // MARK: 5. Legacy Flat Review Decode & MCP Compatibility

    func testLegacyFlatReviewDecodeAndMCPCompatibility() async throws {
        // 1. Decode legacy JSON without lenses, disagreements, or planRevision
        let legacyReviewJSON = #"{"verdict":"needs_work","summary":"Missing error path","findings":["S1: handle timeout"],"by":"minion","at":1700000000}"#
        let decodedReview = try JSONDecoder().decode(MissionReview.self, from: Data(legacyReviewJSON.utf8))
        XCTAssertEqual(decodedReview.verdict, .needsWork)
        XCTAssertEqual(decodedReview.effectiveVerdict, .needsWork)
        XCTAssertNil(decodedReview.lenses)
        XCTAssertNil(decodedReview.disagreements)
        XCTAssertNil(decodedReview.planRevision)
        XCTAssertFalse(decodedReview.isStructuredFiveLens)

        let legacyMissionJSON = """
        {
            "id": "6F9619FF-8B86-D011-B42D-00C04FC964FF",
            "title": "Legacy Mission",
            "goal": "Keep working",
            "phase": "approve",
            "stages": [{"id": "11111111-1111-1111-1111-111111111111", "title": "S1", "brief": "brief"}],
            "review": \(legacyReviewJSON)
        }
        """
        let decodedMission = try JSONDecoder().decode(Mission.self, from: Data(legacyMissionJSON.utf8))
        XCTAssertNil(decodedMission.planRevision)
        XCTAssertTrue(decodedMission.hasCompletedReviewForCurrentRevision)
        XCTAssertTrue(decodedMission.canApprove(hasMinion: true))

        // 2. Legacy flat MCP call (no lenses, no disagreements, no plan_revision) still succeeds and unlocks Approve
        let (store, b, router, _) = makeHarness(minion: true)
        _ = await submitPlan(router)
        let flat = await router.call(name: "clawban_review_plan", arguments: [
            "verdict": "pass",
            "summary": "Legacy flat pass",
            "findings": ["S1: looks clean"]
        ], context: minion)
        XCTAssertFalse(flat.isError, flat.text)
        let updated = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(updated.review?.effectiveVerdict, .pass)
        XCTAssertEqual(updated.review?.planRevision, 1, "Legacy flat write stamps current planRevision")
        XCTAssertTrue(updated.canApprove(hasMinion: true))
    }

    // MARK: 6. Structured 5-Lens Revision Requirement & Safe Duplicate Lens Decoding

    func testStructuredFiveLensReviewRejectsMissingPlanRevision() async throws {
        let (store, b, router, _) = makeHarness(minion: true)
        _ = await submitPlan(router)
        // Resubmit so plan is at revision 2.
        _ = await submitPlan(router, summary: "Plan v2")
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.planRevision, 2)

        // Submitting structured `lenses` WITHOUT `plan_revision` must be rejected so stale reviews cannot bypass revision checking.
        let missingRev = await router.call(name: "clawban_review_plan", arguments: [
            "verdict": "pass",
            "summary": "Structured review missing plan_revision",
            "lenses": allFiveLenses()
        ], context: minion)
        XCTAssertTrue(missingRev.isError, "Structured 5-lens review without plan_revision must be rejected")
        XCTAssertTrue(missingRev.text.contains("plan_revision"), missingRev.text)
        XCTAssertNil(store.board(b.id)?.allMissions.first?.review, "Rejected review must not mutate stored review")

        // Exceeding 5 lenses is rejected up-front.
        var sixLenses = allFiveLenses()
        sixLenses.append(["lens": "product", "verdict": "pass", "summary": "Extra lens"])
        let tooMany = await router.call(name: "clawban_review_plan", arguments: [
            "plan_revision": 2,
            "verdict": "pass",
            "summary": "Too many lenses",
            "lenses": sixLenses
        ], context: minion)
        XCTAssertTrue(tooMany.isError)
    }

    func testDuplicateDecodedReviewLensesDeduplicateSafelyWithoutCrashing() throws {
        let duplicateJSON = """
        {
            "verdict": "pass",
            "summary": "Duplicate lens payload from hand-edited store.json",
            "findings": [],
            "by": "minion",
            "at": 1700000000,
            "planRevision": 1,
            "lenses": [
                {"lens": "product", "verdict": "pass", "summary": "Old product"},
                {"lens": "product", "verdict": "needs_work", "summary": "Latest product", "findings": ["Updated note"]},
                {"lens": "security", "verdict": "blocked", "summary": "Auth hole"}
            ]
        }
        """
        let decoded = try JSONDecoder().decode(MissionReview.self, from: Data(duplicateJSON.utf8))
        let ordered = MissionFiveLensReviewView.orderedLenses(from: decoded.allLenses)
        XCTAssertEqual(ordered.map(\.lens), [.product, .security])
        XCTAssertEqual(ordered.first(where: { $0.lens == .product })?.summary, "Latest product")
        XCTAssertEqual(MissionFiveLensReviewView.defaultSelectedLens(for: decoded), .security)
    }

    // MARK: 7. JSONSerialization NSNumber(0/1) vs CFBoolean Regression

    func testJSONDecodedPlanRevisionZeroAndOneSucceedForStructuredFiveLensReview() async throws {
        let (store, b, router, _) = makeHarness(minion: true)
        let sub = await submitPlan(router)
        XCTAssertFalse(sub.isError, sub.text)
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.planRevision, 1)

        // Exact wire path from LocalAPIServer.swift:656 (JSONSerialization.jsonObject decodes 1 as __NSCFNumber).
        let rev1Args = try decodeJSONObject("""
        {
            "plan_revision": 1,
            "verdict": "pass",
            "summary": "All 5 lenses pass on first submission.",
            "lenses": [
                {"lens": "product", "verdict": "pass", "summary": "Product fits goal.", "findings": []},
                {"lens": "architecture", "verdict": "pass", "summary": "DAG and scopes clean.", "findings": []},
                {"lens": "design", "verdict": "pass", "summary": "UI states checked.", "findings": []},
                {"lens": "devex", "verdict": "pass", "summary": "Tests and verify solid.", "findings": []},
                {"lens": "security", "verdict": "pass", "summary": "Token entropy checked.", "findings": []}
            ]
        }
        """)
        let rev1Res = await router.call(name: "clawban_review_plan", arguments: rev1Args, context: minion)
        XCTAssertFalse(rev1Res.isError, rev1Res.text)
        let savedRev1 = try XCTUnwrap(store.board(b.id)?.allMissions.first?.review)
        XCTAssertEqual(savedRev1.planRevision, 1)
        XCTAssertTrue(savedRev1.isStructuredFiveLens)
        XCTAssertEqual(savedRev1.effectiveVerdict, .pass)

        // Revision 0 (when expectedRevision == 0) must also accept JSON 0.
        store.updateMissions(boardID: b.id) { list in
            list[0].planRevision = 0
            list[0].review = nil
        }
        let rev0Args = try decodeJSONObject("""
        {
            "plan_revision": 0,
            "verdict": "pass",
            "summary": "All 5 lenses pass on revision 0.",
            "lenses": [
                {"lens": "product", "verdict": "pass", "summary": "Product fits goal."},
                {"lens": "architecture", "verdict": "pass", "summary": "DAG and scopes clean."},
                {"lens": "design", "verdict": "pass", "summary": "UI states checked."},
                {"lens": "devex", "verdict": "pass", "summary": "Tests and verify solid."},
                {"lens": "security", "verdict": "pass", "summary": "Token entropy checked."}
            ]
        }
        """)
        let rev0Res = await router.call(name: "clawban_review_plan", arguments: rev0Args, context: minion)
        XCTAssertFalse(rev0Res.isError, rev0Res.text)
        let savedRev0 = try XCTUnwrap(store.board(b.id)?.allMissions.first?.review)
        XCTAssertEqual(savedRev0.planRevision, 0)
        XCTAssertTrue(savedRev0.isStructuredFiveLens)
    }

    func testPlanRevisionRejectsJSONBooleansNativeBoolsAndNonIntegerNumbers() async throws {
        let (store, b, router, _) = makeHarness(minion: true)
        _ = await submitPlan(router)
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.planRevision, 1)

        // JSON true / false (decoded as __NSCFBoolean) and fractional 1.5 must all be rejected.
        for rawLiteral in ["true", "false", "1.5"] {
            let args = try decodeJSONObject("""
            {
                "plan_revision": \(rawLiteral),
                "verdict": "pass",
                "summary": "Invalid plan_revision \(rawLiteral)",
                "lenses": [
                    {"lens": "product", "verdict": "pass", "summary": "ok"},
                    {"lens": "architecture", "verdict": "pass", "summary": "ok"},
                    {"lens": "design", "verdict": "pass", "summary": "ok"},
                    {"lens": "devex", "verdict": "pass", "summary": "ok"},
                    {"lens": "security", "verdict": "pass", "summary": "ok"}
                ]
            }
            """)
            let res = await router.call(name: "clawban_review_plan", arguments: args, context: minion)
            XCTAssertTrue(res.isError, "JSON plan_revision \(rawLiteral) must be rejected")
            XCTAssertTrue(res.text.contains("`plan_revision` must be an integer."), "Unexpected error for \(rawLiteral): \(res.text)")
            XCTAssertNil(store.board(b.id)?.allMissions.first?.review)
        }

        // Native Swift Bool, fractional Double, NaN, and Infinity must all be rejected.
        let invalidNativeValues: [(String, Any)] = [
            ("native true", true),
            ("native false", false),
            ("Double 1.5", 1.5),
            ("Double.nan", Double.nan),
            ("Double.infinity", Double.infinity)
        ]
        for (label, value) in invalidNativeValues {
            let res = await router.call(name: "clawban_review_plan", arguments: [
                "plan_revision": value,
                "verdict": "pass",
                "summary": "Invalid \(label)",
                "lenses": allFiveLenses()
            ], context: minion)
            XCTAssertTrue(res.isError, "\(label) must be rejected")
            XCTAssertTrue(res.text.contains("`plan_revision` must be an integer."), "Unexpected error for \(label): \(res.text)")
            XCTAssertNil(store.board(b.id)?.allMissions.first?.review)
        }
    }

    // MARK: Helpers

    private func decodeJSONObject(_ json: String) throws -> [String: Any] {
        let obj = try JSONSerialization.jsonObject(with: Data(json.utf8))
        return try XCTUnwrap(obj as? [String: Any])
    }

    private func extractJSON(from toolText: String) -> [String: Any]? {
        guard let start = toolText.firstIndex(of: "{") else { return nil }
        let jsonStr = String(toolText[start...])
        guard let data = jsonStr.data(using: .utf8) else { return nil }
        return try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    }
}
