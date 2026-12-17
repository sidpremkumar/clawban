import SQLite3
import XCTest
@testable import Clawban

final class LinearOpenerTests: XCTestCase {
    func testIdentifierFromIssueURL() {
        XCTAssertEqual(LinearOpener.identifier(fromURL: "https://linear.app/vitalize/issue/PLA-1868/some-title"), "PLA-1868")
        XCTAssertEqual(LinearOpener.identifier(fromURL: "https://linear.app/vitalize/issue/PLA-1868"), "PLA-1868")
        XCTAssertNil(LinearOpener.identifier(fromURL: "https://linear.app/vitalize/team/PLA/all"))
        XCTAssertNil(LinearOpener.identifier(fromURL: "https://linear.app.evil.tld/x/issue/PLA-1"))
        XCTAssertNil(LinearOpener.identifier(fromURL: "https://github.com/a/b/issue/PLA-1"))
    }

    func testAppURLMapping() {
        XCTAssertEqual(LinearOpener.appURL(for: "https://linear.app/vitalize/issue/PLA-1868/some-title")?.absoluteString,
                       "linear://linear.app/vitalize/issue/PLA-1868/some-title")
        XCTAssertEqual(LinearOpener.appURL(for: "https://linear.app/vitalize/issue/PLA-1868?foo=1#comment-2")?.absoluteString,
                       "linear://linear.app/vitalize/issue/PLA-1868?foo=1#comment-2")
        XCTAssertEqual(LinearOpener.appURL(for: "https://www.linear.app/vitalize/project/trailhead-v2")?.absoluteString,
                       "linear://linear.app/vitalize/project/trailhead-v2")
        XCTAssertEqual(LinearOpener.appURL(for: "https://linear.app/vitalize/team/PLA/all")?.absoluteString,
                       "linear://linear.app/vitalize/team/PLA/all")
        XCTAssertEqual(LinearOpener.appURL(for: "https://linear.app")?.absoluteString,
                       "linear://linear.app/")
        XCTAssertEqual(LinearOpener.appURL(for: "https://linear.review/acme/widgets/pull/42")?.absoluteString,
                       "linear://linear.app/review/acme/widgets/pull/42")
        XCTAssertEqual(LinearOpener.appURL(for: "https://linear.review/acme/widgets/pull/42/files?diff=split#c1")?.absoluteString,
                       "linear://linear.app/review/acme/widgets/pull/42/files?diff=split#c1")
        XCTAssertNil(LinearOpener.appURL(for: "https://linear.app/oauth/authorize?client_id=1"))
        XCTAssertNil(LinearOpener.appURL(for: "https://mcp.linear.app/mcp"))
        XCTAssertNil(LinearOpener.appURL(for: "https://api.linear.app/graphql"))
        XCTAssertNil(LinearOpener.appURL(for: "https://linear.app.evil.tld/x/issue/PLA-1"))
        XCTAssertNil(LinearOpener.appURL(for: "https://user:pass@linear.app/v/issue/PLA-1"))
        XCTAssertNil(LinearOpener.appURL(for: "https://linear.review/about"))
        XCTAssertNil(LinearOpener.appURL(for: "https://github.com/acme/widgets/pull/42"))
        XCTAssertNil(LinearOpener.appURL(for: "linear://linear.app/v/issue/PLA-1"))
    }

    func testDonzoTargetOpensTheTask() {
        let d = LinearOpener.destination(identifier: "PLA-1868", url: "https://linear.app/v/issue/PLA-1868", target: .donzo,
                                         taskID: { $0 == "PLA-1868" ? "tsk:abc 1" : nil }, hasHandler: { _ in true })
        XCTAssertEqual(d?.absoluteString, "donzo://task/tsk:abc%201")
    }

    func testLinearAppTargetAndFallbacks() {
        let url = "https://linear.app/v/issue/PLA-1"
        let appURL = "linear://linear.app/v/issue/PLA-1"
        func dest(_ t: LinearOpener.Target, task: String?, schemes: Set<String>) -> String? {
            LinearOpener.destination(identifier: "PLA-1", url: url, target: t,
                                     taskID: { _ in task },
                                     hasHandler: { $0.scheme.map(schemes.contains) ?? false })?.absoluteString
        }
        XCTAssertEqual(dest(.linearApp, task: "t", schemes: ["linear", "donzo"]), appURL)
        XCTAssertEqual(dest(.linearApp, task: nil, schemes: []), url)            // Linear app not installed
        XCTAssertEqual(dest(.donzo, task: nil, schemes: ["donzo", "linear"]), appURL)  // Donzo doesn't track it -> Linear app
        XCTAssertEqual(dest(.donzo, task: "t", schemes: ["linear"]), appURL)     // Donzo not installed -> Linear app
        XCTAssertEqual(dest(.donzo, task: nil, schemes: ["donzo"]), url)         // Donzo doesn't track it, no Linear app
        XCTAssertEqual(dest(.donzo, task: "t", schemes: []), url)                // neither installed
        XCTAssertEqual(dest(.browser, task: "t", schemes: ["donzo", "linear"]), url)   // chose the browser
    }

    func testDefaultTargetPrefersInstalledApp() {
        XCTAssertEqual(LinearOpener.defaultTarget(donzoInstalled: true, linearAppInstalled: true), .donzo)
        XCTAssertEqual(LinearOpener.defaultTarget(donzoInstalled: true, linearAppInstalled: false), .donzo)
        XCTAssertEqual(LinearOpener.defaultTarget(donzoInstalled: false, linearAppInstalled: true), .linearApp)
        XCTAssertEqual(LinearOpener.defaultTarget(donzoInstalled: false, linearAppInstalled: false), .browser)
    }

    func testLooksUpTheTaskInDonzosDatabase() throws {
        let path = NSTemporaryDirectory() + "donzo-\(UUID().uuidString).db"
        defer { try? FileManager.default.removeItem(atPath: path) }
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(path, &db), SQLITE_OK)
        for sql in ["CREATE TABLE linear_issue_links (task_id TEXT, identifier TEXT, deleted_at INTEGER)",
                    "INSERT INTO linear_issue_links VALUES ('tsk-1', 'PLA-7', NULL)",
                    "INSERT INTO linear_issue_links VALUES ('tsk-2', 'PLA-8', 123)"] {
            XCTAssertEqual(sqlite3_exec(db, sql, nil, nil, nil), SQLITE_OK)
        }
        sqlite3_close(db)
        XCTAssertEqual(LinearOpener.donzoTaskID(forIdentifier: "pla-7", dbPath: path), "tsk-1")
        XCTAssertNil(LinearOpener.donzoTaskID(forIdentifier: "PLA-8", dbPath: path), "deleted links don't count")
        XCTAssertNil(LinearOpener.donzoTaskID(forIdentifier: "PLA-9", dbPath: path))
        XCTAssertNil(LinearOpener.donzoTaskID(forIdentifier: "PLA-7", dbPath: path + ".missing"))
    }
}
