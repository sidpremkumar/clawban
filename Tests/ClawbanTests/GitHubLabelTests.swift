import XCTest
@testable import Clawban

/// The board settings' GitHub label picker: reading `gh label list`, selection rules, and the per-repo cache.
/// Nothing here runs gh: the loader gets a fake runner.
@MainActor
final class GitHubLabelTests: XCTestCase {
    private let json = """
    [{"name":"enhancement","color":"a2eeef","description":"New feature or request"},
     {"name":"Bug","color":"d73a4a","description":"Something isn't working"},
     {"name":"ai-generated","color":"000000","description":""},
     {"name":"","color":"ffffff"},
     {"color":"ffffff"}]
    """

    func testParseSortsByNameAndSkipsNamelessEntries() throws {
        let labels = try XCTUnwrap(GitHubLabelLogic.parse(ghJSON: Data(json.utf8)))
        XCTAssertEqual(labels.map(\.name), ["ai-generated", "Bug", "enhancement"])
        XCTAssertEqual(labels[1], GitHubLabel(name: "Bug", colorHex: "d73a4a", description: "Something isn't working"))
        XCTAssertEqual(GitHubLabelLogic.parse(ghJSON: Data("[]".utf8)), [])
        XCTAssertNil(GitHubLabelLogic.parse(ghJSON: Data("not json".utf8)))
        XCTAssertNil(GitHubLabelLogic.parse(ghJSON: Data(#"{"name":"x"}"#.utf8)))
    }

    func testResultFromGHOutput() {
        XCTAssertEqual(GitHubLabelLogic.result(status: 0, output: #"[{"name":"a","color":"ffffff","description":""}]"#),
                       .loaded([GitHubLabel(name: "a", colorHex: "ffffff", description: "")]))
        XCTAssertEqual(GitHubLabelLogic.result(status: 0, output: "oops"), .failed("gh returned something unexpected."))
        XCTAssertEqual(GitHubLabelLogic.result(status: 1, output: "no git remotes found\nmore"), .failed("no git remotes found"))
        XCTAssertEqual(GitHubLabelLogic.result(status: 4, output: "  "), .failed("gh exited with status 4."))
    }

    func testFilterMissingAndToggle() throws {
        let labels = try XCTUnwrap(GitHubLabelLogic.parse(ghJSON: Data(json.utf8)))
        XCTAssertEqual(GitHubLabelLogic.filter(labels, query: "BUG").map(\.name), ["Bug"])
        XCTAssertEqual(GitHubLabelLogic.filter(labels, query: "feature").map(\.name), ["enhancement"], "matches descriptions")
        XCTAssertEqual(GitHubLabelLogic.filter(labels, query: " ").count, 3)

        XCTAssertEqual(GitHubLabelLogic.missing(["bug", "security-audit", "AI-generated"], in: labels), ["security-audit"])

        XCTAssertEqual(GitHubLabelLogic.toggled("Bug", in: ["ai-generated"]), ["ai-generated", "Bug"])
        XCTAssertEqual(GitHubLabelLogic.toggled("Bug", in: ["bug", "ai-generated"]), ["ai-generated"], "case-insensitive removal")
        XCTAssertEqual(GitHubLabelLogic.toggled("help wanted", in: []), ["help wanted"])
    }

    func testOtherReposAndTextColor() {
        XCTAssertEqual(GitHubLabelLogic.otherRepos(board: "/r/app", cards: [nil, "/r/app", "/r/app/", "/r/api", "/r/api"]),
                       ["/r/api"])
        XCTAssertEqual(GitHubLabelLogic.otherRepos(board: nil, cards: ["/r/api"]), ["/r/api"])
        XCTAssertTrue(GitHubLabelLogic.usesDarkText("a2eeef"))
        XCTAssertTrue(GitHubLabelLogic.usesDarkText("#ffffff"))
        XCTAssertFalse(GitHubLabelLogic.usesDarkText("d73a4a"))
        XCTAssertFalse(GitHubLabelLogic.usesDarkText("000000"))
        XCTAssertFalse(GitHubLabelLogic.usesDarkText("nope"))
    }

    func testLoaderRunsGHInTheRepoFolderOnceAndRetriesOnForce() async {
        let root = FileManager.default.temporaryDirectory.path
        let calls = Calls()
        let loader = GitHubLabelLoader()
        let runner: GitHubLabelLoader.Runner = { args, cwd in
            await calls.add(args, cwd)
            return (1, "HTTP 502")
        }
        await loader.load(root: root, runner: runner)
        XCTAssertEqual(loader.state(for: root), .failed("HTTP 502"))

        let ok: GitHubLabelLoader.Runner = { args, cwd in
            await calls.add(args, cwd)
            return (0, #"[{"name":"bug","color":"d73a4a","description":""}]"#)
        }
        await loader.load(root: root, force: true, runner: ok)
        XCTAssertEqual(loader.state(for: root), .loaded([GitHubLabel(name: "bug", colorHex: "d73a4a", description: "")]))

        // Cached: no third call.
        await loader.load(root: root, runner: ok)
        let made = await calls.all
        XCTAssertEqual(made.count, 2)
        XCTAssertEqual(made.first?.args, ["label", "list", "--json", "name,color,description", "--limit", "500"])
        XCTAssertEqual(made.first?.cwd, root)
    }

    func testLoaderFailsWithoutRunningGHWhenTheFolderIsGone() async {
        let calls = Calls()
        let loader = GitHubLabelLoader()
        await loader.load(root: "/nonexistent/clawban-repo") { args, cwd in
            await calls.add(args, cwd)
            return (0, "[]")
        }
        guard case .failed(let message)? = loader.state(for: "/nonexistent/clawban-repo") else { return XCTFail() }
        XCTAssertTrue(message.contains("doesn't exist"))
        let made = await calls.all
        XCTAssertTrue(made.isEmpty)
    }
}

private actor Calls {
    var all: [(args: [String], cwd: String)] = []
    func add(_ args: [String], _ cwd: String) { all.append((args, cwd)) }
}
