import Foundation
import WebKit
import XCTest

final class BetaReleaseNotesTests: XCTestCase {
    private static var repoRoot: URL {
        URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
    }

    private static var scriptPath: String {
        repoRoot.appendingPathComponent("scripts/beta-notes.py").path
    }

    func testPartitionsCommitsPerBetaStopsAtStableAndSurvivesPromoteRewrite() throws {
        let dir = try makeTempDir()
        defer { try? FileManager.default.removeItem(at: dir) }

        let repo = dir.appendingPathComponent("repo")
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        try initGitRepo(at: repo)

        let preStable = try commit("Pre-stable change", file: "a.txt", in: repo)
        let stableSha = try commit("Stable release commit", file: "b.txt", in: repo)
        _ = try commit("Beta 12 change A", file: "c.txt", in: repo)
        let beta12Sha = try commit("Beta 12 change B", file: "d.txt", in: repo)
        let beta13Sha = try commit("Beta 13 <xml> & ]]> fix", file: "e.txt", in: repo)
        _ = try commit("Beta 14 latest change", file: "f.txt", in: repo)

        // Serve a legacy appcast.xml over loopback HTTP so beta 13 (which has no build marker in its body)
        // resolves its sparkle:version via the real HTTP asset fallback.
        let appcastXML = """
        <?xml version="1.0" encoding="utf-8"?>
        <rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
          <channel><item><sparkle:version>202612200200</sparkle:version></item></channel>
        </rss>
        """
        let (server, port) = try startSingleFileHTTPServer(body: appcastXML, in: dir)
        defer { server.terminate() }

        let releases: [[String: Any]] = [
            ["tag_name": "beta-feed", "draft": false, "prerelease": true, "body": "Rolling feed"],
            ["tag_name": "v0.1.14", "draft": true, "prerelease": true, "body": "Built from `\(beta13Sha)`."],
            [
                "tag_name": "v0.1.13",
                "draft": false,
                "prerelease": true,
                "body": "- Old notes\n\nBuilt from `\(beta13Sha)`.",
                "assets": [
                    ["name": "appcast.xml", "browser_download_url": "http://127.0.0.1:\(port)/appcast.xml"],
                ],
            ],
            [
                "tag_name": "v0.1.12",
                "draft": false,
                "prerelease": true,
                "body": "- Beta 12\n\nBuilt from `\(beta12Sha)` (build `202612200100`).",
                "assets": [],
            ],
            [
                "tag_name": "v0.1.10",
                "draft": false,
                "prerelease": false,
                "body": "- Stable\n\nBuilt from `\(stableSha)`.\nPromoted at `\(stableSha)`.",
                "assets": [],
            ],
            [
                "tag_name": "v0.1.9",
                "draft": false,
                "prerelease": true,
                "body": "- Older\n\nBuilt from `\(preStable)` (build `202612190000`).",
                "assets": [],
            ],
        ]

        let releasesFile = dir.appendingPathComponent("releases.json")
        try JSONSerialization.data(withJSONObject: releases).write(to: releasesFile)

        let htmlOut = dir.appendingPathComponent("notes.html")
        let notesOut = dir.appendingPathComponent("notes.md")
        try runBetaNotes([
            "--repo-dir", repo.path,
            "--version", "0.1.14",
            "--build", "202612200300",
            "--releases-json", releasesFile.path,
            "--html-out", htmlOut.path,
            "--notes-out", notesOut.path,
        ])

        let notesMD = try String(contentsOf: notesOut, encoding: .utf8)
        XCTAssertEqual(notesMD, "- Beta 14 latest change\n")

        let notesHTML = try String(contentsOf: htmlOut, encoding: .utf8)
        XCTAssertTrue(notesHTML.contains(#"<section class="release" data-sparkle-version="202612200300">"#))
        XCTAssertTrue(notesHTML.contains(#"<section class="release" data-sparkle-version="202612200200">"#))
        XCTAssertTrue(notesHTML.contains(#"<section class="release" data-sparkle-version="202612200100">"#))
        XCTAssertTrue(notesHTML.contains("<li>Beta 14 latest change</li>"))
        XCTAssertTrue(notesHTML.contains("<li>Beta 13 &lt;xml&gt; &amp; ]]&gt; fix</li>"))
        XCTAssertTrue(notesHTML.contains("<li>Beta 12 change B</li>"))
        XCTAssertTrue(notesHTML.contains("<li>Beta 12 change A</li>"))
        XCTAssertFalse(notesHTML.contains("Stable release commit"))
        XCTAssertFalse(notesHTML.contains("Pre-stable change"))

        // Embedded in appcast.xml must be valid XML and cleanly rewritable by promote-release.sh's perl step.
        let fullAppcast = dir.appendingPathComponent("appcast.xml")
        let xml = """
        <?xml version="1.0" encoding="utf-8"?>
        <rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
          <channel>
            <title>Clawban</title>
            <item>
              <title>Clawban 0.1.14</title>
              <sparkle:version>202612200300</sparkle:version>
              <description><![CDATA[\(notesHTML)]]></description>
              <enclosure url="https://example.com/Clawban-0.1.14.zip" type="application/octet-stream" sparkle:edSignature="abc" length="1" />
            </item>
          </channel>
        </rss>
        """
        try xml.write(to: fullAppcast, atomically: true, encoding: .utf8)
        try runProcess("/usr/bin/xmllint", args: ["--noout", fullAppcast.path])

        try runProcess(
            "/usr/bin/perl",
            args: [
                "-0pi", "-e",
                #"s{<description><!\[CDATA\[.*?\]\]></description>}{<description><![CDATA[<ul>\n$ENV{NOTES_HTML}\n</ul>]]></description>}s"#,
                fullAppcast.path,
            ],
            env: ["NOTES_HTML": "<li>Promoted release</li>"]
        )
        try runProcess("/usr/bin/xmllint", args: ["--noout", fullAppcast.path])
        let promotedXML = try String(contentsOf: fullAppcast, encoding: .utf8)
        XCTAssertTrue(promotedXML.contains("<li>Promoted release</li>"))
        XCTAssertFalse(promotedXML.contains("data-sparkle-version"))
    }

    @MainActor
    func testSparkleWebViewHidesInstalledAndOlderBetaSections() async throws {
        let dir = try makeTempDir()
        defer { try? FileManager.default.removeItem(at: dir) }

        let repo = dir.appendingPathComponent("repo")
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        try initGitRepo(at: repo)

        let stableSha = try commit("Stable", file: "s.txt", in: repo)
        let beta12Sha = try commit("Beta 12 change", file: "b12.txt", in: repo)
        let beta13Sha = try commit("Beta 13 change", file: "b13.txt", in: repo)
        _ = try commit("Beta 14 change", file: "b14.txt", in: repo)

        let releases: [[String: Any]] = [
            ["tag_name": "v0.1.13", "draft": false, "prerelease": true, "body": "Built from `\(beta13Sha)` (build `202612200200`)."],
            ["tag_name": "v0.1.12", "draft": false, "prerelease": true, "body": "Built from `\(beta12Sha)` (build `202612200100`)."],
            ["tag_name": "v0.1.10", "draft": false, "prerelease": false, "body": "Built from `\(stableSha)`."],
        ]
        let releasesFile = dir.appendingPathComponent("releases.json")
        try JSONSerialization.data(withJSONObject: releases).write(to: releasesFile)

        let htmlOut = dir.appendingPathComponent("notes.html")
        let notesOut = dir.appendingPathComponent("notes.md")
        try runBetaNotes([
            "--repo-dir", repo.path,
            "--version", "0.1.14",
            "--build", "202612200300",
            "--releases-json", releasesFile.path,
            "--html-out", htmlOut.path,
            "--notes-out", notesOut.path,
        ])
        let html = try String(contentsOf: htmlOut, encoding: .utf8)

        // On previous beta (0.1.13): sees only 0.1.14.
        let fromBeta13 = try await visibleSectionVersions(in: html, installedVersion: "202612200200")
        XCTAssertEqual(fromBeta13, ["0.1.14"])

        // Skipped beta 0.1.13 (on 0.1.12): sees 0.1.14 and 0.1.13, not 0.1.12.
        let fromBeta12 = try await visibleSectionVersions(in: html, installedVersion: "202612200100")
        XCTAssertEqual(fromBeta12, ["0.1.14", "0.1.13"])

        // On last stable release (0.1.10): sees every beta since stable.
        let fromStable = try await visibleSectionVersions(in: html, installedVersion: "202612190000")
        XCTAssertEqual(fromStable, ["0.1.14", "0.1.13", "0.1.12"])
    }

    func testRebuiltBetaKeepsVersionMarkerAndDryRunAndOverrideWork() throws {
        let dir = try makeTempDir()
        defer { try? FileManager.default.removeItem(at: dir) }

        let repo = dir.appendingPathComponent("repo")
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        try initGitRepo(at: repo)

        let stableSha = try commit("Stable", file: "s.txt", in: repo)
        let sameSha = try commit("Feature X", file: "x.txt", in: repo)

        let releases: [[String: Any]] = [
            ["tag_name": "v0.1.12", "draft": false, "prerelease": true, "body": "Built from `\(sameSha)` (build `202612200200`)."],
            ["tag_name": "v0.1.11", "draft": false, "prerelease": true, "body": "Built from `\(sameSha)` (build `202612200100`)."],
            ["tag_name": "v0.1.10", "draft": false, "prerelease": false, "body": "Built from `\(stableSha)`."],
        ]
        let releasesFile = dir.appendingPathComponent("releases.json")
        try JSONSerialization.data(withJSONObject: releases).write(to: releasesFile)

        let htmlOut = dir.appendingPathComponent("notes.html")
        let notesOut = dir.appendingPathComponent("notes.md")
        try runBetaNotes([
            "--repo-dir", repo.path,
            "--version", "0.1.13",
            "--build", "202612200300",
            "--releases-json", releasesFile.path,
            "--html-out", htmlOut.path,
            "--notes-out", notesOut.path,
        ])
        let rebuildHTML = try String(contentsOf: htmlOut, encoding: .utf8)
        XCTAssertTrue(rebuildHTML.contains(#"data-sparkle-version="202612200200""#))
        XCTAssertTrue(rebuildHTML.contains(#"data-sparkle-version="202612200100""#))
        XCTAssertTrue(rebuildHTML.contains("Rebuilt from"))

        // Override notes replaces only the current beta's notes while keeping prior sections.
        try runBetaNotes([
            "--repo-dir", repo.path,
            "--version", "0.1.13",
            "--build", "202612200300",
            "--releases-json", releasesFile.path,
            "--override-notes", "- Custom note A\n- Custom note B",
            "--html-out", htmlOut.path,
            "--notes-out", notesOut.path,
        ])
        XCTAssertEqual(try String(contentsOf: notesOut, encoding: .utf8), "- Custom note A\n- Custom note B\n")
        let overrideHTML = try String(contentsOf: htmlOut, encoding: .utf8)
        XCTAssertTrue(overrideHTML.contains("<li>Custom note A</li>"))
        XCTAssertTrue(overrideHTML.contains("<li>Custom note B</li>"))
        XCTAssertTrue(overrideHTML.contains("<li>Feature X</li>"))

        // Dry run works with no releases JSON and produces valid single-section output.
        try runBetaNotes([
            "--repo-dir", repo.path,
            "--version", "0.1.13",
            "--build", "202612200300",
            "--dry-run",
            "--html-out", htmlOut.path,
            "--notes-out", notesOut.path,
        ])
        XCTAssertEqual(try String(contentsOf: notesOut, encoding: .utf8), "- Feature X\n")
        let dryHTML = try String(contentsOf: htmlOut, encoding: .utf8)
        XCTAssertTrue(dryHTML.contains(#"data-sparkle-version="202612200300""#))
        XCTAssertTrue(dryHTML.contains("<li>Feature X</li>"))
    }

    // MARK: - Helpers

    @MainActor
    private func visibleSectionVersions(in html: String, installedVersion: String) async throws -> [String] {
        // Mirrors Sparkle's SUWKWebView.m makeUserScriptForExposingCurrentRelease verbatim.
        let scriptSource = """
        document.querySelectorAll('[data-sparkle-version="\(installedVersion)"]')
        .forEach(installedVersionElement =>
        installedVersionElement.classList.add('sparkle-installed-version')
        );
        """
        let userContent = WKUserContentController()
        userContent.addUserScript(WKUserScript(source: scriptSource, injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        let config = WKWebViewConfiguration()
        config.userContentController = userContent
        let webView = WKWebView(frame: NSRect(x: 0, y: 0, width: 480, height: 320), configuration: config)

        let navDelegate = NavigationWaiter()
        webView.navigationDelegate = navDelegate
        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            navDelegate.continuation = cont
            webView.loadHTMLString(html, baseURL: nil)
        }

        let js = """
        Array.from(document.querySelectorAll('section.release'))
          .filter(el => getComputedStyle(el).display !== 'none')
          .map(el => el.querySelector('h4').textContent.trim())
        """
        let raw = try await webView.evaluateJavaScript(js)
        return try XCTUnwrap(raw as? [String])
    }

    private final class NavigationWaiter: NSObject, WKNavigationDelegate {
        var continuation: CheckedContinuation<Void, Error>?
        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            continuation?.resume()
            continuation = nil
        }
        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            continuation?.resume(throwing: error)
            continuation = nil
        }
    }

    private func makeTempDir() throws -> URL {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-beta-notes-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func initGitRepo(at dir: URL) throws {
        try runProcess("/usr/bin/git", args: ["-C", dir.path, "init", "-q"])
        try runProcess("/usr/bin/git", args: ["-C", dir.path, "config", "user.email", "test@clawban.local"])
        try runProcess("/usr/bin/git", args: ["-C", dir.path, "config", "user.name", "Clawban Test"])
    }

    @discardableResult
    private func commit(_ message: String, file: String, in repo: URL) throws -> String {
        try message.write(to: repo.appendingPathComponent(file), atomically: true, encoding: .utf8)
        try runProcess("/usr/bin/git", args: ["-C", repo.path, "add", file])
        try runProcess("/usr/bin/git", args: ["-C", repo.path, "commit", "-q", "-m", message])
        return try runProcess("/usr/bin/git", args: ["-C", repo.path, "rev-parse", "--short", "HEAD"])
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func runBetaNotes(_ args: [String]) throws {
        try runProcess("/usr/bin/python3", args: ["-I", Self.scriptPath] + args)
    }

    @discardableResult
    private func runProcess(_ executable: String, args: [String], env: [String: String] = [:]) throws -> String {
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: executable)
        proc.arguments = args
        if !env.isEmpty {
            var merged = ProcessInfo.processInfo.environment
            for (k, v) in env { merged[k] = v }
            proc.environment = merged
        }
        let out = Pipe()
        let err = Pipe()
        proc.standardOutput = out
        proc.standardError = err
        try proc.run()
        proc.waitUntilExit()
        let stdout = String(data: out.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        let stderr = String(data: err.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        if proc.terminationStatus != 0 {
            throw NSError(
                domain: "BetaReleaseNotesTests",
                code: Int(proc.terminationStatus),
                userInfo: [NSLocalizedDescriptionKey: "\(executable) \(args.joined(separator: " ")) failed (\(proc.terminationStatus)): \(stderr)"]
            )
        }
        return stdout
    }

    private func startSingleFileHTTPServer(body: String, in dir: URL) throws -> (Process, Int) {
        let serveDir = dir.appendingPathComponent("http")
        try FileManager.default.createDirectory(at: serveDir, withIntermediateDirectories: true)
        try body.write(to: serveDir.appendingPathComponent("appcast.xml"), atomically: true, encoding: .utf8)
        let portFile = dir.appendingPathComponent("port.txt")

        let serverCode = """
        import http.server, os, socketserver, sys
        os.chdir(sys.argv[1])
        class Quiet(http.server.SimpleHTTPRequestHandler):
            def log_message(self, *args): pass
        with socketserver.TCPServer(("127.0.0.1", 0), Quiet) as httpd:
            with open(sys.argv[2], "w") as f:
                f.write(str(httpd.server_address[1]))
            httpd.serve_forever()
        """
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        proc.arguments = ["-I", "-c", serverCode, serveDir.path, portFile.path]
        try proc.run()

        let deadline = Date().addingTimeInterval(5)
        while Date() < deadline {
            if let text = try? String(contentsOf: portFile, encoding: .utf8), let port = Int(text.trimmingCharacters(in: .whitespacesAndNewlines)) {
                return (proc, port)
            }
            Thread.sleep(forTimeInterval: 0.05)
        }
        proc.terminate()
        throw NSError(domain: "BetaReleaseNotesTests", code: 1, userInfo: [NSLocalizedDescriptionKey: "Timed out waiting for local test HTTP server"])
    }
}
