import ClawbanRune
import WebKit

/// Called by Rust when a canvas should load, on the main thread.
func showCanvas(container: UnsafeMutableRawPointer, html: UnsafePointer<CChar>, attempt: UInt32) {
    let view = UInt(bitPattern: container)
    let html = String(cString: html)
    MainActor.assumeIsolated {
        guard let pointer = UnsafeRawPointer(bitPattern: view) else { return }
        CanvasPage.shown = CanvasPage(html: html, attempt: attempt, in: Unmanaged<UIView>.fromOpaque(pointer).takeUnretainedValue())
    }
}

/// One load of a canvas, in a web view of its own. Rune lays its container out and clips it.
@MainActor
final class CanvasPage: NSObject, WKNavigationDelegate {
    static var shown: CanvasPage?

    private let attempt: UInt32

    init(html: String, attempt: UInt32, in container: UIView) {
        self.attempt = attempt
        super.init()
        container.subviews.forEach { $0.removeFromSuperview() }
        let web = WKWebView(frame: container.bounds)
        web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        web.isOpaque = false
        web.backgroundColor = UIColor(red: 0.98, green: 0.976, blue: 0.96, alpha: 1)
        web.scrollView.backgroundColor = web.backgroundColor
        web.navigationDelegate = self
        container.addSubview(web)
        web.loadHTMLString(html, baseURL: nil)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        clawban_ios_canvas_ended(attempt, nil)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        failed(error)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        failed(error)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        clawban_ios_canvas_ended(attempt, "The page stopped working.")
    }

    private func failed(_ error: Error) {
        // Another load took this one's place.
        if (error as NSError).code == NSURLErrorCancelled { return }
        clawban_ios_canvas_ended(attempt, error.localizedDescription)
    }
}
