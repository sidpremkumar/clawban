import XCTest
@testable import Clawban

/// S5: 4-lens blast-radius scoping, immutable AC-1..N chain, versioned canonical plan digests,
/// UI-only human amendment approvals, brief-drift launch protection, and pre-upgrade store.json compatibility.
@MainActor
final class MissionPlanningArtifactsTests: XCTestCase {
    private var dir: URL!
    private let mate = ToolContext(t3ThreadID: "mate-s5")

    private static let goodBrief = """
    **Goal** Implement GPX export cleanly.
    **Context** Mission Trail export, decision D1.
    **Steps** 1. Write the exporter. 2. Add tests.
    **Done when**
    - [ ] Exports valid GPX 1.1.
    **Verify** Run xcodebuild tests.
    **Out of scope** KML export.
    **Proof** Launch the app, export Trail 4, save screenshot to /tmp/proof.png.
    """

    override func setUp() {
        super.setUp()
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-s5-\(UUID())")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    private func makePlanningFixture() -> (store: AppStore, board: Board, router: ToolRouter, monitor: AgentMonitor, missionID: UUID) {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        var board = Board(name: "Trailhead", columns: Board.projectColumns())
        board.t3 = T3Link(projectID: "p1", projectTitle: "trailhead", workspaceRoot: "/nonexistent/repo")
        board.mate = MateLink(threadID: "mate-s5")
        var m = Mission(title: "Trail export", goal: "Export saved trails as GPX")
        m.phase = .planning
        m.decisions = [MissionDecision(number: 1, question: "Which formats?", answer: "GPX only for now.")]
        board.missions = [m]
        board.liveMissionID = m.id
        let added = store.addBoard(board)
        let monitor = AgentMonitor(store: store)
        let router = ToolRouter(store: store, linear: nil, agents: monitor)
        return (store, added, router, monitor, m.id)
    }

    // MARK: 1. Pre-Upgrade store.json Compatibility & Codable Round-Trip

    func testPreUpgradeStoreJSONDecodesWithZeroDataLossAndNoResetBackup() throws {
        let preS5StoreJSON = """
        {
          "version": 1,
          "boards": [
            {
              "id": "11111111-1111-1111-1111-111111111111",
              "name": "Trailhead",
              "symbol": "leaf",
              "columns": [
                { "id": "22222222-2222-2222-2222-222222222222", "name": "To Do", "role": "todo", "hidden": false },
                { "id": "33333333-3333-3333-3333-333333333333", "name": "In Progress", "role": "inProgress", "hidden": false },
                { "id": "44444444-4444-4444-4444-444444444444", "name": "Done", "role": "done", "hidden": false }
              ],
              "missions": [
                {
                  "id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                  "title": "Legacy Build Mission",
                  "goal": "Ship trail export before S5",
                  "phase": "build",
                  "autonomy": "pause_each_stage",
                  "decisions": [
                    { "number": 1, "question": "Format?", "answer": "GPX", "answeredAt": "2026-12-19T10:00:00Z" }
                  ],
                  "agentDefaults": ["Use UTF-8"],
                  "questions": [],
                  "plan": "Two linear stages.",
                  "stages": [
                    {
                      "id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
                      "title": "GPX writer",
                      "brief": "Write GPX.",
                      "cardID": "55555555-5555-5555-5555-555555555555",
                      "proof": "Verified in app.",
                      "provedAt": "2026-12-19T11:00:00Z",
                      "proofSource": "pr",
                      "proofHeadSHA": "abc1234567890",
                      "depStageIDs": [],
                      "writeScopes": ["Sources/GPX.swift"],
                      "size": "S"
                    }
                  ],
                  "createdAt": "2026-12-19T09:00:00Z",
                  "updatedAt": "2026-12-19T12:00:00Z"
                }
              ],
              "liveMissionID": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
              "createdAt": "2026-12-19T08:00:00Z",
              "sortOrder": 0
            }
          ],
          "cards": [
            {
              "id": "55555555-5555-5555-5555-555555555555",
              "boardID": "11111111-1111-1111-1111-111111111111",
              "columnID": "22222222-2222-2222-2222-222222222222",
              "missionID": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
              "title": "GPX writer",
              "notes": "Write GPX.",
              "priority": 0,
              "labels": [],
              "sortOrder": 0,
              "createdAt": "2026-12-19T09:30:00Z",
              "updatedAt": "2026-12-19T09:30:00Z",
              "dirty": false,
              "pendingArchive": false
            }
          ]
        }
        """
        let storeURL = dir.appendingPathComponent("store.json")
        try Data(preS5StoreJSON.utf8).write(to: storeURL)

        let store = AppStore(fileURL: storeURL)
        let files = try FileManager.default.contentsOfDirectory(atPath: dir.path)
        XCTAssertFalse(files.contains { $0.contains("unreadable") }, "Pre-upgrade store.json must NEVER trigger unreadable reset: \(files)")

        let board = try XCTUnwrap(store.boards.first(where: { $0.name == "Trailhead" }))
        XCTAssertEqual(board.allMissions.count, 1)
        let m = try XCTUnwrap(board.allMissions.first)
        XCTAssertEqual(m.title, "Legacy Build Mission")
        XCTAssertEqual(m.stages.count, 1)
        XCTAssertEqual(m.stages[0].proofHeadSHA, "abc1234567890")
        XCTAssertNil(m.scoping)
        XCTAssertNil(m.acceptance)
        XCTAssertNil(m.originalPlanDigest)
        XCTAssertNil(m.effectivePlanDigest)
        XCTAssertNil(m.frozenAt)
        XCTAssertNil(m.amendments)
        XCTAssertNil(m.escapes)
        XCTAssertFalse(m.isFrozen)
        XCTAssertEqual(store.cards(in: board.id).count, 1)
    }

    func testNewPlanningArtifactTypesRoundTripCodableAndHashable() throws {
        let now = Date(timeIntervalSince1970: 1_770_000_000)
        var m = Mission(title: "Roundtrip", goal: "Verify Codable")
        m.scoping = [
            MissionScopeCoverage(lens: .code, status: .covered, citations: ["Sources/A.swift"]),
            MissionScopeCoverage(lens: .productSurfaces, status: .nothingFound),
            MissionScopeCoverage(lens: .relatedFeatures, status: .covered, citations: ["Sources/B.swift"]),
            MissionScopeCoverage(lens: .history, status: .notSearched, limitReason: "Shallow clone")
        ]
        m.acceptance = [
            MissionAcceptanceItem(
                id: "AC-1", text: "Exports GPX", stageTag: "S1", proofSignal: "Run export",
                status: .passing, evidence: "Exported Trail 4", proofHeadSHA: "abcdef1234567", verifiedAt: now
            ),
            MissionAcceptanceItem(
                id: "AC-2", text: "Old rule", stageTag: "S2", proofSignal: "Check button",
                status: .superseded, supersededBy: "AC-2b"
            )
        ]
        let sup = MissionACSupersession(
            id: "AC-2", replacementID: "AC-2b", replacementText: "New rule", stageTag: "S2", proofSignal: "Check UTType"
        )
        let briefUpdate = MissionStageBriefUpdate(stageTag: "S2", brief: "Updated brief")
        m.amendments = [
            MissionAmendment(
                seq: 1, reason: "UTType required", affectedStages: ["S2"], summary: "Update AC-2",
                supersedesAC: [sup], updatedBriefs: [briefUpdate], status: .approved, proposedAt: now, approvedAt: now
            )
        ]
        m.escapes = [
            MissionEscape(stageTag: "S2", kind: .scope, description: "Missed Info.plist UTType", recordedAt: now)
        ]
        m.originalPlanDigest = "sha256:0000"
        m.effectivePlanDigest = "sha256:1111"
        m.frozenAt = now

        let data = try JSONEncoder().encode(m)
        let decoded = try JSONDecoder().decode(Mission.self, from: data)
        XCTAssertEqual(decoded, m)
        XCTAssertEqual(Set([decoded]), Set([m]), "Named Codable structs must preserve Hashable semantics")
    }

