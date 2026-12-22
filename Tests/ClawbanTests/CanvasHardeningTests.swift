import XCTest
import WebKit
@testable import Clawban

/// The canvas policy is always the first thing in a real `<head>`, whatever the page's markup, and the script bridge
/// only acts on messages from the page's main frame.
@MainActor
final class CanvasHardeningTests: XCTestCase {
    private static let shapes = [
        "<header>Title</header><p>body</p>",
        "<HEADER class=\"x\">Title</HEADER><p>body</p>",
        "<!doctype html><html lang=\"en\"><head><title>t</title><style>p{color:red}</style></head><body class=\"b\"><p>x</p></body></html>",
        "<!-- <head> --><p>real content</p>",
        "just some text, no tags",
        "<htmlx><headline>Hi</headline></htmlx>",
    ]

    private static let wrappers: [(String, (String) -> String)] = [
        ("document", { CanvasHTML.document(for: $0) }),
        ("plainDocument", { CanvasHTML.plainDocument(for: $0) }),
        ("inboxDocument", { CanvasHTML.inboxDocument(for: $0) }),
    ]

    // MARK: Where the policy goes

    func testPolicyIsOnceAndFirstInHeadForEveryShape() {
        let meta = "<meta http-equiv=\"Content-Security-Policy\""
        for (name, wrap) in Self.wrappers {
            for html in Self.shapes {
                let doc = wrap(html)
                let label = "\(name): \(html)"
                XCTAssertEqual(doc.components(separatedBy: meta).count, 2, "Exactly once — \(label)")
                XCTAssertTrue(doc.hasPrefix("<!doctype html><html><head><meta charset=\"utf-8\">\(meta)"), label)
                guard let csp = doc.range(of: meta) else { continue }
                let headEnd = doc.range(of: "</head>")!
                XCTAssertLessThan(csp.lowerBound, headEnd.lowerBound, label)
                for marker in ["<body", "<header", "<HEADER", html] {
                    if let r = doc.range(of: marker) { XCTAssertLessThan(csp.upperBound, r.lowerBound, "\(marker) — \(label)") }
                }
                XCTAssertTrue(doc.contains(html), "The page is kept whole — \(label)")
            }
        }
    }

    // MARK: In a real web view

    private func load(_ doc: String) async throws -> WKWebView {
        let web = WKWebView(frame: NSRect(x: 0, y: 0, width: 600, height: 400))
        let loaded = expectation(description: "load")
        let delegate = Loaded { loaded.fulfill() }
        web.navigationDelegate = delegate
        web.loadHTMLString(doc, baseURL: nil)
        await fulfillment(of: [loaded], timeout: 10)
        withExtendedLifetime(delegate) {}
        return web
    }

    private func title(of web: WKWebView, becomingOneOf values: Set<String>) async throws -> String {
        for _ in 0..<50 {
            if let t = try await web.evaluateJavaScript("document.title") as? String, values.contains(t) { return t }
            try await Task.sleep(for: .milliseconds(100))
        }
        return try await web.evaluateJavaScript("document.title") as? String ?? ""
    }

    func testPageWithHeaderAndNoHeadCannotReachTheNetwork() async throws {
        // Port 9 on loopback: nothing real is contacted even if the policy were missing.
        let probe = "<script>fetch('http://127.0.0.1:9/x').then(()=>document.title='leak',()=>document.title='blocked')</script>"
        for (name, wrap) in Self.wrappers {
            for html in Self.shapes {
                let web = try await load(wrap(html + probe))
                let result = try await title(of: web, becomingOneOf: ["leak", "blocked"])
                XCTAssertEqual(result, "blocked", "\(name): \(html)")
                let policies = try await web.evaluateJavaScript(
                    "document.head.querySelectorAll('meta[http-equiv=\"Content-Security-Policy\"]').length") as? Int
                XCTAssertEqual(policies, 1, "The policy is in the head — \(name): \(html)")
            }
        }
    }

    func testFullDocumentKeepsItsOwnStylesTitleAndAttributes() async throws {
        let html = """
        <!doctype html><html lang="fr"><head><title>Mine</title><style>.b p{color:rgb(200, 10, 20)}</style></head>
        <body class="b"><p id="p">x</p></body></html>
        """
        for (name, wrap) in [("plainDocument", CanvasHTML.plainDocument(for:)), ("document", { CanvasHTML.document(for: $0) })] {
            let web = try await load(wrap(html))
            let color = try await web.evaluateJavaScript("getComputedStyle(document.getElementById('p')).color") as? String
            XCTAssertEqual(color, "rgb(200, 10, 20)", name)
            let lang = try await web.evaluateJavaScript("document.documentElement.lang") as? String
            XCTAssertEqual(lang, "fr", name)
            let cls = try await web.evaluateJavaScript("document.body.className") as? String
            XCTAssertEqual(cls, "b", name)
            let t = try await web.evaluateJavaScript("document.title") as? String
            XCTAssertEqual(t, "Mine", name)
            let bodies = try await web.evaluateJavaScript("document.getElementsByTagName('body').length") as? Int
            XCTAssertEqual(bodies, 1, name)
        }
    }

    func testBodyOnlyScriptStillFindsTheBody() async throws {
        let web = try await load(CanvasHTML.document(for: "<script>document.body.dataset.ok='1'</script><p>x</p>"))
        let ok = try await web.evaluateJavaScript("document.body.dataset.ok") as? String
        XCTAssertEqual(ok, "1")
    }

    // MARK: Bridge frame check

    func testBridgeAcceptsOnlyMainFrameMessages() async throws {
        let recorder = Recorder()
        let config = WKWebViewConfiguration()
        config.userContentController.add(recorder, name: "clawban")
        let web = WKWebView(frame: NSRect(x: 0, y: 0, width: 600, height: 400), configuration: config)
        // No canvas policy here on purpose, so the inner frame can load and post.
        let page = """
        <p>main</p><iframe srcdoc="<script>window.webkit.messageHandlers.clawban.postMessage('sub')</script>"></iframe>
        <script>window.webkit.messageHandlers.clawban.postMessage('main')</script>
        """
        web.loadHTMLString(page, baseURL: nil)
        for _ in 0..<50 where recorder.seen.count < 2 { try await Task.sleep(for: .milliseconds(100)) }
        XCTAssertEqual(Set(recorder.seen.map(\.body)), ["main", "sub"], "Both frames posted")
        for (body, accepted) in recorder.seen { XCTAssertEqual(accepted, body == "main", body) }
        config.userContentController.removeScriptMessageHandler(forName: "clawban")
    }

    private final class Recorder: NSObject, WKScriptMessageHandler {
        var seen: [(body: String, accepted: Bool)] = []
        func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
            seen.append((m.body as? String ?? "", CanvasHTML.accepts(m)))
        }
    }

    private final class Loaded: NSObject, WKNavigationDelegate {
        let done: () -> Void
        init(_ done: @escaping () -> Void) { self.done = done }
        func webView(_ w: WKWebView, didFinish n: WKNavigation!) { done() }
    }
}
