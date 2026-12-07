import XCTest
@testable import Clawban

final class T3SkillsTests: XCTestCase {
    private var root: URL!

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("claw-skills-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: root)
        super.tearDown()
    }

    private func write(_ rel: String, _ text: String) throws {
        let url = root.appendingPathComponent(rel)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try text.write(to: url, atomically: true, encoding: .utf8)
    }

    private func skill(_ name: String, _ description: String, extra: String = "") -> String {
        "---\nname: \(name)\ndescription: \"\(description)\"\n\(extra)---\n\n# Body\n"
    }

    func testDiscover() throws {
        let cfg = root.appendingPathComponent("cfg").path
        let project = root.appendingPathComponent("proj").path
        let plugins = root.appendingPathComponent("cfg/plugins/cache").path

        try write("cfg/skills/review/SKILL.md", skill("review", "User review"))
        try write("cfg/skills/hidden/SKILL.md", skill("hidden", "Internal", extra: "user-invocable: false\n"))
        try write("cfg/skills/muted/SKILL.md", skill("muted", "Turned off"))
        try write("proj/.claude/skills/review/SKILL.md", skill("review", "Project review"))
        try write("proj/.claude/skills/deploy/SKILL.md", "# Deploy the app\n\nSteps.")
        try write("cfg/plugins/cache/good/.claude-plugin/plugin.json", #"{"name":"goodtools"}"#)
        try write("cfg/plugins/cache/good/skills/lint/SKILL.md", skill("lint", "Lint things"))
        try write("cfg/plugins/cache/bad/skills/nope/SKILL.md", skill("nope", "Disabled plugin"))
        try write("cfg/plugins/installed_plugins.json", """
            {"version":2,"plugins":{
              "good@market":[{"scope":"user","installPath":"\(plugins)/good"}],
              "bad@market":[{"scope":"user","installPath":"\(plugins)/bad"}]}}
            """)
        try write("cfg/settings.json", #"{"enabledPlugins":{"good@market":true,"bad@market":false},"skillOverrides":{"muted":"off"}}"#)
        try write("cfg/commands/standup.md", "---\ndescription: Write my standup\n---\nDo it.")
        try write("proj/.claude/commands/ship.md", "Ship the branch\n")
        try write("proj/.claude/commands/review.md", "Shadowed by the user skill\n")

        let found = T3Skills.discover(configDir: cfg, workspaceRoot: project)
        XCTAssertEqual(found.map(\.name), ["review", "deploy", "goodtools:lint", "standup", "ship"])
        let byName = Dictionary(uniqueKeysWithValues: found.map { ($0.name, $0) })
        XCTAssertEqual(byName["review"]?.description, "User review", "The user skill wins")
        XCTAssertEqual(byName["review"]?.source, .user)
        XCTAssertEqual(byName["deploy"]?.description, "Deploy the app")
        XCTAssertEqual(byName["deploy"]?.source, .project)
        XCTAssertEqual(byName["goodtools:lint"]?.source, .plugin)
        XCTAssertEqual(byName["standup"]?.kind, .command)
        XCTAssertEqual(byName["standup"]?.description, "Write my standup")
        XCTAssertEqual(byName["ship"]?.description, "Ship the branch")

        // Without a project only the user's and plugins' are offered.
        XCTAssertEqual(T3Skills.discover(configDir: cfg, workspaceRoot: nil).map(\.name),
                       ["review", "goodtools:lint", "standup"])
        // Nothing there at all.
        XCTAssertTrue(T3Skills.discover(configDir: root.appendingPathComponent("none").path, workspaceRoot: nil).isEmpty)
    }

    func testFilter() {
        let skills = [T3Skill(name: "review", description: "Review a PR", kind: .skill, source: .user),
                      T3Skill(name: "pr-view", description: "Show", kind: .command, source: .user),
                      T3Skill(name: "ship", description: "Push and open a PR", kind: .command, source: .user)]
        XCTAssertEqual(T3Skills.filter(skills, query: "").map(\.name), ["review", "pr-view", "ship"])
        XCTAssertEqual(T3Skills.filter(skills, query: "pr").map(\.name), ["pr-view", "review", "ship"])
        XCTAssertEqual(T3Skills.filter(skills, query: "REV").map(\.name), ["review"])
    }

    func testSlashToken() throws {
        let start = try XCTUnwrap(T3Skills.slashToken(in: "/rev", cursor: 4))
        XCTAssertEqual(start.range, NSRange(location: 0, length: 4))
        XCTAssertEqual(start.query, "rev")
        XCTAssertEqual(T3Skills.slashToken(in: "/", cursor: 1)?.query, "")
        let mid = try XCTUnwrap(T3Skills.slashToken(in: "please /sh now", cursor: 10))
        XCTAssertEqual(mid.range, NSRange(location: 7, length: 3))
        XCTAssertEqual(mid.query, "sh")
        XCTAssertEqual(T3Skills.slashToken(in: "line\n/x", cursor: 7)?.query, "x")

        XCTAssertNil(T3Skills.slashToken(in: "a/b", cursor: 3), "Not at the start of a word")
        XCTAssertNil(T3Skills.slashToken(in: "/usr/bin", cursor: 8), "A path")
        XCTAssertNil(T3Skills.slashToken(in: "/rev now", cursor: 8), "Cursor past the word")
        XCTAssertNil(T3Skills.slashToken(in: "plain", cursor: 5))
        XCTAssertNil(T3Skills.slashToken(in: "/x", cursor: 0))
        XCTAssertNil(T3Skills.slashToken(in: "/x", cursor: 5))
    }

    func testInsert() {
        let s = T3Skill(name: "review", description: "", kind: .skill, source: .user)
        let a = T3Skills.insert(s, into: "/rev", replacing: NSRange(location: 0, length: 4))
        XCTAssertEqual(a.text, "/review ")
        XCTAssertEqual(a.cursor, 8)
        let b = T3Skills.insert(s, into: "do /r this", replacing: NSRange(location: 3, length: 2))
        XCTAssertEqual(b.text, "do /review this", "No doubled space")
        XCTAssertEqual(b.cursor, 11)
        let c = T3Skills.insert(s, into: "🦞 /r", replacing: NSRange(location: 3, length: 2))
        XCTAssertEqual(c.text, "🦞 /review ")
        XCTAssertEqual(c.cursor, ("🦞 /review " as NSString).length)
    }
}