    // MARK: 2. Golden Canonical Digest Test

    func testGoldenCanonicalPlanDigestIsDeterministicAndExcludesRuntimeFields() {
        let s1ID = UUID()
        let s2ID = UUID()
        var m = Mission(id: UUID(), title: "Trail export", goal: "Export GPX")
        m.decisions = [
            MissionDecision(number: 1, question: "Which formats?", answer: "GPX only.", answeredAt: Date(timeIntervalSince1970: 100))
        ]
        m.stages = [
            MissionStage(id: s1ID, title: "GPX writer", brief: "Write GPX 1.1.", depStageIDs: [], writeScopes: ["Sources/GPX.swift"], size: "S"),
            MissionStage(id: s2ID, title: "Export button", brief: "Add Export button.", depStageIDs: [s1ID], writeScopes: ["Sources/Button.swift"], size: "M")
        ]
        m.acceptance = [
            MissionAcceptanceItem(id: "AC-1", text: "Writes GPX 1.1", stageTag: "S1", proofSignal: "Validate XML"),
            MissionAcceptanceItem(id: "AC-2", text: "Button saves file", stageTag: "S2", proofSignal: "Click Export")
        ]

        // Pin exact canonical JSON & SHA-256 golden hash for digestVersion = 1.
        let baseline = MissionPlanDigest.compute(for: m)
        let expectedGolden = "sha256:5136f08d2ddb95d77bba10c4168589c209344ae6174025df928a67cfad3e2e59"
        let canonical = String(decoding: MissionPlanDigest.canonicalJSON(for: MissionPlanDigest.projection(for: m, replayApprovedAmendments: false)), as: UTF8.self)
        XCTAssertEqual(
            baseline, expectedGolden,
            "Golden digest changed! If intentional, update expectedGolden. Canonical JSON: \(canonical)"
        )
        XCTAssertEqual(MissionPlanDigest.effectiveDigest(for: m), baseline)

        // Mutating runtime fields, UUIDs, timestamps, proof, AC passing state, escapes, or pending/rejected amendments
        // MUST NOT change either original or effective digest.
        var runtimeMutated = m
        let newS1ID = UUID()
        let newS2ID = UUID()
        runtimeMutated.id = UUID()
        runtimeMutated.notes = "Working notes changed"
        runtimeMutated.decisions[0].answeredAt = Date(timeIntervalSince1970: 9_999_999)
        runtimeMutated.stages[0].id = newS1ID
        runtimeMutated.stages[1].id = newS2ID
        runtimeMutated.stages[1].depStageIDs = [newS1ID]
        runtimeMutated.stages[0].cardID = UUID()
        runtimeMutated.stages[0].proof = "Ran app and saw GPX."
        runtimeMutated.stages[0].provedAt = Date(timeIntervalSince1970: 5_000_000)
        runtimeMutated.stages[0].proofSource = MissionStage.fromPR
        runtimeMutated.stages[0].proofHeadSHA = "deadbeef1234567"
        runtimeMutated.stages[0].proofPRURL = "https://github.com/demo/repo/pull/41"
        runtimeMutated.stages[0].checkpointAt = Date(timeIntervalSince1970: 5_000_100)
        runtimeMutated.stages[0].continuedAt = Date(timeIntervalSince1970: 5_000_200)
        runtimeMutated.stages[0].mergedNoteAt = Date(timeIntervalSince1970: 5_000_300)
        runtimeMutated.acceptance?[0].status = .passing
        runtimeMutated.acceptance?[0].evidence = "Observed 812 points"
        runtimeMutated.acceptance?[0].proofHeadSHA = "deadbeef1234567"
        runtimeMutated.acceptance?[0].verifiedAt = Date(timeIntervalSince1970: 5_000_400)
        runtimeMutated.escapes = [MissionEscape(stageTag: "S2", kind: .scope, description: "Missed UTType")]
        runtimeMutated.amendments = [
            MissionAmendment(seq: 1, reason: "Pending", affectedStages: ["S2"], summary: "Not approved yet", status: .pending),
            MissionAmendment(seq: 2, reason: "Rejected", affectedStages: ["S2"], summary: "Rejected", status: .rejected)
        ]

        XCTAssertEqual(MissionPlanDigest.compute(for: runtimeMutated), baseline)
        XCTAssertEqual(MissionPlanDigest.effectiveDigest(for: runtimeMutated), baseline)

        // Approving an amendment deterministically changes effectiveDigest in seq order while baseline stays immutable.
        let approvedAmendment = MissionAmendment(
            seq: 1,
            reason: "Need UTType",
            affectedStages: ["S2"],
            summary: "Supersede AC-2 with UTType check",
            supersedesAC: [
                MissionACSupersession(
                    id: "AC-2", replacementID: "AC-2b", replacementText: "Button saves GPX with UTType",
                    stageTag: "S2", proofSignal: "Inspect UTType in save dialog"
                )
            ],
            status: .approved,
            proposedAt: Date(timeIntervalSince1970: 1000),
            approvedAt: Date(timeIntervalSince1970: 2000)
        )
        var amendedUnapplied = m
        amendedUnapplied.amendments = [approvedAmendment]
        let effUnapplied = MissionPlanDigest.effectiveDigest(for: amendedUnapplied)
        XCTAssertNotEqual(effUnapplied, baseline)

        // Mutated mission state (after resolveMissionAmendment applied supersedesAC) hashes identically.
        var amendedApplied = amendedUnapplied
        amendedApplied.acceptance?[1].status = .superseded
        amendedApplied.acceptance?[1].supersededBy = "AC-2b"
        amendedApplied.acceptance?.append(MissionAcceptanceItem(
            id: "AC-2b", text: "Button saves GPX with UTType", stageTag: "S2", proofSignal: "Inspect UTType in save dialog"
        ))
        XCTAssertEqual(MissionPlanDigest.effectiveDigest(for: amendedApplied), effUnapplied)
    }

