import SwiftUI
import WebKit

/// The board's canvases: pages the master draws in HTML. Shown in the master panel's Canvas tab and inline in its chat.
struct MasterCanvasSurface: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    /// The canvas to show; nil picks the board's most recently updated one.
    var preferredID: String? = nil
    var showsPicker = true
    @State private var chosenID: String?

    private var canvases: [MasterCanvas] { board.boardCanvases }
    private var current: MasterCanvas? {
        let id = chosenID ?? preferredID
        return canvases.first { $0.id == id } ?? canvases.max { $0.updatedAt < $1.updatedAt }
    }

    var body: some View {
        if let canvas = current {
            VStack(spacing: 0) {
                if showsPicker && canvases.count > 1 {
                    Picker("", selection: Binding(get: { canvas.id }, set: { chosenID = $0 })) {
                        ForEach(canvases) { Text($0.title).tag($0.id) }
                    }
                    .labelsHidden().pickerStyle(.segmented)
                    .padding(.horizontal, 10).padding(.vertical, 6)
                }
                CanvasWebView(canvas: canvas, html: store.canvasHTML(id: canvas.id) ?? "",
                              boardJSON: CanvasBoardData.jsonString(CanvasBoardData.snapshot(
                                  board: board, cards: store.cards(in: board.id), pr: { agents.prs.details($0) })),
                              onOpen: { open($0) })
            }
        } else {
            VStack(spacing: 10) {
                Image(systemName: "rectangle.on.rectangle.angled").font(.system(size: 28)).foregroundStyle(Theme.textFaint)
                Text("No canvas yet").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.text)
                Text("The master keeps a page here: status, where things are, what's left, diagrams. Ask it to draw one.")
                    .font(.callout).foregroundStyle(Theme.textDim).multilineTextAlignment(.center)
            }
            .padding(30)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private func open(_ link: String) {
        guard let url = URL(string: link) else { return }
        if let deep = DeepLink(url: url) { Navigator.open(deep, store: store) } else if url.scheme == "https" || url.scheme == "http" {
            NSWorkspace.shared.open(url)
        }
    }
}

/// One canvas in a sandboxed web view: no network (the page's CSP), no persistent storage, links opened outside.
/// The page reads the live board and runs the Grafana queries it declared through `window.clawban`.
struct CanvasWebView: NSViewRepresentable {
    var canvas: MasterCanvas
    var html: String
    var boardJSON: String
    var onOpen: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.add(WeakHandler(context.coordinator), name: "clawban")
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        web.setValue(false, forKey: "drawsBackground")
        context.coordinator.web = web
        return web
    }

    func updateNSView(_ web: WKWebView, context: Context) {
        let c = context.coordinator
        c.canvas = canvas
        c.onOpen = onOpen
        let key = "\(canvas.id)#\(canvas.version)"
        if c.loadedKey != key {
            c.loadedKey = key
            c.lastBoard = nil
            c.pendingBoard = boardJSON
            web.loadHTMLString(CanvasHTML.document(for: html), baseURL: nil)
        } else if c.lastBoard != boardJSON {
            c.push(boardJSON)
        }
    }

    static func dismantleNSView(_ web: WKWebView, coordinator: Coordinator) {
        web.configuration.userContentController.removeScriptMessageHandler(forName: "clawban")
    }

    private final class WeakHandler: NSObject, WKScriptMessageHandler {
        weak var target: Coordinator?
        init(_ t: Coordinator) { target = t }
        func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
            let body = m.body
            Task { @MainActor in target?.handle(body) }
        }
    }

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate {
        weak var web: WKWebView?
        var canvas: MasterCanvas?
        var onOpen: (String) -> Void = { _ in }
        var loadedKey: String?
        var lastBoard: String?
        var pendingBoard: String?
        private var cache: [String: (at: Date, json: String)] = [:]

        func push(_ json: String) {
            lastBoard = json
            web?.evaluateJavaScript("window.__clawbanBoard && window.__clawbanBoard(\(json))")
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            if let json = pendingBoard { pendingBoard = nil; push(json) }
        }

        /// Only the page we loaded; any link goes to the browser or the app instead.
        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                     decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            if action.navigationType == .other, action.request.url?.absoluteString == "about:blank" || action.request.url == nil {
                return decisionHandler(.allow)
            }
            if action.navigationType == .linkActivated, let url = action.request.url { onOpen(url.absoluteString) }
            decisionHandler(.cancel)
        }

        func handle(_ body: Any) {
            guard let m = body as? [String: Any], let type = m["type"] as? String else { return }
            switch type {
            case "open":
                if let link = m["link"] as? String { onOpen(link) }
            case "query":
                guard let id = m["id"] as? Int, let name = m["name"] as? String else { return }
                let range = m["range"] as? String ?? "1h"
                Task { await answer(id: id, name: name, range: range) }
            default: break
            }
        }

        private func reply(_ id: Int, ok: Bool, payload: String) {
            web?.evaluateJavaScript("window.__clawbanReply(\(id), \(ok), \(payload))")
        }

        private func answer(id: Int, name: String, range: String) async {
            guard let canvas, let q = canvas.queries?[name] else {
                let names = (self.canvas?.queries ?? [:]).keys.sorted().joined(separator: ", ")
                return reply(id, ok: false, payload: CanvasBoardData.jsonString(
                    "No query \"\(name)\" was declared when this canvas was published." + (names.isEmpty ? "" : " Declared: \(names).")))
            }
            // 20 s cache per canvas version, query and range, so a refreshing page stays cheap.
            let key = "\(canvas.id)#\(canvas.version)|\(name)|\(range)"
            if let hit = cache[key], Date().timeIntervalSince(hit.at) < 20 { return reply(id, ok: true, payload: hit.json) }
            do {
                let result = try await GrafanaClient.current().run(q, range: range)
                let json = CanvasBoardData.jsonString(result.json)
                cache[key] = (.now, json)
                reply(id, ok: true, payload: json)
            } catch {
                reply(id, ok: false, payload: CanvasBoardData.jsonString(error.localizedDescription))
            }
        }
    }
}
