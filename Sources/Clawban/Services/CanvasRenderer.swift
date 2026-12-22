import AppKit
import WebKit

/// Draws a canvas to a PNG: the same page, theme, live board data and Grafana queries the captain panel shows, loaded in
/// an off-screen web view and snapshotted whole, or just the part a CSS selector names. This is how a captain, a minion or
/// a card agent turns a canvas into a picture for a pull request.
@MainActor
enum CanvasRenderer {
    struct Options: Equatable {
        /// Page width in CSS pixels (what the page lays out at).
        var width = 1100
        /// Output pixels per CSS pixel: 1 for small files, 2 (default) for sharp text.
        var scale = 2
        /// Render only the first element matching this CSS selector; nil renders the whole page.
        var selector: String?
        /// The page is cut off below this many CSS pixels.
        var maxHeight = 10_000

        static let widthRange = 320...2400
        static let scaleRange = 1...3
    }

    struct Output {
        var png: Data
        /// Size in CSS pixels, and in pixels of the PNG.
        var width: Int
        var height: Int
        var pixelWidth: Int
        var pixelHeight: Int
        /// The page was taller than `maxHeight`, so the bottom is missing.
        var truncated: Bool
    }

    enum Failure: LocalizedError {
        case loadFailed(String)
        case noMatch(String)
        case empty
        case snapshotFailed(String)

        var errorDescription: String? {
            switch self {
            case .loadFailed(let why): return "The canvas didn't load: \(why)"
            case .noMatch(let sel): return "Nothing on the canvas matches the selector \"\(sel)\"."
            case .empty: return "The canvas is empty, so there is nothing to draw."
            case .snapshotFailed(let why): return "Couldn't take the picture: \(why)"
            }
        }
    }

    /// A light palette for pictures that go on GitHub; `classic` is the app's dark one.
    static func palette(named theme: String?, app: ThemePalette) -> ThemePalette {
        switch theme?.lowercased() {
        case "light": return ThemePalette.fromT3Colors(id: "render-light", name: "Light", appearance: .light, colors: [:])
        case "dark": return app.isDark ? app : .classic
        default: return app
        }
    }

    static func render(html: String, boardJSON: String, queries: [String: CanvasQuery]?, palette: ThemePalette,
                       options: Options = Options(), grafana: GrafanaClient) async throws -> Output {
        let job = Job(html: html, boardJSON: boardJSON, queries: queries, palette: palette, options: options, grafana: grafana)
        return try await job.run()
    }

    // MARK: One render

    @MainActor
    private final class Job: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
        let html: String, boardJSON: String, queries: [String: CanvasQuery]?, palette: ThemePalette
        let options: Options, grafana: GrafanaClient
        let web: WKWebView
        let window: NSWindow
        private var loaded: CheckedContinuation<Void, Error>?

        init(html: String, boardJSON: String, queries: [String: CanvasQuery]?, palette: ThemePalette,
             options: Options, grafana: GrafanaClient) {
            self.html = html; self.boardJSON = boardJSON; self.queries = queries; self.palette = palette
            self.options = options; self.grafana = grafana
            let config = WKWebViewConfiguration()
            config.websiteDataStore = .nonPersistent()
            web = WKWebView(frame: NSRect(x: 0, y: 0, width: options.width, height: 800), configuration: config)
            // Off every screen, but a real window: a web view that isn't in one doesn't paint.
            window = NSWindow(contentRect: NSRect(x: -40_000, y: -40_000, width: options.width, height: 800),
                              styleMask: .borderless, backing: .buffered, defer: false)
            super.init()
            window.isReleasedWhenClosed = false
            window.contentView = web
            web.navigationDelegate = self
            config.userContentController.add(self, name: "clawban")
        }

        func run() async throws -> Output {
            defer {
                web.configuration.userContentController.removeScriptMessageHandler(forName: "clawban")
                web.navigationDelegate = nil
                window.orderOut(nil)
                window.contentView = nil
            }
            window.orderBack(nil)
            web.loadHTMLString(CanvasHTML.document(for: html, palette: palette), baseURL: nil)
            // A page that never finishes loading is given up on, not waited for.
            let giveUp = Task { @MainActor [weak self] in
                try? await Task.sleep(nanoseconds: 20_000_000_000)
                guard !Task.isCancelled else { return }
                self?.loaded?.resume(throwing: Failure.loadFailed("it took longer than 20 seconds"))
                self?.loaded = nil
            }
            defer { giveUp.cancel() }
            try await waitForLoad()
            _ = try? await web.evaluateJavaScript("window.__clawbanBoard && window.__clawbanBoard(\(boardJSON))")
            await settle()

            var truncated = false
            var rect: CGRect
            if let selector = options.selector {
                guard let r = await elementRect(selector) else { throw Failure.noMatch(selector) }
                rect = r
            } else {
                let h = await contentHeight()
                rect = CGRect(x: 0, y: 0, width: options.width, height: h)
            }
            guard rect.width >= 1, rect.height >= 1 else { throw Failure.empty }
            // Give the view the whole page, so every part of it is laid out and painted.
            let needed = min(Int(ceil(rect.maxY)), options.maxHeight)
            if rect.maxY > CGFloat(options.maxHeight) {
                truncated = true
                rect.size.height = max(1, CGFloat(options.maxHeight) - rect.minY)
            }
            window.setContentSize(NSSize(width: options.width, height: needed))
            web.frame = NSRect(x: 0, y: 0, width: options.width, height: needed)
            try? await Task.sleep(nanoseconds: 350_000_000)  // relayout and repaint at the final size
            if options.selector != nil, let r = await elementRect(options.selector!) {
                rect = CGRect(x: r.minX, y: r.minY, width: r.width, height: min(r.height, CGFloat(needed) - r.minY))
            }

            let pixelWidth = max(1, Int((rect.width * CGFloat(options.scale)).rounded()))
            let image = try await snapshot(rect: rect, pixelWidth: pixelWidth)
            let png = try Self.png(image, pixelWidth: pixelWidth, background: palette.columnColor)
            return Output(png: png.data, width: Int(rect.width.rounded()), height: Int(rect.height.rounded()),
                          pixelWidth: png.width, pixelHeight: png.height, truncated: truncated)
        }

