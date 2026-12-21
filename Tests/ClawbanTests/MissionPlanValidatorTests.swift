import Foundation
import XCTest
@testable import Clawban

final class MissionPlanValidatorTests: XCTestCase {
    private var tempDir: URL!

    override func setUp() {
        super.setUp()
        tempDir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-dag-test-\(UUID())")
        try? FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: tempDir)
        super.tearDown()
    }

    private func spec(_ title: String, deps: [String]? = nil, scopes: [String]? = nil, size: String? = nil) -> MissionPlanValidator.StageInput {
        MissionPlanValidator.StageInput(title: title, brief: "brief", deps: deps, writeScopes: scopes, size: size)
    }

    /// Creates a real git repository at `tempDir` with the given repo-relative files committed to HEAD.
    private func initGitRepo(files: [String]) throws -> String {
        func runGit(_ args: [String]) throws {
            let p = Process()
            p.executableURL = URL(fileURLWithPath: "/usr/bin/git")
            p.arguments = ["-C", tempDir.path] + args
            p.standardOutput = FileHandle.nullDevice
            p.standardError = FileHandle.nullDevice
            try p.run()
            p.waitUntilExit()
            XCTAssertEqual(p.terminationStatus, 0, "git \(args.joined(separator: " ")) failed")
        }
        try runGit(["init", "-q"])
        try runGit(["config", "user.email", "test@clawban.local"])
        try runGit(["config", "user.name", "Clawban Test"])
        for rel in files {
            let url = tempDir.appendingPathComponent(rel)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("// \(rel)\n".utf8).write(to: url)
        }
        try runGit(["add", "."])
        try runGit(["commit", "-q", "-m", "initial"])
        return tempDir.path
    }

    // MARK: PKT-GRAPH-001 & PKT-GRAPH-002

    func testLegacyLinearPlanPreservesNilDepsAndSequentialWaves() {
        let res = MissionPlanValidator.validateSync(
            specs: [spec("First"), spec("Second"), spec("Third")],
            repoFiles: nil
        )
        XCTAssertTrue(res.isValid, res.issues.map(\.formatted).joined(separator: "\n"))
        XCTAssertEqual(res.stages.count, 3)
        XCTAssertTrue(res.stages.allSatisfy { $0.depStageIDs == nil })
        XCTAssertEqual(MissionPlanValidator.waveNumbers(for: res.stages), [1, 2, 3])
    }

    func testResolvesStageTagsToStableUUIDsAndRejectsUnknownTags() {
        let valid = MissionPlanValidator.validateSync(
            specs: [
                spec("Root", deps: [], scopes: ["Sources/A.swift"], size: "s"),
                spec("Child", deps: ["s1"], scopes: ["Sources/B.swift"], size: "M")
            ],
            repoFiles: nil
        )
        XCTAssertTrue(valid.isValid, valid.issues.map(\.formatted).joined(separator: "\n"))
        XCTAssertEqual(valid.stages[0].depStageIDs, [])
        XCTAssertEqual(valid.stages[1].depStageIDs, [valid.stages[0].id])
        XCTAssertEqual(valid.stages[0].size, "S")
        XCTAssertEqual(valid.stages[1].size, "M")

        let invalid = MissionPlanValidator.validateSync(
            specs: [
                spec("Root", deps: []),
                spec("Bad", deps: ["S9", "nope"])
            ],
            repoFiles: nil
        )
        XCTAssertFalse(invalid.isValid)
        XCTAssertEqual(invalid.issues.filter { $0.code == "PKT-GRAPH-001" }.count, 2)
        XCTAssertTrue(invalid.issues[0].message.contains("S9"))
        XCTAssertTrue(invalid.issues[1].message.contains("nope"))
    }

    func testDetectsCyclesAndReportsExactCyclePath() {
        // 2-node cycle: S1 -> S2 -> S1
        let twoCycle = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: ["S2"]),
                spec("B", deps: ["S1"])
            ],
            repoFiles: nil
        )
        XCTAssertFalse(twoCycle.isValid)
        let cycleIssue = twoCycle.issues.first { $0.code == "PKT-GRAPH-002" }
        XCTAssertNotNil(cycleIssue)
        XCTAssertTrue(cycleIssue?.message.contains("S1 -> S2 -> S1") == true, cycleIssue?.message ?? "")

        // 3-node cycle: S1 -> S2 -> S3 -> S1
        let threeCycle = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: ["S2"]),
                spec("B", deps: ["S3"]),
                spec("C", deps: ["S1"])
            ],
            repoFiles: nil
        )
        let threeIssue = threeCycle.issues.first { $0.code == "PKT-GRAPH-002" }
        XCTAssertTrue(threeIssue?.message.contains("S1 -> S2 -> S3 -> S1") == true, threeIssue?.message ?? "")

        // Self-cycle: S1 -> S1
        let selfCycle = MissionPlanValidator.validateSync(
            specs: [spec("A", deps: ["S1"])],
            repoFiles: nil
        )
        let selfIssue = selfCycle.issues.first { $0.code == "PKT-GRAPH-002" }
        XCTAssertTrue(selfIssue?.message.contains("S1 -> S1") == true, selfIssue?.message ?? "")
    }

    // MARK: PKT-SCOPE-001

    func testRejectsInvalidGlobPathsLengthAndWithinStageNewPrefixConflicts() {
        let tooLong = String(repeating: "a", count: MissionPlanValidator.maxGlobLength + 1)
        let badInputs: [String] = [
            "",
            tooLong,
            "/etc/passwd",
            "~/code/foo.swift",
            "./Sources/Foo.swift",
            "Sources/../Secrets.swift",
            "Sources//Foo.swift",
            "Sources/Foo/",
            "Sources/[unclosed.swift",
            "new: ",
            "new: Sources/*.swift",
            "new: /abs/path.swift",
            "new: Sources/../escape.swift"
        ]
        for bad in badInputs {
            let res = MissionPlanValidator.validateSync(specs: [spec("S", scopes: [bad])], repoFiles: nil)
            XCTAssertFalse(res.isValid, "Expected PKT-SCOPE-001 for \"\(bad.prefix(40))\"")
            XCTAssertTrue(res.issues.contains { $0.code == "PKT-SCOPE-001" }, "Expected PKT-SCOPE-001 for \"\(bad.prefix(40))\"")
        }

        // Within-stage parent/child `new:` conflict
        let nested = MissionPlanValidator.validateSync(
            specs: [spec("S", scopes: ["new: Sources/Foo", "new: Sources/Foo/bar.swift"])],
            repoFiles: nil
        )
        XCTAssertFalse(nested.isValid)
        XCTAssertTrue(nested.issues.contains { $0.code == "PKT-SCOPE-001" && $0.message.contains("Sources/Foo") })

        // Invalid size rejected
        let badSize = MissionPlanValidator.validateSync(specs: [spec("S", size: "XXL")], repoFiles: nil)
        XCTAssertFalse(badSize.isValid)
        XCTAssertTrue(badSize.issues.contains { $0.code == "PKT-SCOPE-001" && $0.message.contains("XXL") })
    }

    // MARK: PKT-SCOPE-002 (Base-tree git ls-tree, new: conflicts, and fallback segment intersection)

    func testBaseTreeMatchingReportsExactConflictingFileFromRealGitRepo() async throws {
        let root = try initGitRepo(files: [
            "Sources/Clawban/Models/Missions.swift",
            "Sources/Clawban/Views/MissionViews.swift",
            "Sources/Clawban/Services/MCPTools.swift",
            "Tests/ClawbanTests/MissionTests.swift"
        ])

        // Overlapping unordered stages against real HEAD tree
        let overlap = await MissionPlanValidator.validate(
            specs: [
                spec("Root", deps: [], scopes: ["Sources/Clawban/Services/MCPTools.swift"]),
                spec("Models", deps: ["S1"], scopes: ["Sources/Clawban/Models/*.swift"]),
                spec("Broad", deps: ["S1"], scopes: ["Sources/Clawban/**/*.swift"])
            ],
            workspaceRoot: root
        )
        XCTAssertFalse(overlap.isValid)
        let issue = try XCTUnwrap(overlap.issues.first { $0.code == "PKT-SCOPE-002" })
        XCTAssertTrue(issue.message.contains("Sources/Clawban/Models/Missions.swift"),
                      "Should name the exact conflicting file from git ls-tree: \(issue.message)")

        // Disjoint unordered stages against real HEAD tree pass
        let disjoint = await MissionPlanValidator.validate(
            specs: [
                spec("Root", deps: [], scopes: ["Sources/Clawban/Services/MCPTools.swift"]),
                spec("Models", deps: ["S1"], scopes: ["Sources/Clawban/Models/*.swift"]),
                spec("Views", deps: ["S1"], scopes: ["Sources/Clawban/Views/*.swift"])
            ],
            workspaceRoot: root
        )
        XCTAssertTrue(disjoint.isValid, disjoint.issues.map(\.formatted).joined(separator: "\n"))

        // Ordered stages touching the exact same file pass
        let ordered = await MissionPlanValidator.validate(
            specs: [
                spec("First", deps: [], scopes: ["Sources/Clawban/Models/Missions.swift"]),
                spec("Second", deps: ["S1"], scopes: ["Sources/Clawban/Models/Missions.swift"])
            ],
            workspaceRoot: root
        )
        XCTAssertTrue(ordered.isValid, ordered.issues.map(\.formatted).joined(separator: "\n"))

        // Globs with no shared file in actual HEAD tree pass under base-tree matching
        let noRealOverlap = await MissionPlanValidator.validate(
            specs: [
                spec("A", deps: [], scopes: ["Sources/Clawban/**/*.swift"]),
                spec("B", deps: [], scopes: ["Sources/Clawban/**/NonexistentDir/*.swift"])
            ],
            workspaceRoot: root
        )
        XCTAssertTrue(noRealOverlap.isValid, noRealOverlap.issues.map(\.formatted).joined(separator: "\n"))
    }

    func testUntrackedNewDirectoryGlobOverlapTriggersPKTScope002InRealGitRepo() async throws {
        let root = try initGitRepo(files: [
            "Sources/Clawban/Models/Missions.swift",
            "Sources/Clawban/Services/MCPTools.swift"
        ])

        // Two unordered stages claiming overlapping globs over a brand-new/untracked directory
        // (zero tracked HEAD files match either glob) MUST trigger PKT-SCOPE-002.
        let overlap = await MissionPlanValidator.validate(
            specs: [
                spec("New feature root", deps: [], scopes: ["Sources/NewFeature/**"]),
                spec("New feature models", deps: [], scopes: ["Sources/NewFeature/Models/*.swift"])
            ],
            workspaceRoot: root
        )
        XCTAssertFalse(overlap.isValid, "Overlapping globs on an untracked/new directory must fail PKT-SCOPE-002")
        let issue = try XCTUnwrap(overlap.issues.first { $0.code == "PKT-SCOPE-002" })
        XCTAssertTrue(issue.message.contains("Sources/NewFeature/**"), issue.message)
        XCTAssertTrue(issue.message.contains("Sources/NewFeature/Models/*.swift"), issue.message)

        // Disjoint globs over separate new/untracked directories still pass.
        let disjoint = await MissionPlanValidator.validate(
            specs: [
                spec("Feature A", deps: [], scopes: ["Sources/NewFeatureA/**"]),
                spec("Feature B", deps: [], scopes: ["Sources/NewFeatureB/**"])
            ],
            workspaceRoot: root
        )
        XCTAssertTrue(disjoint.isValid, disjoint.issues.map(\.formatted).joined(separator: "\n"))
    }

    func testNewPathPrefixAndGlobConflictsAcrossUnorderedStages() {
        // Parent/child `new:` conflict across unordered stages
        let parentChild = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["new: Sources/Foo"]),
                spec("B", deps: [], scopes: ["new: Sources/Foo/bar.swift"])
            ],
            repoFiles: ["Sources/Existing.swift"]
        )
        XCTAssertFalse(parentChild.isValid)
        XCTAssertTrue(parentChild.issues.contains { $0.code == "PKT-SCOPE-002" && $0.message.contains("Sources/Foo") })

        // Segment boundary: `Sources/Foo` vs `Sources/FooBar/bar.swift` must NOT falsely conflict
        let siblingPrefix = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["new: Sources/Foo"]),
                spec("B", deps: [], scopes: ["new: Sources/FooBar/bar.swift"])
            ],
            repoFiles: ["Sources/Existing.swift"]
        )
        XCTAssertTrue(siblingPrefix.isValid, siblingPrefix.issues.map(\.formatted).joined(separator: "\n"))

        // `new:` file inside another unordered stage's glob
        let newVsGlob = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["new: Sources/Export/ZipArchive.swift"]),
                spec("B", deps: [], scopes: ["Sources/Export/*.swift"])
            ],
            repoFiles: ["Sources/Export/GPXWriter.swift"]
        )
        XCTAssertFalse(newVsGlob.isValid)
        XCTAssertTrue(newVsGlob.issues.contains { $0.code == "PKT-SCOPE-002" && $0.message.contains("Sources/Export/ZipArchive.swift") })

        // `new:` directory prefix vs another unordered stage's glob underneath it
        let newDirVsGlob = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["new: Sources/Foo"]),
                spec("B", deps: [], scopes: ["Sources/Foo/*.swift"])
            ],
            repoFiles: []
        )
        XCTAssertFalse(newDirVsGlob.isValid)
        XCTAssertTrue(newDirVsGlob.issues.contains { $0.code == "PKT-SCOPE-002" })
    }

    func testFallbackSegmentLevelGlobIntersectionWhenNoRepoSnapshotExists() {
        let overlap1 = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["Sources/Models/*.swift"]),
                spec("B", deps: [], scopes: ["Sources/**/Missions.swift"])
            ],
            repoFiles: nil
        )
        XCTAssertFalse(overlap1.isValid)
        XCTAssertTrue(overlap1.issues.contains { $0.code == "PKT-SCOPE-002" })

        let overlap2 = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["Sources/Foo*.swift"]),
                spec("B", deps: [], scopes: ["Sources/*Bar.swift"])
            ],
            repoFiles: nil
        )
        XCTAssertFalse(overlap2.isValid, "FooBar.swift matches both Foo*.swift and *Bar.swift")

        let disjointPrefix = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["Sources/Foo*.swift"]),
                spec("B", deps: [], scopes: ["Sources/Bar*.swift"])
            ],
            repoFiles: nil
        )
        XCTAssertTrue(disjointPrefix.isValid)

        let disjointCharClass = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["Sources/[a-c]*.swift"]),
                spec("B", deps: [], scopes: ["Sources/[d-f]*.swift"])
            ],
            repoFiles: nil
        )
        XCTAssertTrue(disjointCharClass.isValid)

        let overlappingCharClass = MissionPlanValidator.validateSync(
            specs: [
                spec("A", deps: [], scopes: ["Sources/[a-d]*.swift"]),
                spec("B", deps: [], scopes: ["Sources/[d-f]*.swift"])
            ],
            repoFiles: nil
        )
        XCTAssertFalse(overlappingCharClass.isValid)
    }

    // MARK: Waves Computation

    func testPureWaveComputationForDiamondMultiRootAndCorruptedCycle() {
        let s1 = MissionStage(title: "S1", brief: "b", depStageIDs: [])
        let s2 = MissionStage(title: "S2", brief: "b", depStageIDs: [s1.id])
        let s3 = MissionStage(title: "S3", brief: "b", depStageIDs: [s1.id])
        let s4 = MissionStage(title: "S4", brief: "b", depStageIDs: [s2.id, s3.id])
        let diamond = [s1, s2, s3, s4]
        let map = MissionPlanValidator.waves(for: diamond)
        XCTAssertEqual(map[s1.id], 1)
        XCTAssertEqual(map[s2.id], 2)
        XCTAssertEqual(map[s3.id], 2)
        XCTAssertEqual(map[s4.id], 3)

        // Multi-root asymmetric DAG
        let r1 = MissionStage(title: "R1", brief: "b", depStageIDs: [])
        let r2 = MissionStage(title: "R2", brief: "b", depStageIDs: [])
        let mid = MissionStage(title: "Mid", brief: "b", depStageIDs: [r1.id])
        let join = MissionStage(title: "Join", brief: "b", depStageIDs: [r2.id, mid.id])
        XCTAssertEqual(MissionPlanValidator.waveNumbers(for: [r1, r2, mid, join]), [1, 1, 2, 3])

        // Defensive cycle guard: corrupted data never hangs
        let idA = UUID(), idB = UUID()
        let cycA = MissionStage(id: idA, title: "A", brief: "b", depStageIDs: [idB])
        let cycB = MissionStage(id: idB, title: "B", brief: "b", depStageIDs: [idA])
        let cycWaves = MissionPlanValidator.waveNumbers(for: [cycA, cycB])
        XCTAssertEqual(cycWaves.count, 2)
    }
}
