import XCTest
@testable import Clawban

/// A canvas drawn to a PNG: the renderer, the tool every role can call, and putting the picture on a PR.
@MainActor
final class CanvasPNGTests: XCTestCase {
    private var dir: URL!

    override func setUp() {
        super.setUp()
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("claw-png-\(UUID())", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    /// Records every gh call and answers from `reply`.
    final class FakeGH: @unchecked Sendable {
        struct Call { var args: [String]; var stdin: String? }
        private let lock = NSLock()
        private var _calls: [Call] = []
        var reply: @Sendable ([String]) -> GHOutput = { _ in GHOutput(status: 0, stdout: "", stderr: "") }
        var calls: [Call] { lock.withLock { _calls } }
        var gh: PRImages.GH {
            { [self] args, stdin in
                lock.withLock { _calls.append(Call(args: args, stdin: stdin.flatMap { String(data: $0, encoding: .utf8) })) }
                return reply(args)
            }
        }
        func ran(_ words: String...) -> [Call] { calls.filter { c in words.allSatisfy { c.args.contains($0) || c.args.joined(separator: " ").contains($0) } } }
    }

    private func png(_ bytes: Int = 40) -> Data { Data(repeating: 7, count: bytes) }

    // MARK: PRImages, pure

    func testParsePRNeedsTheRepoToo() {
        XCTAssertEqual(PRImages.parsePR("https://github.com/o/r/pull/12")?.repo, "o/r")
        XCTAssertEqual(PRImages.parsePR("https://github.com/o/r/pull/12")?.number, 12)
        XCTAssertEqual(PRImages.parsePR("o/r#7")?.number, 7)
        XCTAssertNil(PRImages.parsePR("r#7"), "A bare repo can't be committed to")
        XCTAssertNil(PRImages.parsePR("12"))
        XCTAssertNil(PRImages.parsePR("https://github.com/o/r/tree/main"))
    }

    func testAssetPathIsStablePerPictureAndSafe() {
        let a = PRImages.assetPath(pr: 3, name: "Plan & status: v2!", data: png(10))
        XCTAssertEqual(a, PRImages.assetPath(pr: 3, name: "Plan & status: v2!", data: png(10)), "The same picture has the same name")
        XCTAssertNotEqual(a, PRImages.assetPath(pr: 3, name: "Plan & status: v2!", data: png(11)), "A new picture never overwrites")
        XCTAssertTrue(a.hasPrefix("pr-3/plan-status-v2-") && a.hasSuffix(".png"), a)
        XCTAssertTrue(PRImages.assetPath(pr: 3, name: "../../etc", data: png()).hasPrefix("pr-3/etc-"))
        XCTAssertTrue(PRImages.assetPath(pr: 3, name: "!!!", data: png()).hasPrefix("pr-3/image-"))
    }

    func testMarkdownAndDescriptionAppending() {
        XCTAssertEqual(PRImages.markdown(url: "u", alt: "a [b]", caption: nil), "![a (b)](u)")
        XCTAssertEqual(PRImages.markdown(url: "u", alt: "a", caption: " Before "), "Before\n\n![a](u)")
        let first = PRImages.appending("![a](u)", toBody: "Fixes it.\n")
        XCTAssertTrue(first.hasPrefix("Fixes it.\n\n" + PRImages.descriptionMarker + "\n## Images\n\n![a](u)"))
        let second = PRImages.appending("![b](v)", toBody: first)
        XCTAssertEqual(second.components(separatedBy: "## Images").count, 2, "One heading, however many pictures")
        XCTAssertTrue(second.contains("![a](u)") && second.hasSuffix("![b](v)\n"))
        XCTAssertTrue(PRImages.appending("x", toBody: "").hasPrefix(PRImages.descriptionMarker))
    }

    // MARK: PRImages, posting

    func testPostCreatesTheBranchStoresThePictureAndComments() async throws {
        let fake = FakeGH()
        fake.reply = { args in
            let line = args.joined(separator: " ")
            if line.contains("git/ref/heads") { return GHOutput(status: 1, stdout: "", stderr: "gh: Not Found (HTTP 404)") }
            if line.contains("git/trees") || line.contains("git/commits") { return GHOutput(status: 0, stdout: "abc123\n", stderr: "") }
            return GHOutput(status: 0, stdout: "", stderr: "")
        }
        let posted = try await PRImages.post(png: png(), name: "Plan", alt: "The plan", caption: "Where it stands",
                                             pr: "https://github.com/o/r/pull/9", placement: .comment, gh: fake.gh)
        XCTAssertEqual(posted.pr, "o/r#9")
        XCTAssertTrue(posted.url.hasPrefix("https://github.com/o/r/blob/clawban-assets/pr-9/plan-") && posted.url.hasSuffix(".png?raw=true"), posted.url)

        let orphan = try XCTUnwrap(fake.calls.first { $0.args.joined(separator: " ").contains("git/commits") })
        XCTAssertTrue(try XCTUnwrap(orphan.stdin).contains("\"parents\":[]"), "An orphan: no workflow runs on it")
        XCTAssertTrue(try XCTUnwrap(orphan.stdin).contains("abc123"), "Built on the tree just made")
        XCTAssertFalse(fake.ran("git/refs").isEmpty)
        let put = try XCTUnwrap(fake.calls.first { $0.args.contains("PUT") })
        XCTAssertTrue(put.args.joined(separator: " ").contains("repos/o/r/contents/pr-9/plan-"))
        XCTAssertTrue(try XCTUnwrap(put.stdin).contains("\"branch\":\"clawban-assets\""))
        XCTAssertTrue(try XCTUnwrap(put.stdin).contains(png().base64EncodedString()))
        let comment = try XCTUnwrap(fake.calls.last)
        XCTAssertEqual(Array(comment.args.prefix(3)), ["pr", "comment", "9"])
        XCTAssertEqual(comment.stdin, "Where it stands\n\n![The plan](\(posted.url))")
    }

    func testPostLeavesAnExistingBranchAlone() async throws {
        let fake = FakeGH()
        _ = try await PRImages.post(png: png(), name: "x", alt: "x", caption: nil, pr: "o/r#1", placement: .comment, gh: fake.gh)
        XCTAssertTrue(fake.ran("git/trees").isEmpty && fake.ran("git/commits").isEmpty && fake.ran("git/refs").isEmpty)
    }

    func testPostToTheDescriptionAppendsToItsBody() async throws {
        let fake = FakeGH()
        fake.reply = { args in
            args.first == "pr" && args.contains("view") ? GHOutput(status: 0, stdout: "Fixes the thing.\n", stderr: "")
                : GHOutput(status: 0, stdout: "", stderr: "")
        }
        let posted = try await PRImages.post(png: png(), name: "x", alt: "alt", caption: nil, pr: "o/r#4", placement: .description, gh: fake.gh)
        let edit = try XCTUnwrap(fake.calls.last)
        XCTAssertEqual(Array(edit.args.prefix(3)), ["pr", "edit", "4"])
        XCTAssertEqual(edit.stdin, "Fixes the thing.\n\n\(PRImages.descriptionMarker)\n## Images\n\n![alt](\(posted.url))\n")
    }

    func testPostFailuresSayWhatFailed() async {
        let fake = FakeGH()
        fake.reply = { args in
            args.contains("PUT") ? GHOutput(status: 1, stdout: "", stderr: "gh: Resource not accessible (HTTP 403)\nmore") : GHOutput(status: 0, stdout: "", stderr: "")
        }
        do {
            _ = try await PRImages.post(png: png(), name: "x", alt: "x", caption: nil, pr: "o/r#1", placement: .comment, gh: fake.gh)
            XCTFail("Should have thrown")
        } catch {
            XCTAssertTrue(error.localizedDescription.contains("storing the picture") && error.localizedDescription.contains("403"), "\(error)")
            XCTAssertTrue(fake.ran("comment").isEmpty, "No comment pointing at a picture that isn't there")
        }
        do {
            _ = try await PRImages.post(png: png(), name: "x", alt: "x", caption: nil, pr: "nope", placement: .comment, gh: fake.gh)
            XCTFail("Should have thrown")
        } catch { XCTAssertTrue(error.localizedDescription.contains("`pr` must be")) }
        do {
            _ = try await PRImages.post(png: png(PRImages.sizeLimit + 1), name: "x", alt: "x", caption: nil, pr: "o/r#1", placement: .comment, gh: fake.gh)
            XCTFail("Should have thrown")
        } catch { XCTAssertTrue(error.localizedDescription.contains("smaller")) }
    }

    func testAPictureStoredBeforeIsNotAnError() async throws {
        let fake = FakeGH()
        fake.reply = { args in
            args.contains("PUT") ? GHOutput(status: 1, stdout: "", stderr: "gh: Invalid request.\n\n\"sha\" wasn't supplied. (HTTP 422)") : GHOutput(status: 0, stdout: "", stderr: "")
        }
        _ = try await PRImages.post(png: png(), name: "x", alt: "x", caption: nil, pr: "o/r#1", placement: .comment, gh: fake.gh)
        XCTAssertFalse(fake.ran("comment").isEmpty)
    }

    // MARK: The tool

    private func setup(render: Bool = true) throws -> (ToolRouter, AppStore, Board, MateCanvas) {
        let store = AppStore(fileURL: dir.appendingPathComponent("store.json"))
        let board = store.addBoard(Board(name: "Plans", columns: Board.personalColumns()))
        let canvas = try store.publishCanvas(boardID: board.id, id: nil, title: "Plan", html: "<h1 id=a>Plan</h1><p class=k>Two</p>", queries: nil)
        let r = ToolRouter(store: store, linear: nil, agents: nil)
        r.opener = { _ in true }
        if render {
            r.renderCanvas = { _, _, _, _, options, _ in
                CanvasRenderer.Output(png: Data([0x89, 0x50, 0x4E, 0x47]), width: options.width, height: 300,
                                      pixelWidth: options.width * options.scale, pixelHeight: 300 * options.scale, truncated: false)
            }
        }
        return (r, store, board, canvas)
    }

    func testToolWritesThePictureWhereAskedAndSaysSo() async throws {
        let (r, _, board, canvas) = try setup()
        let target = dir.appendingPathComponent("docs/img/plan.png")
        let out = await r.call(name: "clawban_canvas_png", arguments: [
            "board": board.name, "id": canvas.id, "path": target.path, "selector": "#a", "width": 800, "scale": 1])
        XCTAssertFalse(out.isError, out.text)
        XCTAssertEqual(try Data(contentsOf: target), Data([0x89, 0x50, 0x4E, 0x47]))
        let data = try XCTUnwrap(out.data as? [String: Any])
        XCTAssertEqual(data["path"] as? String, target.standardizedFileURL.path)
        XCTAssertEqual(data["pixel_width"] as? Int, 800)
        XCTAssertTrue(out.text.contains(target.standardizedFileURL.path))
        XCTAssertTrue(out.text.contains("As a file") || out.text.contains("commit it"), "Tells the agent how to attach it: \(out.text)")
    }

    func testToolPicksAFileWhenNoPathIsGiven() async throws {
        let (r, _, board, _) = try setup()
        let out = await r.call(name: "clawban_canvas_png", arguments: ["board": board.name])
        XCTAssertFalse(out.isError, out.text)
        let path = try XCTUnwrap((out.data as? [String: Any])?["path"] as? String)
        XCTAssertTrue(path.hasPrefix(dir.path) && path.contains("/renders/") && path.hasSuffix(".png"), path)
        XCTAssertTrue(FileManager.default.fileExists(atPath: path))
    }

    func testToolRefusesBadArguments() async throws {
        let (r, _, board, _) = try setup()
        for (key, value, fragment) in [("path", "relative.png" as Any, "absolute"), ("path", "/tmp/x.jpg", ".png"),
                                       ("width", 100, "320"), ("scale", 9, "1, 2 or 3"),
                                       ("pr", "just words", "`pr` must be"), ("placement", "pin", "comment")] {
            let out = await r.call(name: "clawban_canvas_png", arguments: ["board": board.name, key: value])
            XCTAssertTrue(out.isError && out.text.contains(fragment), "\(key): \(out.text)")
        }
        let none = await r.call(name: "clawban_canvas_png", arguments: ["board": board.name, "id": "nope"])
        XCTAssertTrue(none.isError && none.text.contains("clawban_canvas_list"))
    }

    func testToolReportsARenderFailureAsAnError() async throws {
        let (r, _, board, _) = try setup()
        r.renderCanvas = { _, _, _, _, _, _ in throw CanvasRenderer.Failure.noMatch("#nope") }
        let out = await r.call(name: "clawban_canvas_png", arguments: ["board": board.name, "selector": "#nope"])
        XCTAssertTrue(out.isError && out.text.contains("#nope"), out.text)
    }

    func testToolPutsThePictureOnAPR() async throws {
        let (r, _, board, _) = try setup()
        let fake = FakeGH()
        r.prImageGH = fake.gh
        let path = dir.appendingPathComponent("a.png").path
        let out = await r.call(name: "clawban_canvas_png", arguments: [
            "board": board.name, "pr": "o/r#5", "caption": "Status", "path": path, "theme": "light"])
        XCTAssertFalse(out.isError, out.text)
        XCTAssertTrue(out.text.contains("o/r#5") && out.text.contains("![Plan]("), out.text)
        let posted = try XCTUnwrap((out.data as? [String: Any])?["posted"] as? [String: Any])
        XCTAssertEqual(posted["placement"] as? String, "comment")
        XCTAssertFalse(fake.ran("comment").isEmpty)
        XCTAssertTrue(FileManager.default.fileExists(atPath: path))
    }

    func testAFailedUploadKeepsThePictureAndSaysItWasNotPosted() async throws {
        let (r, _, board, _) = try setup()
        let fake = FakeGH()
        fake.reply = { _ in GHOutput(status: 1, stdout: "", stderr: "gh: To get started with GitHub CLI, please run: gh auth login") }
        r.prImageGH = fake.gh
        let out = await r.call(name: "clawban_canvas_png", arguments: ["board": board.name, "pr": "o/r#5"])
        XCTAssertFalse(out.isError, "The picture was made: \(out.text)")
        XCTAssertTrue(out.text.contains("NOT put on o/r#5"), out.text)
        let path = try XCTUnwrap((out.data as? [String: Any])?["path"] as? String)
        XCTAssertTrue(FileManager.default.fileExists(atPath: path))
        XCTAssertNotNil((out.data as? [String: Any])?["post_error"])
    }

    // MARK: Who can call it

    func testEveryRoleCanDrawACanvasButOnlyItsOwnBoards() async throws {
        let (r, store, board, canvas) = try setup()
        let other = store.addBoard(Board(name: "Other", columns: Board.personalColumns()))
        let card = try XCTUnwrap(store.addCard(title: "C", boardID: board.id, columnID: board.columns[0].id, notes: ""))
        r.auditLog = RexAuditLog(logURL: dir.appendingPathComponent("audit.log"))
        for role: MCPCallerRole in [.mate, .minion, .card] {
            let caller = AuthenticatedCaller(role: role, boardID: board.id, cardID: role == .card ? card.id : nil,
                                             agentID: "cb_\(role.rawValue)", blockID: nil)
            let ctx = ToolContext(authenticatedCaller: caller)
            let ok = await r.call(name: "clawban_canvas_png", arguments: ["id": canvas.id, "path": dir.appendingPathComponent("\(role.rawValue).png").path], context: ctx)
            XCTAssertFalse(ok.isError, "\(role): \(ok.text)")
            let cross = await r.call(name: "clawban_canvas_png", arguments: ["board": other.name], context: ctx)
            XCTAssertTrue(cross.isError && cross.text.contains("Access denied"), "\(role): \(cross.text)")
        }
        // A card agent can find the canvas id, but can't change or read the page's source.
        let cardCtx = ToolContext(authenticatedCaller: AuthenticatedCaller(role: .card, boardID: board.id, cardID: card.id, agentID: "cb_c", blockID: nil))
        let list = await r.call(name: "clawban_canvas_list", arguments: [:], context: cardCtx)
        XCTAssertFalse(list.isError, list.text)
        for denied in ["clawban_canvas_publish", "clawban_canvas_delete", "clawban_canvas_get"] {
            let out = await r.call(name: denied, arguments: ["html": "x"], context: cardCtx)
            XCTAssertTrue(out.isError && out.text.contains("not allowed"), "\(denied): \(out.text)")
        }
    }

    func testToolIsInTheSchemaAndAllowlists() throws {
        let tool = try XCTUnwrap(ToolRouter.tools.first { $0["name"] as? String == "clawban_canvas_png" })
        let props = try XCTUnwrap((tool["inputSchema"] as? [String: Any])?["properties"] as? [String: Any])
        for key in ["board", "id", "selector", "width", "scale", "theme", "path", "pr", "placement", "caption", "alt"] {
            XCTAssertNotNil(props[key], key)
        }
        for set in [ToolRouter.mateAllowedTools, ToolRouter.minionAllowedTools, ToolRouter.cardAllowedTools] {
            XCTAssertTrue(set.contains("clawban_canvas_png"))
        }
        XCTAssertTrue(MateSession.prompt(for: Board(name: "B", columns: [])).contains("clawban_canvas_png"))
    }

    func testEveryRoleHearsAboutItInUpdates() {
        var board = Board(name: "B", columns: Board.personalColumns())
        board.mate = MateLink(threadID: "m")
        XCTAssertGreaterThanOrEqual(MateUpdates.currentVersion, 19)
        for role: MateSession.Role in [.mate, .mateWithMinion, .minion] {
            let msg = MateUpdates.message(since: 18, board: board, role: role) ?? ""
            XCTAssertTrue(msg.contains("clawban_canvas_png") && msg.contains("clawban-assets"), "\(role)")
        }
        XCTAssertNil(MateUpdates.message(since: MateUpdates.currentVersion, board: board, role: .mate))
    }

    // MARK: The renderer, for real

    private func render(_ html: String, _ options: CanvasRenderer.Options = .init(), board: String = "{}",
                        queries: [String: CanvasQuery]? = nil, grafana: GrafanaClient = GrafanaClient()) async throws -> CanvasRenderer.Output {
        try await CanvasRenderer.render(html: html, boardJSON: board, queries: queries, palette: .classic, options: options, grafana: grafana)
    }

    private func size(of png: Data) throws -> (Int, Int) {
        let rep = try XCTUnwrap(NSBitmapImageRep(data: png))
        return (rep.pixelsWide, rep.pixelsHigh)
    }

    func testRendersTheWholePageAtTheAskedWidthAndScale() async throws {
        let out = try await render("<div style=\"height:500px\">tall</div>", .init(width: 600, scale: 2))
        XCTAssertEqual(out.pixelWidth, 1200)
        XCTAssertEqual(out.width, 600)
        XCTAssertGreaterThanOrEqual(out.height, 500)
        let (w, h) = try size(of: out.png)
        XCTAssertEqual(w, 1200)
        XCTAssertEqual(h, out.pixelHeight)
        XCTAssertEqual(Array(out.png.prefix(4)), [0x89, 0x50, 0x4E, 0x47], "A PNG")
        XCTAssertFalse(out.truncated)
        let small = try await render("<div style=\"height:500px\">tall</div>", .init(width: 600, scale: 1))
        XCTAssertEqual(small.pixelWidth, 600)
    }

    func testAShortPageHasNoBlankSpaceUnderIt() async throws {
        let out = try await render("<p>short</p>", .init(width: 600, scale: 1))
        XCTAssertLessThan(out.height, 200, "Cut to the content, not the 800 pixel view it was laid out in")
        XCTAssertGreaterThan(out.height, 20)
    }

    func testRendersOnlyTheSelectedPart() async throws {
        let html = "<div style=\"height:900px\">top</div><div id=part style=\"width:300px;height:120px;background:#c33\">part</div>"
        let out = try await render(html, .init(width: 800, scale: 1, selector: "#part"))
        XCTAssertEqual(out.width, 300)
        XCTAssertEqual(out.height, 120)
        let (w, h) = try size(of: out.png)
        XCTAssertEqual(w, 300)
        XCTAssertEqual(h, 120)
    }

    func testASelectorThatMatchesNothingIsAnError() async {
        do {
            _ = try await render("<p>x</p>", .init(selector: "#missing"))
            XCTFail("Should have thrown")
        } catch {
            XCTAssertTrue(error.localizedDescription.contains("#missing"), "\(error)")
        }
        do {
            _ = try await render("<p>x</p>", .init(selector: "[[bad"))
            XCTFail("Should have thrown")
        } catch { XCTAssertTrue(error.localizedDescription.contains("[[bad")) }
    }

    func testTheBoardIsThereWhenThePageDraws() async throws {
        // The page draws a tall box only once it has the live board, so a picture taken too early would be short.
        let html = "<div id=x></div><script>clawban.onBoard(function(b){document.getElementById('x').style.height=(b.counts.cards*100)+'px'})</script>"
        let out = try await render(html, .init(width: 400, scale: 1), board: #"{"counts":{"cards":4}}"#)
        XCTAssertGreaterThanOrEqual(out.height, 400)
    }

    func testWaitsForQueriesAndCapsTheHeight() async throws {
        var client = GrafanaClient(baseURL: URL(string: "https://g.example.com"), token: "t")
        client.transport = { req in
            if req.url?.path == "/api/datasources" {
                return (Data(#"[{"uid":"p1","name":"mimir","type":"prometheus"}]"#.utf8), 200)
            }
            try? await Task.sleep(nanoseconds: 700_000_000)
            return (Data(#"{"results":{"A":{"frames":[]}}}"#.utf8), 200)
        }
        let html = "<div id=x style=\"height:50px\"></div><script>clawban.query('cpu').then(function(){document.getElementById('x').style.height='3000px'},function(){document.getElementById('x').style.height='3000px'})</script>"
        let q = ["cpu": CanvasQuery(datasource: "mimir", expr: "up", sql: nil, legend: nil)]
        let out = try await render(html, .init(width: 400, scale: 1, maxHeight: 1000), queries: q, grafana: client)
        XCTAssertEqual(out.height, 1000, "Waited for the answer, then cut at the cap")
        XCTAssertTrue(out.truncated)
    }

    func testLightThemeIsLight() {
        XCTAssertFalse(CanvasRenderer.palette(named: "light", app: .classic).isDark)
        XCTAssertTrue(CanvasRenderer.palette(named: "dark", app: .classic).isDark)
        XCTAssertEqual(CanvasRenderer.palette(named: nil, app: .classic), .classic)
        XCTAssertEqual(CanvasRenderer.palette(named: "app", app: .classic), .classic)
    }
}