        // MARK: Waiting

        private func waitForLoad() async throws {
            try await withCheckedThrowingContinuation { (c: CheckedContinuation<Void, Error>) in loaded = c }
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            loaded?.resume(); loaded = nil
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            loaded?.resume(throwing: Failure.loadFailed(error.localizedDescription)); loaded = nil
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            loaded?.resume(throwing: Failure.loadFailed(error.localizedDescription)); loaded = nil
        }

        /// Only the page we loaded.
        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                     decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            decisionHandler(action.navigationType == .other ? .allow : .cancel)
        }

        /// Waits until the page's queries have answered and its height has stopped changing (up to 12 s).
        private func settle() async {
            var last = -1, steady = 0
            for _ in 0..<120 {
                try? await Task.sleep(nanoseconds: 100_000_000)
                let busyValue = try? await web.evaluateJavaScript("window.__clawbanBusy ? window.__clawbanBusy() : 0")
                let busy = (busyValue as? NSNumber)?.intValue ?? 0
                let h = await contentHeight()
                if busy == 0 && h == last { steady += 1 } else { steady = 0 }
                last = h
                if steady >= 3 { return }
            }
        }

        private func contentHeight() async -> Int {
            // scrollHeight is never less than the view's own height, so a short page would come out with blank space under
            // it: when nothing overflows, the bottom of the body (its padding included) is the page's height.
            let js = """
            (function(){var b=document.body,s=document.documentElement.scrollHeight;
            if(s>window.innerHeight||!b)return Math.ceil(s);return Math.ceil(b.getBoundingClientRect().bottom+window.scrollY)})()
            """
            let v = try? await web.evaluateJavaScript(js)
            return Int(ceil((v as? NSNumber)?.doubleValue ?? 0))
        }

        private func elementRect(_ selector: String) async -> CGRect? {
            let sel = CanvasBoardData.jsonString(selector)
            let js = """
            (function(){var e;try{e=document.querySelector(\(sel))}catch(x){return null}if(!e)return null;
            var r=e.getBoundingClientRect();return[r.left+window.scrollX,r.top+window.scrollY,r.width,r.height]})()
            """
            guard let a = (try? await web.evaluateJavaScript(js)) as? [Double], a.count == 4 else { return nil }
            return CGRect(x: a[0], y: a[1], width: a[2], height: a[3]).integral
        }

        // MARK: Picture

        private func snapshot(rect: CGRect, pixelWidth: Int) async throws -> CGImage {
            let config = WKSnapshotConfiguration()
            config.rect = rect
            // Re-rendered at this width, so text stays sharp rather than being scaled up afterwards.
            config.snapshotWidth = NSNumber(value: Double(pixelWidth) / Double(max(1, window.backingScaleFactor)))
            config.afterScreenUpdates = true
            return try await withCheckedThrowingContinuation { (c: CheckedContinuation<CGImage, Error>) in
                web.takeSnapshot(with: config) { image, error in
                    if let cg = image?.cgImage(forProposedRect: nil, context: nil, hints: nil) {
                        c.resume(returning: cg)
                    } else {
                        c.resume(throwing: Failure.snapshotFailed(error?.localizedDescription ?? "no image came back"))
                    }
                }
            }
        }

        /// The picture as a PNG exactly `pixelWidth` wide, flattened onto the page's background (no transparency).
        static func png(_ image: CGImage, pixelWidth: Int, background: ThemeColor) throws -> (data: Data, width: Int, height: Int) {
            let w = pixelWidth
            let h = max(1, Int((Double(image.height) * Double(w) / Double(max(1, image.width))).rounded()))
            guard let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
                throw Failure.snapshotFailed("couldn't allocate \(w)×\(h) pixels")
            }
            ctx.setFillColor(CGColor(srgbRed: background.r, green: background.g, blue: background.b, alpha: 1))
            ctx.fill(CGRect(x: 0, y: 0, width: w, height: h))
            ctx.interpolationQuality = .high
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
            guard let out = ctx.makeImage(),
                  let data = NSBitmapImageRep(cgImage: out).representation(using: .png, properties: [:]) else {
                throw Failure.snapshotFailed("couldn't encode the PNG")
            }
            return (data, w, h)
        }

        // MARK: Page messages

        func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
            guard CanvasHTML.accepts(m), let body = m.body as? [String: Any], (body["type"] as? String) == "query",
                  let id = body["id"] as? Int, let name = body["name"] as? String else { return }
            let range = body["range"] as? String ?? "1h"
            let queries = self.queries, grafana = self.grafana
            Task { @MainActor [weak self] in
                let r = await CanvasQueries.run(queries, name: name, range: range, client: grafana)
                _ = try? await self?.web.evaluateJavaScript("window.__clawbanReply(\(id), \(r.ok), \(r.json))")
            }
        }
    }
}