    // MARK: 3. Scoping & Acceptance Validation + Freeze on Approval

    func testSubmitPlanValidatesScopingAndAcceptanceAndApproveFreezesDigests() async throws {
        let (store, b, router, _, missionID) = makePlanningFixture()
        let stages: [[String: Any]] = [
            ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"],
            ["title": "Export button", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/Button.swift"], "size": "S"]
        ]

        // Duplicate AC ID rejected.
        let dupAC = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": stages,
            "acceptance": [
                ["id": "AC-1", "text": "First", "stage": "S1", "proof_signal": "Check 1"],
                ["id": "AC-1", "text": "Dup", "stage": "S2", "proof_signal": "Check 2"]
            ]
        ], context: mate)
        XCTAssertTrue(dupAC.isError)
        XCTAssertTrue(dupAC.text.contains("Duplicate"), dupAC.text)

        // Starting as passing rejected.
        let prePassing = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": stages,
            "acceptance": [
                ["id": "AC-1", "text": "First", "stage": "S1", "proof_signal": "Check 1", "status": "passing"]
            ]
        ], context: mate)
        XCTAssertTrue(prePassing.isError)
        XCTAssertTrue(prePassing.text.contains("failing"), prePassing.text)

        // Invalid stage mapping rejected.
        let badStage = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": stages,
            "acceptance": [
                ["id": "AC-1", "text": "First", "stage": "S9", "proof_signal": "Check 1"]
            ]
        ], context: mate)
        XCTAssertTrue(badStage.isError)
        XCTAssertTrue(badStage.text.contains("S9"), badStage.text)

        // Empty proof_signal rejected.
        let emptySignal = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": stages,
            "acceptance": [
                ["id": "AC-1", "text": "First", "stage": "S1", "proof_signal": "   "]
            ]
        ], context: mate)
        XCTAssertTrue(emptySignal.isError)
        XCTAssertTrue(emptySignal.text.contains("proof_signal"), emptySignal.text)

        // Scoping: not_searched without limit_reason rejected; covered without citations rejected.
        let badScope1 = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": stages,
            "scoping": [["lens": "history", "status": "not_searched"]]
        ], context: mate)
        XCTAssertTrue(badScope1.isError)
        XCTAssertTrue(badScope1.text.contains("limit_reason"), badScope1.text)

        let badScope2 = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": stages,
            "scoping": [["lens": "code", "status": "covered", "citations": []]]
        ], context: mate)
        XCTAssertTrue(badScope2.isError)
        XCTAssertTrue(badScope2.text.contains("citation"), badScope2.text)

        // Valid submission succeeds.
        let ok = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Two-stage GPX export plan (D1).",
            "stages": stages,
            "scoping": [
                ["lens": "code", "status": "covered", "citations": ["Sources/GPX.swift"]],
                ["lens": "product_surfaces", "status": "covered", "citations": ["Trail detail toolbar"]],
                ["lens": "related_features", "status": "nothing_found"],
                ["lens": "history", "status": "not_searched", "limit_reason": "No prior GPX code"]
            ],
            "acceptance": [
                ["id": "AC-1", "text": "GPX writer outputs valid XML", "stage": "S1", "proof_signal": "Validate GPX 1.1"],
                ["id": "AC-2", "text": "Export button saves GPX", "stage": "S2", "proof_signal": "Click Export"]
            ]
        ], context: mate)
        XCTAssertFalse(ok.isError, ok.text)

        // Human approves plan -> freezes originalPlanDigest, effectivePlanDigest, and frozenAt.
        let approved = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))
        XCTAssertTrue(approved.mission.isFrozen)
        XCTAssertNotNil(approved.mission.originalPlanDigest)
        XCTAssertEqual(approved.mission.originalPlanDigest, approved.mission.effectivePlanDigest)
        XCTAssertNotNil(approved.mission.frozenAt)
        XCTAssertEqual(approved.mission.allScoping.count, 4)
        XCTAssertEqual(approved.mission.allAcceptance.map(\.status), [.failing, .failing])
    }

    // MARK: 4. MCP Self-Approval Refusal, Frozen Guards & UI-Only Amendment Resolution

    func testMCPSelfApprovalRefusedAndUIResolutionUpdatesEffectiveDigestAndSupersedesAC() async throws {
        let (store, b, router, _, missionID) = makePlanningFixture()
        let stages: [[String: Any]] = [
            ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"],
            ["title": "Export button", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/Button.swift"], "size": "S"]
        ]
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": stages,
            "acceptance": [
                ["id": "AC-1", "text": "GPX writer outputs valid XML", "stage": "S1", "proof_signal": "Validate GPX 1.1"],
                ["id": "AC-2", "text": "Export button saves GPX", "stage": "S2", "proof_signal": "Click Export"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        let approved = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))
        let originalDigest = try XCTUnwrap(approved.mission.originalPlanDigest)

        // 1. Direct edits to `acceptance` refused once frozen.
        let directAC = await router.call(name: "clawban_update_mission", arguments: [
            "acceptance": [["id": "AC-1", "text": "Tampered", "stage": "S1", "proof_signal": "x"]]
        ], context: mate)
        XCTAssertTrue(directAC.isError)
        XCTAssertTrue(directAC.text.contains("frozen"), directAC.text)

        // 2. Detaching a frozen stage card without an approved amendment is refused.
        let detachRefused = await router.call(name: "clawban_update_mission", arguments: [
            "remove_cards": [approved.cards[1].id.uuidString]
        ], context: mate)
        XCTAssertTrue(detachRefused.isError)
        XCTAssertTrue(detachRefused.text.contains("Cannot detach frozen stage card"), detachRefused.text)

        // 3. MCP self-approval attempts are REFUSED even for an unauthenticated `.interactive` caller (empty ToolContext)!
        let interactive = ToolContext()
        let selfApprove1 = await router.call(name: "clawban_update_mission", arguments: [
            "board": b.name,
            "approve_amendment": 1
        ], context: interactive)
        XCTAssertTrue(selfApprove1.isError)
        XCTAssertTrue(selfApprove1.text.contains("Clawban UI"), selfApprove1.text)

        let selfApprove2 = await router.call(name: "clawban_update_mission", arguments: [
            "board": b.name,
            "pending_amendment": [
                "reason": "Sneak approval",
                "affected_stages": ["S2"],
                "summary": "Self approve",
                "status": "approved"
            ]
        ], context: interactive)
        XCTAssertTrue(selfApprove2.isError)
        XCTAssertTrue(selfApprove2.text.contains("Clawban UI"), selfApprove2.text)

        let selfApprove3 = await router.call(name: "clawban_update_mission", arguments: [
            "board": b.name,
            "pending_amendment": [
                "reason": "Sneak timestamp",
                "affected_stages": ["S2"],
                "summary": "Stamp approvedAt",
                "approved_at": "2026-12-20T00:00:00Z"
            ]
        ], context: interactive)
        XCTAssertTrue(selfApprove3.isError)
        XCTAssertTrue(selfApprove3.text.contains("Clawban UI"), selfApprove3.text)

        // 4. Filing a valid pending amendment + escape succeeds with status = .pending, approvedAt = nil.
        let propose = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Need explicit UTType",
                "affected_stages": ["S2"],
                "summary": "Supersede AC-2 with UTType check",
                "supersedes_ac": [[
                    "id": "AC-2",
                    "replacement_id": "AC-2b",
                    "replacement_text": "Export button saves GPX with com.topografix.gpx UTType",
                    "stage_tag": "S2",
                    "proof_signal": "Check Save dialog UTType"
                ]]
            ],
            "escapes": [[
                "stage": "S2",
                "kind": "scope",
                "description": "Info.plist UTType was missed in scoping."
            ]]
        ], context: mate)
        XCTAssertFalse(propose.isError, propose.text)

        let pendingMission = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(pendingMission.allAmendments.count, 1)
        XCTAssertEqual(pendingMission.allAmendments[0].status, .pending)
        XCTAssertNil(pendingMission.allAmendments[0].approvedAt)
        XCTAssertEqual(pendingMission.effectivePlanDigest, originalDigest, "Pending amendment must not alter effectivePlanDigest")
        XCTAssertEqual(pendingMission.allAcceptance.count, 2, "Pending amendment must not mutate acceptance chain yet")
        XCTAssertEqual(pendingMission.allEscapes.count, 1)

        // 5. Rejecting an amendment leaves original and effective digests unchanged.
        let rejected = try XCTUnwrap(store.resolveMissionAmendment(1, approved: false, missionID: missionID, boardID: b.id))
        XCTAssertEqual(rejected.amendment.status, .rejected)
        XCTAssertNil(rejected.amendment.approvedAt)
        XCTAssertEqual(rejected.mission.effectivePlanDigest, originalDigest)
        XCTAssertEqual(rejected.mission.allAcceptance.count, 2)

        // 6. Propose #2 and approve via UI-only `AppStore.resolveMissionAmendment`.
        let propose2 = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Need explicit UTType",
                "affected_stages": ["S2"],
                "summary": "Supersede AC-2 with UTType check",
                "supersedes_ac": [[
                    "id": "AC-2",
                    "replacement_id": "AC-2b",
                    "replacement_text": "Export button saves GPX with com.topografix.gpx UTType",
                    "stage_tag": "S2",
                    "proof_signal": "Check Save dialog UTType"
                ]]
            ]
        ], context: mate)
        XCTAssertFalse(propose2.isError, propose2.text)

        let approvedRes = try XCTUnwrap(store.resolveMissionAmendment(2, approved: true, missionID: missionID, boardID: b.id))
        XCTAssertEqual(approvedRes.amendment.status, .approved)
        XCTAssertNotNil(approvedRes.amendment.approvedAt)
        XCTAssertEqual(approvedRes.mission.originalPlanDigest, originalDigest, "originalPlanDigest MUST stay immutable")
        XCTAssertNotEqual(approvedRes.mission.effectivePlanDigest, originalDigest, "effectivePlanDigest MUST update after approval")
        XCTAssertEqual(approvedRes.mission.effectivePlanDigest, MissionPlanDigest.effectiveDigest(for: approvedRes.mission))

        let ac2 = try XCTUnwrap(approvedRes.mission.allAcceptance.first(where: { $0.id == "AC-2" }))
        XCTAssertEqual(ac2.status, .superseded)
        XCTAssertEqual(ac2.supersededBy, "AC-2b")
        let ac2b = try XCTUnwrap(approvedRes.mission.allAcceptance.first(where: { $0.id == "AC-2b" }))
        XCTAssertEqual(ac2b.status, .failing)
        XCTAssertEqual(ac2b.stageTag, "S2")

        // 7. Now that S2 has an approved amendment, detaching S2's card is allowed.
        let detachAllowed = await router.call(name: "clawban_update_mission", arguments: [
            "remove_cards": [approved.cards[1].id.uuidString]
        ], context: mate)
        XCTAssertFalse(detachAllowed.isError, detachAllowed.text)
    }

    // MARK: 5. Brief-Drift Launch Protection

    func testFrozenStageBriefDriftBlocksStartAgentUntilRestoredOrAmendedInUI() async throws {
        let (store, b, router, _, missionID) = makePlanningFixture()
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": [
                ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        let approved = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))
        let s1Card = approved.cards[0]

        // Untouched card passes startGateRefusal.
        XCTAssertNil(Missions.startGateRefusal(
            for: s1Card.id, in: approved.mission, cards: store.cards(in: b.id), board: store.board(b.id)!
        ))

        // Mutate card.notes via clawban_update_card -> brief drift!
        let driftedBrief = Self.goodBrief + "\n- [ ] Sneak extra scope without amendment"
        let editCard = await router.call(name: "clawban_update_card", arguments: [
            "card": s1Card.id.uuidString,
            "notes": driftedBrief
        ], context: mate)
        XCTAssertFalse(editCard.isError, editCard.text)

        // clawban_start_agent MUST refuse due to brief drift (T3 path).
        let t3Refused = await router.call(name: "clawban_start_agent", arguments: [
            "card": s1Card.id.uuidString
        ], context: mate)
        XCTAssertTrue(t3Refused.isError)
        XCTAssertTrue(t3Refused.text.contains("drifted from the approved frozen brief"), t3Refused.text)

        // Same refusal fires before Rex launch path too.
        store.syncMutate { data in
            if let i = data.boards.firstIndex(where: { $0.id == b.id }) {
                data.boards[i].rex = RexWorkspaceLink(repoPath: "/tmp/rex", repoTitle: "rex")
            }
        }
        let rexRefused = await router.call(name: "clawban_start_agent", arguments: [
            "card": s1Card.id.uuidString
        ], context: mate)
        XCTAssertTrue(rexRefused.isError)
        XCTAssertTrue(rexRefused.text.contains("drifted from the approved frozen brief"), rexRefused.text)

        // Proposing a pending amendment with updated_briefs still refuses while pending.
        let propose = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Need extra XML validation step",
                "affected_stages": ["S1"],
                "summary": "Update S1 brief",
                "updated_briefs": [["stage": "S1", "brief": driftedBrief]]
            ]
        ], context: mate)
        XCTAssertFalse(propose.isError, propose.text)
        XCTAssertNotNil(Missions.startGateRefusal(
            for: s1Card.id, in: store.board(b.id)!.allMissions[0], cards: store.cards(in: b.id), board: store.board(b.id)!
        ))

        // Approving the amendment in UI updates both stage.brief and card.notes -> drift resolved!
        let resolved = try XCTUnwrap(store.resolveMissionAmendment(1, approved: true, missionID: missionID, boardID: b.id))
        XCTAssertEqual(store.card(s1Card.id)?.notes, driftedBrief)
        XCTAssertNil(Missions.startGateRefusal(
            for: s1Card.id, in: resolved.mission, cards: store.cards(in: b.id), board: store.board(b.id)!
        ))
    }

    // MARK: 6. Explicit Per-AC Evidence Transitions (MCP + PRProof)

    func testExplicitPerACEvidenceRequiredAndGenericProofNeverFlipsACs() async throws {
        let (store, b, router, monitor, missionID) = makePlanningFixture()
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": [
                ["title": "GPX writer", "brief": Self.goodBrief],
                ["title": "Export button", "brief": Self.goodBrief]
            ],
            "acceptance": [
                ["id": "AC-1", "text": "Writer emits valid GPX 1.1", "stage": "S1", "proof_signal": "Validate XML"],
                ["id": "AC-2", "text": "Writer preserves elevation points", "stage": "S1", "proof_signal": "Verify 812 points"],
                ["id": "AC-3", "text": "Button writes file to disk", "stage": "S2", "proof_signal": "Click Export"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        let approved = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))
        let sha1 = "111222333444555666777888999000aaabbbcccd"
        let prURL = "https://github.com/demo/trailhead/pull/41"
        store.setAgent(CardAgent(threadID: "t-s1", status: .completed, pullRequests: [
            PullRequestRef(number: 41, url: prURL, state: "open")
        ]), for: approved.cards[0].id)

        // 1. Generic ## Proof paragraph via clawban_stage_proof flips ZERO ACs.
        let generic = await router.call(name: "clawban_stage_proof", arguments: [
            "stage": "S1",
            "proof": "Opened app and verified GPX export works great for AC-1 and AC-2.",
            "head_sha": sha1
        ], context: mate)
        XCTAssertFalse(generic.isError, generic.text)
        XCTAssertEqual(store.board(b.id)?.allMissions.first?.allAcceptance.map(\.status), [.failing, .failing, .failing])

        // 2. passing_ac without head_sha (when PR headSHA not cached) is REFUSED.
        let noSHA = await router.call(name: "clawban_stage_proof", arguments: [
            "stage": "S1",
            "proof": "Verified AC-1.",
            "passing_ac": [["id": "AC-1", "evidence": "Validated 812 points against GPX 1.1 XSD"]]
        ], context: mate)
        XCTAssertTrue(noSHA.isError)
        XCTAssertTrue(noSHA.text.contains("head_sha"), noSHA.text)

        // 3. passing_ac referencing AC from another stage (AC-3 belongs to S2) is REFUSED.
        let wrongStage = await router.call(name: "clawban_stage_proof", arguments: [
            "stage": "S1",
            "proof": "Verified.",
            "head_sha": sha1,
            "passing_ac": [["id": "AC-3", "evidence": "Clicked button"]]
        ], context: mate)
        XCTAssertTrue(wrongStage.isError)
        XCTAssertTrue(wrongStage.text.contains("belongs to S2"), wrongStage.text)

        // 4. Explicit passing_ac for AC-1 flips ONLY AC-1 with evidence + proofHeadSHA + verifiedAt.
        let passAC1 = await router.call(name: "clawban_stage_proof", arguments: [
            "stage": "S1",
            "proof": "Verified GPX writer in running app.",
            "head_sha": sha1,
            "passing_ac": [["id": "AC-1", "evidence": "Validated Trail 4 output against GPX 1.1 schema"]]
        ], context: mate)
        XCTAssertFalse(passAC1.isError, passAC1.text)

        let afterAC1 = try XCTUnwrap(store.board(b.id)?.allMissions.first?.allAcceptance)
        XCTAssertEqual(afterAC1[0].status, .passing)
        XCTAssertEqual(afterAC1[0].evidence, "Validated Trail 4 output against GPX 1.1 schema")
        XCTAssertEqual(afterAC1[0].proofHeadSHA, sha1)
        XCTAssertNotNil(afterAC1[0].verifiedAt)
        XCTAssertEqual(afterAC1[1].status, .failing, "AC-2 was not explicitly verified and must stay failing")
        XCTAssertEqual(afterAC1[2].status, .failing)

        // 5. PRProof structured AC lines: unchecked `- [ ]` is ignored; `- [x] AC-2: ...` flips ONLY AC-2 when headSHA exists.
        let prBodyProof = """
        1. Ran app on Trail 4.
        - [x] AC-2: Confirmed 812 elevation points matched source trail
        - [ ] AC-3: Not tested yet
        """
        let extracted = PRProof.extractACEvidence(from: prBodyProof)
        XCTAssertEqual(extracted.count, 1)
        XCTAssertEqual(extracted[0].id, "AC-2")
        XCTAssertEqual(extracted[0].evidence, "Confirmed 812 elevation points matched source trail")

        // Reset S1 proofSource to PR-captured simulation and verify captureStageProofs pins AC-2 with headSHA.
        store.updateMissions(boardID: b.id) {
            $0[0].stages[0].proof = nil
            $0[0].stages[0].proofSource = nil
        }
        let sha2 = "222333444555666777888999000aaabbbcccddde"
        var details = PRDetails(
            url: prURL, number: 41, title: "S1 GPX writer", state: "open",
            isDraft: false, review: .reviewRequired, checks: .passing
        )
        details.headSHA = sha2
        details.proofText = prBodyProof
        monitor.prs.seed([details])
        let capturedCount = store.captureStageProofs(boardID: b.id, details: { monitor.prs.details($0) })
        XCTAssertEqual(capturedCount, 1)
        let afterCapture = try XCTUnwrap(store.board(b.id)?.allMissions.first?.allAcceptance)
        XCTAssertEqual(afterCapture[1].status, .passing)
        XCTAssertEqual(afterCapture[1].evidence, "Confirmed 812 elevation points matched source trail")
        XCTAssertEqual(afterCapture[1].proofHeadSHA, sha2)
        XCTAssertEqual(afterCapture[2].status, .failing)
    }

    // MARK: 7. Closing Sweep Regressions (S5/S6/S8)

    func testMissionHandoffDigestRoundTripsAcrossEncodeDecodeAndStoreReload() throws {
        let writtenAt = Date(timeIntervalSince1970: 1_770_123_456)
        let prov = HandoffDigestProvenance(
            sessionID: "rex-session-42",
            writtenAt: writtenAt,
            pathOrCanvasID: "mission-notes:demo"
        )
        var m = Mission(title: "Digest persistence", goal: "Survive restart")
        m.handoffDigest = prov

        let data = try JSONEncoder().encode(m)
        let decoded = try JSONDecoder().decode(Mission.self, from: data)
        XCTAssertEqual(decoded.handoffDigest, prov, "Mission.init(from:) must decode handoffDigest")

        // Verify persistence through AppStore save + fresh load from store.json.
        let storeURL = dir.appendingPathComponent("handoff-store.json")
        let store1 = AppStore(fileURL: storeURL)
        var board = Board(name: "Trailhead", columns: Board.projectColumns())
        board.missions = [m]
        _ = store1.addBoard(board)
        store1.saveNow()

        let store2 = AppStore(fileURL: storeURL)
        let reloaded = try XCTUnwrap(store2.boards.first(where: { $0.name == "Trailhead" })?.allMissions.first)
        XCTAssertEqual(reloaded.handoffDigest, prov, "Mission.handoffDigest must survive AppStore restart")
    }

    func testSubmitPlanTOCTOUGuardAbortsIfApprovedOrQuestionAddedAcrossAwait() async throws {
        // 1. Mission gets approved (frozen + Build cards created) while `validateMissionPlan` is suspended across `await`.
        let (store, b, router, _, missionID) = makePlanningFixture()
        let initialSubmit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Initial plan",
            "stages": [
                ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"]
            ]
        ], context: mate)
        XCTAssertFalse(initialSubmit.isError, initialSubmit.text)

        var approvedCards: [Card] = []
        router.validateMissionPlan = { specs, root in
            // Simulate user clicking Approve on MainActor while async validation is in flight.
            let res = await MainActor.run {
                store.approveMission(missionID, boardID: b.id)
            }
            if let cards = res?.cards {
                await MainActor.run { approvedCards = cards }
            }
            return MissionPlanValidator.validateSync(specs: specs, repoFiles: nil)
        }

        let racedResubmit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Stale resubmit after approval",
            "stages": [
                ["title": "Overwritten stage", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/Other.swift"], "size": "M"]
            ]
        ], context: mate)
        XCTAssertTrue(racedResubmit.isError, "TOCTOU resubmit must abort when mission was approved across await")
        let mAfter = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(mAfter.phase, .build, "Phase must remain .build")
        XCTAssertTrue(mAfter.isFrozen, "Mission must remain frozen")
        XCTAssertEqual(mAfter.stages.count, 1)
        XCTAssertEqual(mAfter.stages[0].title, "GPX writer", "Frozen stage title must not be overwritten")
        XCTAssertEqual(mAfter.stages[0].cardID, approvedCards.first?.id, "Frozen stage cardID must remain intact")

        // 2. Pending question added while `validateMissionPlan` is suspended across `await`.
        let (store2, b2, router2, _, m2ID) = makePlanningFixture()
        router2.validateMissionPlan = { specs, _ in
            await MainActor.run {
                store2.updateMissions(boardID: b2.id) { list in
                    if let idx = list.firstIndex(where: { $0.id == m2ID }) {
                        list[idx].questions.append(MissionQuestion(question: "Late blocking question?"))
                    }
                }
            }
            return MissionPlanValidator.validateSync(specs: specs, repoFiles: nil)
        }
        let racedQuestion = await router2.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan submitted while question arrived",
            "stages": [
                ["title": "Stage 1", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/A.swift"], "size": "S"]
            ]
        ], context: mate)
        XCTAssertTrue(racedQuestion.isError, "TOCTOU submit must abort when pending question arrived across await")
        XCTAssertEqual(store2.board(b2.id)?.allMissions.first?.phase, .planning)
    }

    func testUpdateMissionRejectsScopingAndAcceptanceInApprovePhase() async throws {
        let (store, b, router, _, _) = makePlanningFixture()
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan v1",
            "stages": [
                ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"]
            ],
            "scoping": [
                ["lens": "code", "status": "covered", "citations": ["Sources/GPX.swift"]]
            ],
            "acceptance": [
                ["id": "AC-1", "text": "Original AC", "stage": "S1", "proof_signal": "Check XML"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        let before = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(before.phase, .approve)
        XCTAssertEqual(before.planRevision, 1)

        // Direct scoping edit in `.approve` must be refused without changing scoping or planRevision.
        let editScoping = await router.call(name: "clawban_update_mission", arguments: [
            "scoping": [["lens": "code", "status": "nothing_found"]]
        ], context: mate)
        XCTAssertTrue(editScoping.isError, "Direct scoping edit in .approve must be rejected")
        XCTAssertTrue(editScoping.text.contains("Plan"), editScoping.text)

        // Direct acceptance edit in `.approve` must be refused without changing acceptance or planRevision.
        let editAcceptance = await router.call(name: "clawban_update_mission", arguments: [
            "acceptance": [["id": "AC-1", "text": "Silent post-review tamper", "stage": "S1", "proof_signal": "Check"]]
        ], context: mate)
        XCTAssertTrue(editAcceptance.isError, "Direct acceptance edit in .approve must be rejected")
        XCTAssertTrue(editAcceptance.text.contains("Plan"), editAcceptance.text)

        let after = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertEqual(after.allScoping, before.allScoping)
        XCTAssertEqual(after.allAcceptance, before.allAcceptance)
        XCTAssertEqual(after.planRevision, 1)
    }

    func testPendingAmendmentCollisionsAndOutOfSeqApprovalBriefDigestParity() async throws {
        let (store, b, router, _, missionID) = makePlanningFixture()
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": [
                ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"],
                ["title": "Export button", "brief": Self.goodBrief, "deps": ["S1"], "write_scopes": ["Sources/Button.swift"], "size": "S"]
            ],
            "acceptance": [
                ["id": "AC-1", "text": "Original AC-1", "stage": "S1", "proof_signal": "Signal 1"],
                ["id": "AC-2", "text": "Original AC-2", "stage": "S2", "proof_signal": "Signal 2"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        let approved = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))
        let s1CardID = approved.cards[0].id

        // Propose pending Amendment #1 targeting AC-1 -> AC-1b and updating S1 brief to v1.
        let briefV1 = Self.goodBrief + "\n<!-- brief-v1 -->"
        let prop1 = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Amend S1 v1",
                "affected_stages": ["S1"],
                "summary": "Amendment #1",
                "supersedes_ac": [[
                    "id": "AC-1", "replacement_id": "AC-1b",
                    "replacement_text": "Replaced AC-1", "stage_tag": "S1", "proof_signal": "Signal 1b"
                ]],
                "updated_briefs": [["stage": "S1", "brief": briefV1]]
            ]
        ], context: mate)
        XCTAssertFalse(prop1.isError, prop1.text)

        // Collision A: proposing another pending amendment targeting the SAME pending target AC-1 must fail.
        let dupTarget = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Conflicting AC-1 target",
                "affected_stages": ["S1"],
                "summary": "Collide on target",
                "supersedes_ac": [[
                    "id": "AC-1", "replacement_id": "AC-1c",
                    "replacement_text": "Another replacement", "stage_tag": "S1", "proof_signal": "Signal 1c"
                ]]
            ]
        ], context: mate)
        XCTAssertTrue(dupTarget.isError, "Colliding pending target AC id must be rejected")
        XCTAssertTrue(dupTarget.text.contains("Amendment #1"), dupTarget.text)

        // Collision B: proposing another pending amendment reusing pending replacement_id AC-1b must fail.
        let dupRepID = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Conflicting replacement_id",
                "affected_stages": ["S2"],
                "summary": "Collide on replacement_id",
                "supersedes_ac": [[
                    "id": "AC-2", "replacement_id": "AC-1b",
                    "replacement_text": "Reused replacement id", "stage_tag": "S2", "proof_signal": "Signal 2b"
                ]]
            ]
        ], context: mate)
        XCTAssertTrue(dupRepID.isError, "Colliding pending replacement_id must be rejected")
        XCTAssertTrue(dupRepID.text.contains("Amendment #1"), dupRepID.text)

        // Propose valid pending Amendment #2 targeting AC-2 -> AC-2b and updating S1 brief to v2.
        let briefV2 = Self.goodBrief + "\n<!-- brief-v2 -->"
        let prop2 = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Amend S1 v2",
                "affected_stages": ["S1", "S2"],
                "summary": "Amendment #2",
                "supersedes_ac": [[
                    "id": "AC-2", "replacement_id": "AC-2b",
                    "replacement_text": "Replaced AC-2", "stage_tag": "S2", "proof_signal": "Signal 2b"
                ]],
                "updated_briefs": [["stage": "S1", "brief": briefV2]]
            ]
        ], context: mate)
        XCTAssertFalse(prop2.isError, prop2.text)

        // Snapshot mission BEFORE approvals to verify unapplied seq-order replay matches out-of-order live approval.
        var unappliedSnapshot = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        let fixedNow = Date(timeIntervalSince1970: 1_770_500_000)
        unappliedSnapshot.amendments?[0].status = .approved
        unappliedSnapshot.amendments?[0].approvedAt = fixedNow
        unappliedSnapshot.amendments?[1].status = .approved
        unappliedSnapshot.amendments?[1].approvedAt = fixedNow
        let canonicalDigest = MissionPlanDigest.effectiveDigest(for: unappliedSnapshot)

        // Approve OUT OF SEQ ORDER: #2 first, then #1!
        let res2 = try XCTUnwrap(store.resolveMissionAmendment(2, approved: true, missionID: missionID, boardID: b.id, now: fixedNow))
        XCTAssertEqual(res2.mission.stages[0].brief, briefV2)
        XCTAssertEqual(store.card(s1CardID)?.notes, briefV2)

        let res1 = try XCTUnwrap(store.resolveMissionAmendment(1, approved: true, missionID: missionID, boardID: b.id, now: fixedNow))
        // Higher seq (#2) MUST still win in live stage.brief and card.notes, matching effectiveDigest!
        XCTAssertEqual(res1.mission.stages[0].brief, briefV2, "Out-of-seq approval must keep seq-order brief parity (seq #2 wins)")
        XCTAssertEqual(store.card(s1CardID)?.notes, briefV2, "Card notes must stay synced to canonical seq-order brief")
        XCTAssertEqual(res1.mission.allAcceptance.map(\.id), ["AC-1", "AC-2", "AC-1b", "AC-2b"],
                       "Acceptance replacement order must follow canonical seq order")
        XCTAssertEqual(res1.mission.effectivePlanDigest, canonicalDigest,
                       "Out-of-seq approval effectivePlanDigest must match canonical seq-order replay")
        XCTAssertEqual(res1.mission.effectivePlanDigest, MissionPlanDigest.effectiveDigest(for: res1.mission))
    }

    func testOpenPRHeadAdvanceMarksPassingAcceptanceItemsStaleInModelAndMissionInfo() async throws {
        let (store, b, router, monitor, missionID) = makePlanningFixture()
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": [
                ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"]
            ],
            "acceptance": [
                ["id": "AC-1", "text": "Exports valid GPX", "stage": "S1", "proof_signal": "Validate XML"],
                ["id": "AC-2", "text": "Preserves elevation", "stage": "S1", "proof_signal": "Check 812 pts"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        let approved = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))
        let prURL = "https://github.com/demo/trailhead/pull/77"
        let sha1 = "aaaa1111bbbb2222cccc3333dddd4444eeee5555"
        let sha2 = "ffff9999eeee8888dddd7777cccc6666bbbb5555"
        store.setAgent(CardAgent(threadID: "t-s1", status: .completed, pullRequests: [
            PullRequestRef(number: 77, url: prURL, state: "open")
        ]), for: approved.cards[0].id)

        // Mark AC-1 passing at sha1; leave AC-2 failing.
        let proofRes = await router.call(name: "clawban_stage_proof", arguments: [
            "stage": "S1",
            "proof": "Verified AC-1 at sha1.",
            "head_sha": sha1,
            "passing_ac": [["id": "AC-1", "evidence": "XML schema passed"]]
        ], context: mate)
        XCTAssertFalse(proofRes.isError, proofRes.text)

        // While PR head == sha1: NOT stale.
        var prDetails = PRDetails(url: prURL, number: 77, title: "S1", state: "open", isDraft: false, review: .approved, checks: .passing)
        prDetails.headSHA = sha1
        monitor.prs.seed([prDetails])
        let freshMission = try XCTUnwrap(store.board(b.id)?.allMissions.first)
        XCTAssertTrue(Missions.staleAcceptanceDiffs(for: freshMission, cardLookup: { store.card($0) }, details: { monitor.prs.details($0) }).isEmpty)

        // PR head advances to sha2 while open -> AC-1 becomes stale, AC-2 (failing) stays non-stale.
        prDetails.headSHA = sha2
        monitor.prs.seed([prDetails])
        let staleDiffs = Missions.staleAcceptanceDiffs(for: freshMission, cardLookup: { store.card($0) }, details: { monitor.prs.details($0) })
        XCTAssertEqual(staleDiffs["AC-1"], "aaaa111 → ffff999")
        XCTAssertNil(staleDiffs["AC-2"])

        // `ToolRouter.missionInfo` propagates `proof_stale`, `effective_status: "stale"`, `stale_diff`, and `current_head_sha`.
        let info = ToolRouter.missionInfo(
            freshMission,
            stageStatuses: [.prOpen],
            prs: [PullRequestRef(number: 77, url: prURL, state: "open")],
            prDetails: [prDetails]
        )
        let acList = try XCTUnwrap(info["acceptance"] as? [[String: Any]])
        let ac1Dict = try XCTUnwrap(acList.first(where: { ($0["id"] as? String) == "AC-1" }))
        XCTAssertEqual(ac1Dict["proof_stale"] as? Bool, true)
        XCTAssertEqual(ac1Dict["effective_status"] as? String, "stale")
        XCTAssertEqual(ac1Dict["stale_diff"] as? String, "aaaa111 → ffff999")
        XCTAssertEqual(ac1Dict["current_head_sha"] as? String, sha2)

        let ac2Dict = try XCTUnwrap(acList.first(where: { ($0["id"] as? String) == "AC-2" }))
        XCTAssertNil(ac2Dict["proof_stale"])

        // Once PR merges, passing AC is no longer stale.
        prDetails.state = "merged"
        monitor.prs.seed([prDetails])
        XCTAssertTrue(Missions.staleAcceptanceDiffs(for: freshMission, cardLookup: { store.card($0) }, details: { monitor.prs.details($0) }).isEmpty)
    }

    func testProposingAmendmentRejectedOutsideBuildPhase() async throws {
        let (store, b, router, _, missionID) = makePlanningFixture()
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": [
                ["title": "GPX writer", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/GPX.swift"], "size": "S"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        _ = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))

        for nonBuildPhase: MissionPhase in [.checks, .done, .cancelled] {
            store.updateMissions(boardID: b.id) { list in
                if let idx = list.firstIndex(where: { $0.id == missionID }) {
                    list[idx].phase = nonBuildPhase
                }
            }
            let res = await router.call(name: "clawban_update_mission", arguments: [
                "mission": missionID.uuidString,
                "pending_amendment": [
                    "reason": "Late amendment",
                    "affected_stages": ["S1"],
                    "summary": "Should not strand isWaitingOnUser"
                ]
            ], context: mate)
            XCTAssertTrue(res.isError, "Proposing amendment in \(nonBuildPhase.rawValue) must be rejected")
            XCTAssertTrue(res.text.contains("Build"), res.text)
            let m = try XCTUnwrap(store.board(b.id)?.allMissions.first)
            XCTAssertTrue(m.pendingAmendments.isEmpty)
            XCTAssertFalse(m.isWaitingOnUser)
        }
    }

    func testDuplicateDecodedScopingLensesDeduplicateSafelyWithoutCrashing() throws {
        let duplicateJSON = """
        [
            {"lens": "code", "status": "nothing_found", "citations": []},
            {"lens": "code", "status": "covered", "citations": ["Sources/A.swift"]},
            {"lens": "history", "status": "not_searched", "citations": [], "limitReason": "New module"}
        ]
        """
        let decoded = try JSONDecoder().decode([MissionScopeCoverage].self, from: Data(duplicateJSON.utf8))
        let deduped = MissionScopingStrip.deduplicatedByLens(decoded)
        XCTAssertEqual(deduped.count, 2)
        XCTAssertEqual(deduped[.code]?.status, .covered)
        XCTAssertEqual(deduped[.code]?.citations, ["Sources/A.swift"])
        XCTAssertEqual(deduped[.history]?.status, .notSearched)
    }

    func testS5MCPArrayAndBriefLengthCapsAreEnforced() async throws {
        let (store, b, router, _, missionID) = makePlanningFixture()

        // 1. `acceptance` over Missions.maxAcceptanceItems rejected.
        let tooManyACs: [[String: Any]] = (1...(Missions.maxAcceptanceItems + 1)).map { i in
            ["id": "AC-\(i)", "text": "Criterion \(i)", "stage": "S1", "proof_signal": "Check \(i)"]
        }
        let acOverflow = await router.call(name: "clawban_update_mission", arguments: [
            "acceptance": tooManyACs
        ], context: mate)
        XCTAssertTrue(acOverflow.isError, "acceptance > maxAcceptanceItems must be rejected")
        XCTAssertTrue(acOverflow.text.contains("\(Missions.maxAcceptanceItems)"), acOverflow.text)

        // 2. Submit & approve a valid 1-stage plan so we can test Build-phase amendment & escape caps.
        let submit = await router.call(name: "clawban_submit_plan", arguments: [
            "summary": "Plan",
            "stages": [
                ["title": "Stage 1", "brief": Self.goodBrief, "deps": [], "write_scopes": ["Sources/A.swift"], "size": "S"]
            ],
            "acceptance": [
                ["id": "AC-1", "text": "Criterion 1", "stage": "S1", "proof_signal": "Check 1"]
            ]
        ], context: mate)
        XCTAssertFalse(submit.isError, submit.text)
        _ = try XCTUnwrap(store.approveMission(missionID, boardID: b.id))

        // 3. `updated_briefs` brief length > Missions.maxStageBriefLength rejected.
        let hugeBrief = String(repeating: "x", count: Missions.maxStageBriefLength + 1)
        let briefOverflow = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Too long brief",
                "affected_stages": ["S1"],
                "summary": "Huge brief",
                "updated_briefs": [["stage": "S1", "brief": hugeBrief]]
            ]
        ], context: mate)
        XCTAssertTrue(briefOverflow.isError, "updated_briefs brief > maxStageBriefLength must be rejected")
        XCTAssertTrue(briefOverflow.text.contains("\(Missions.maxStageBriefLength)"), briefOverflow.text)

        // 4. `updated_briefs` array count > Missions.maxStages rejected.
        let tooManyBriefs: [[String: Any]] = (1...(Missions.maxStages + 1)).map { _ in
            ["stage": "S1", "brief": "Short brief"]
        }
        let briefCountOverflow = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "Too many brief entries",
                "affected_stages": ["S1"],
                "summary": "Many briefs",
                "updated_briefs": tooManyBriefs
            ]
        ], context: mate)
        XCTAssertTrue(briefCountOverflow.isError, "updated_briefs count > maxStages must be rejected")

        // 5. `escapes` over Missions.maxEscapes rejected (both single batch and cumulative).
        let batch51: [[String: Any]] = (1...(Missions.maxEscapes + 1)).map { i in
            ["stage": "S1", "kind": "scope", "description": "Escape \(i)"]
        }
        let escapeBatchOverflow = await router.call(name: "clawban_update_mission", arguments: [
            "escapes": batch51
        ], context: mate)
        XCTAssertTrue(escapeBatchOverflow.isError, "escapes batch > maxEscapes must be rejected")

        let batch50: [[String: Any]] = (1...Missions.maxEscapes).map { i in
            ["stage": "S1", "kind": "scope", "description": "Escape \(i)"]
        }
        let escapeOK = await router.call(name: "clawban_update_mission", arguments: [
            "escapes": batch50
        ], context: mate)
        XCTAssertFalse(escapeOK.isError, escapeOK.text)
        let escapeCumulativeOverflow = await router.call(name: "clawban_update_mission", arguments: [
            "escapes": [["stage": "S1", "kind": "scope", "description": "Escape 51"]]
        ], context: mate)
        XCTAssertTrue(escapeCumulativeOverflow.isError, "cumulative escapes > maxEscapes must be rejected")

        // 6. `amendments` at Missions.maxAmendments rejected.
        store.updateMissions(boardID: b.id) { list in
            if let idx = list.firstIndex(where: { $0.id == missionID }) {
                list[idx].amendments = (1...Missions.maxAmendments).map { seq in
                    MissionAmendment(seq: seq, reason: "r", affectedStages: ["S1"], summary: "s", status: .rejected)
                }
            }
        }
        let amendmentOverflow = await router.call(name: "clawban_update_mission", arguments: [
            "pending_amendment": [
                "reason": "One too many",
                "affected_stages": ["S1"],
                "summary": "Amendment #31"
            ]
        ], context: mate)
        XCTAssertTrue(amendmentOverflow.isError, "amendments >= maxAmendments must be rejected")
        XCTAssertTrue(amendmentOverflow.text.contains("\(Missions.maxAmendments)"), amendmentOverflow.text)
    }
}
