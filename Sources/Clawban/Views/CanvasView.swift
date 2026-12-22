import SwiftUI
import WebKit

/// The board's canvases: pages the captain draws in HTML. Shown in the captain panel's Canvas tab and inline in its chat.
struct MateCanvasSurface: View {
    @Environment(AppStore.self) private var store
    @Environment(AgentMonitor.self) private var agents
    var board: Board
    /// The canvas to show; nil picks the board's newest favorite, else its most recently updated canvas.
    var preferredID: String? = nil
    var showsPicker = true
    /// A part of the canvas was ⌘-clicked. Without it the part is quoted in the board's captain chat.
    var onPick: ((CanvasPicker.Pick, MateCanvas) -> Void)? = nil
    @State private var chosenID: String?
    @State private var refreshToken = 0
    /// Grafana queries are out, so the refresh button spins.
    @State private var loading = false

    /// Favorites first, then the most recently updated first.
    private var canvases: [MateCanvas] { MateCanvas.ordered(board.boardCanvases) }
    private var current: MateCanvas? {
        let id = chosenID ?? preferredID
        let list = canvases
        return list.first { $0.id == id } ?? list.first
    }

    var body: some View {
        if let canvas = current {
            VStack(spacing: 0) {
                if showsPicker && canvases.count > 1 {
                    CanvasTabRow(canvases: canvases, selectedID: canvas.id, select: { chosenID = $0 },
                                 mention: { mention($0) },
                                 setFavorite: { id, on in store.setCanvasFavorite(on, id: id, boardID: board.id) })
                }
                if showsPicker, let about = canvas.summary {
                    Text(about)
                        .dsFont(.meta).foregroundStyle(Theme.textDim)
                        .lineLimit(1).truncationMode(.tail)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 12).padding(.top, canvases.count > 1 ? 0 : 6).padding(.bottom, 6)
                        .help(about)
                }
                if showsPicker && (canvases.count > 1 || canvas.summary != nil) {
                    Rectangle().fill(Theme.hairline).frame(height: 1)
                }
                CanvasWebView(canvas: canvas, html: store.canvasHTML(id: canvas.id) ?? "",
                              boardJSON: CanvasBoardData.jsonString(CanvasBoardData.snapshot(
                                  board: board, cards: store.cards(in: board.id), pr: { agents.prs.details($0) })),
                              palette: Theme.palette,
                              onOpen: { open($0) },
                              onPick: { pick in ask(pick, canvas: canvas) },
                              refreshToken: refreshToken,
                              onBusy: { loading = $0 })
                    .overlay(alignment: .topTrailing) {
                        if !(canvas.queries ?? [:]).isEmpty {
                            Button { refreshToken += 1 } label: {
                                Image(systemName: "arrow.clockwise").uiFont(size: 11, weight: .semibold)
                                    .rotationEffect(.degrees(loading ? 360 : 0))
                                    .animation(loading ? .linear(duration: 0.9).repeatForever(autoreverses: false) : nil, value: loading)
                                    .foregroundStyle(Theme.textDim).padding(6)
                                    .background(Theme.cardHover, in: Circle())
                                    .overlay(Circle().strokeBorder(Theme.hairlineStrong, lineWidth: 0.75))
                            }
                            .buttonStyle(.plain)
                            .disabled(loading)
                            .help(loading ? "Loading Grafana data…" : "Refresh the Grafana data on this canvas")
                            .padding(8)
                        }
                    }
            }
        } else {
            VStack(spacing: 10) {
                Image(systemName: "rectangle.on.rectangle.angled").uiFont(size: 28).foregroundStyle(Theme.textFaint)
                Text("No canvas yet").dsFont(.title).foregroundStyle(Theme.text)
                Text("The captain keeps a page here: status, where things are, what's left, diagrams. Ask it to draw one.")
                    .dsFont(.body).foregroundStyle(Theme.textDim).multilineTextAlignment(.center)
            }
            .padding(30)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    /// ⌘-click on a canvas's tab: put the canvas in the board's captain chat.
    private func mention(_ canvas: MateCanvas) {
        Navigator.ask(quote: CanvasPicker.reference(canvas: canvas.title, version: canvas.version, id: canvas.id),
                      boardID: board.id, store: store)
    }

    private func ask(_ pick: CanvasPicker.Pick, canvas: MateCanvas) {
        if let onPick { return onPick(pick, canvas) }
        let quote = CanvasPicker.quote(pick, source: CanvasPicker.source(canvas: canvas.title, version: canvas.version))
        Navigator.ask(quote: quote, boardID: board.id, store: store)
    }

    private func open(_ link: String) {
        guard let url = URL(string: link) else { return }
        if Navigator.mentionIfCommandHeld(url, store: store) { return }
        if let deep = DeepLink(url: url) { Navigator.open(deep, store: store) } else if url.scheme == "https" || url.scheme == "http" {
            if !ChatLinks.openExternal(url) { NSWorkspace.shared.open(url) }
        }
    }
}

/// The board's canvases as a row of tabs that scrolls sideways, so any number of them fit. Favorites carry a star;
/// right-click a tab to favorite or unfavorite it; ⌘-click one to mention that canvas in the chat instead of switching to it.
struct CanvasTabRow: View {
    var canvases: [MateCanvas]
    var selectedID: String
    var select: (String) -> Void
    var mention: (MateCanvas) -> Void
    var setFavorite: (String, Bool) -> Void

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 5) {
                    ForEach(canvases) { c in chip(c).id(c.id) }
                }
                .padding(.horizontal, 10).padding(.vertical, 6)
            }
            .onAppear { proxy.scrollTo(selectedID, anchor: .center) }
            .onChange(of: selectedID) { _, id in withAnimation(Theme.snappy) { proxy.scrollTo(id, anchor: .center) } }
        }
    }

    private func chip(_ c: MateCanvas) -> some View {
        let picked = c.id == selectedID
        return Button {
            if NSEvent.modifierFlags.contains(.command) { mention(c) } else { select(c.id) }
        } label: {
            HStack(spacing: 4) {
                if c.isFavorite {
                    Image(systemName: "star.fill").dsFont(.micro).foregroundStyle(Theme.amberText)
                }
                Text(c.title).lineLimit(1).frame(maxWidth: 220)
            }
            .dsFont(.meta, weight: picked ? .semibold : .medium)
            .foregroundStyle(picked ? Theme.text : Theme.textDim)
            .padding(.horizontal, 9).padding(.vertical, 4)
            .background(picked ? Theme.selectionFill : Theme.cardHover, in: RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(picked ? Theme.selectionBorder : Theme.hairlineStrong, lineWidth: 1))
            .contentShape(RoundedRectangle(cornerRadius: DS.Radius.md))
        }
        .buttonStyle(.plain)
        .modifier(MateMentionHint(active: true, cornerRadius: DS.Radius.md))
        .help((c.summary ?? c.title) + "\n⌘-click to mention this canvas in the chat")
        .contextMenu {
            Button(c.isFavorite ? "Unfavorite" : "Favorite") { setFavorite(c.id, !c.isFavorite) }
        }
    }
}

/// One canvas in a sandboxed web view: no network (the page's CSP), no persistent storage, links opened outside.
/// The page reads the live board and runs the Grafana queries it declared through `window.clawban`.
struct CanvasWebView: NSViewRepresentable {
    var canvas: MateCanvas
    var html: String
    var boardJSON: String
    var palette: ThemePalette
    var onOpen: (String) -> Void
    var onPick: (CanvasPicker.Pick) -> Void = { _ in }
    /// Bumped by the refresh button; each change re-runs the page's Grafana queries now.
    var refreshToken = 0
    /// Called with true when the page's Grafana queries start going out and false when the last one answers.
    var onBusy: (Bool) -> Void = { _ in }

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.add(WeakHandler(context.coordinator), name: "clawban")
        CanvasPicker.install(in: config.userContentController, handler: WeakHandler(context.coordinator),
                             accent: palette.accentColor.cssString)
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        web.setValue(false, forKey: "drawsBackground")
        context.coordinator.web = web
        return web
    }

    func updateNSView(_ web: WKWebView, context: Context) {
        let zoom = CGFloat(context.environment.uiTextScale)
        if web.pageZoom != zoom { web.pageZoom = zoom }  // ⌘+ / ⌘−
        let c = context.coordinator
        c.canvas = canvas
        c.onOpen = onOpen
        c.onPick = onPick
        c.onBusy = onBusy
        c.syncCommandKey(CommandKey.shared.isDown)
        if c.lastRefreshToken != refreshToken { c.lastRefreshToken = refreshToken; c.refresh() }
        let key = "\(canvas.id)#\(canvas.version)|\(palette.id):\(palette.appearance.rawValue)"
        if c.loadedKey != key {
            c.loadedKey = key
            c.lastBoard = nil
            c.pendingBoard = boardJSON
            web.loadHTMLString(CanvasHTML.document(for: html, palette: palette), baseURL: nil)
        } else if c.lastBoard != boardJSON {
            c.push(boardJSON)
        }
    }

    static func dismantleNSView(_ web: WKWebView, coordinator: Coordinator) {
        web.configuration.userContentController.removeScriptMessageHandler(forName: "clawban")
        CanvasPicker.uninstall(from: web.configuration.userContentController)
    }

    private final class WeakHandler: NSObject, WKScriptMessageHandler {
        weak var target: Coordinator?
        init(_ t: Coordinator) { target = t }
        func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
            guard CanvasHTML.accepts(m) else { return }
            let body = m.body
            if m.name == CanvasPicker.handlerName {
                guard let pick = CanvasPicker.Pick(message: body) else { return }
                Task { @MainActor in target?.onPick(pick) }
                return
            }
            Task { @MainActor in target?.handle(body) }
        }
    }

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate {
        weak var web: WKWebView?
        var canvas: MateCanvas?
        var onOpen: (String) -> Void = { _ in }
        var onPick: (CanvasPicker.Pick) -> Void = { _ in }
        private var commandDown = false
        var loadedKey: String?
        var lastBoard: String?
        var pendingBoard: String?
        private var cache: [String: (at: Date, json: String)] = [:]
        var lastRefreshToken = 0
        var onBusy: (Bool) -> Void = { _ in }
        private var inflight = 0 {
            didSet { if (oldValue == 0) != (inflight == 0) { onBusy(inflight > 0) } }
        }

        /// Forget cached Grafana answers and have the page re-run its live queries.
        func refresh() {
            cache.removeAll()
            web?.evaluateJavaScript("window.__clawbanRefresh && window.__clawbanRefresh()")
        }

        /// ⌘ pressed or let go while the page doesn't have keyboard focus, so it never sees the key itself.
        func syncCommandKey(_ down: Bool) {
            guard down != commandDown else { return }
            commandDown = down
            web?.evaluateJavaScript("window.__clawbanCommand && window.__clawbanCommand(\(down))")
        }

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
            guard let canvas else { return }
            // 20 s cache per canvas version, query and range, so a refreshing page stays cheap.
            let key = "\(canvas.id)#\(canvas.version)|\(name)|\(range)"
            if let hit = cache[key], Date().timeIntervalSince(hit.at) < 20 { return reply(id, ok: true, payload: hit.json) }
            inflight += 1
            let r = await CanvasQueries.run(canvas.queries, name: name, range: range, client: GrafanaClient.current())
            inflight -= 1
            if r.ok { cache[key] = (.now, r.json) }
            reply(id, ok: r.ok, payload: r.json)
        }
    }
}

/// A page an agent drew in the chat with T3's `html_render`. Same sandbox as a canvas (no network, links open
/// outside), but the page keeps its own styling and gets no board data.
struct InlineHTMLCard: View {
    var page: TranscriptHTMLPage
    /// A part of the page was ⌘-clicked.
    var onPick: ((CanvasPicker.Pick) -> Void)?
    @State private var tall = false
    /// The page's real height once loaded (T3's `height` is for its own width).
    @State private var measured: CGFloat?

    var body: some View {
        let natural = Int(min(max(measured ?? CGFloat(page.height), 120), 6000))
        let height = tall ? natural : min(natural, 420)
        VStack(spacing: 0) {
            if !page.title.isEmpty || natural > 420 {
                HStack(spacing: 6) {
                    Image(systemName: "doc.richtext").dsFont(.micro).foregroundStyle(Theme.indigo)
                    Text(page.title).dsFont(.meta, weight: .semibold).foregroundStyle(Theme.text).lineLimit(1)
                    Spacer()
                    if natural > 420 {
                        Button { withAnimation(Theme.snappy) { tall.toggle() } } label: {
                            Image(systemName: tall ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
                        }
                        .buttonStyle(ActionButtonStyle(tier: .icon)).help(tall ? "Shrink" : "Show all")
                    }
                }
                .padding(.horizontal, 10).padding(.vertical, 6)
                Rectangle().fill(Theme.hairline).frame(height: 1)
            }
            if let url = page.url, let html = try? String(contentsOf: url, encoding: .utf8) {
                PlainHTMLView(html: html, key: page.attachmentID, palette: Theme.palette, onHeight: { measured = $0 },
                              onPick: onPick)
                    .frame(height: CGFloat(height))
            } else {
                Text("This page is no longer available.").dsFont(.meta).foregroundStyle(Theme.textDim).padding(12)
            }
        }
        .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
    }
}

/// An Inbox item's page, shown inline in the tray.
struct InboxHTMLCard: View {
    var html: String
    var key: String
    @State private var tall = false
    @State private var measured: CGFloat?
    private static let cap: CGFloat = 340

    var body: some View {
        let natural = min(max(measured ?? 120, 60), 6000)
        VStack(spacing: 0) {
            PlainHTMLView(html: html, key: key, themed: true, palette: Theme.palette, onHeight: { measured = $0 })
                .frame(height: tall ? natural : min(natural, Self.cap))
            if natural > Self.cap {
                Button { withAnimation(Theme.snappy) { tall.toggle() } } label: {
                    Text(tall ? "Show less" : "Show all").dsFont(.micro).foregroundStyle(Theme.textDim)
                        .frame(maxWidth: .infinity).padding(.vertical, 4)
                }
                .buttonStyle(.plain)
            }
        }
        .background(Theme.column, in: RoundedRectangle(cornerRadius: DS.Radius.lg))
        .overlay(RoundedRectangle(cornerRadius: DS.Radius.lg).strokeBorder(Theme.hairline, lineWidth: 1))
        .clipShape(RoundedRectangle(cornerRadius: DS.Radius.lg))
    }
}

struct PlainHTMLView: NSViewRepresentable {
    var html: String
    var key: String
    /// Wrap with the app's theme (Inbox pages) instead of leaving the page's own styling.
    var themed = false
    var palette: ThemePalette = .classic
    /// The page's content height after it loads.
    var onHeight: (CGFloat) -> Void = { _ in }
    /// A part of the page was ⌘-clicked. With it the page gets the picker; without it, none.
    var onPick: ((CanvasPicker.Pick) -> Void)? = nil

    /// Sized by the card, never scrolled inside: the scroll wheel goes on to the chat around it.
    final class PassthroughWebView: WKWebView {
        override func scrollWheel(with event: NSEvent) { nextResponder?.scrollWheel(with: event) }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        if onPick != nil {
            CanvasPicker.install(in: config.userContentController, handler: PickHandler(context.coordinator),
                                 accent: palette.accentColor.cssString)
        }
        let web = PassthroughWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        return web
    }

    static func dismantleNSView(_ web: WKWebView, coordinator: Coordinator) {
        CanvasPicker.uninstall(from: web.configuration.userContentController)
    }

    private final class PickHandler: NSObject, WKScriptMessageHandler {
        weak var target: Coordinator?
        init(_ t: Coordinator) { target = t }
        func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
            guard CanvasHTML.accepts(m) else { return }
            guard let pick = CanvasPicker.Pick(message: m.body) else { return }
            DispatchQueue.main.async { self.target?.onPick?(pick) }
        }
    }

    func updateNSView(_ web: WKWebView, context: Context) {
        context.coordinator.onHeight = onHeight
        context.coordinator.onPick = onPick
        if onPick != nil, context.coordinator.commandDown != CommandKey.shared.isDown {
            context.coordinator.commandDown = CommandKey.shared.isDown
            web.evaluateJavaScript("window.__clawbanCommand && window.__clawbanCommand(\(CommandKey.shared.isDown))")
        }
        // ⌘+ / ⌘−; part of the key so the page is measured again at the new size.
        let zoom = CGFloat(context.environment.uiTextScale)
        web.pageZoom = zoom
        let effectiveKey = (themed ? "\(key)|\(palette.id):\(palette.appearance.rawValue)" : key) + "@\(zoom)"
        guard context.coordinator.loaded != effectiveKey else { return }
        context.coordinator.loaded = effectiveKey
        web.loadHTMLString(themed ? CanvasHTML.inboxDocument(for: html, palette: palette) : CanvasHTML.plainDocument(for: html), baseURL: nil)
    }

    final class Coordinator: NSObject, WKNavigationDelegate {
        var loaded: String?
        var onHeight: (CGFloat) -> Void = { _ in }
        var onPick: ((CanvasPicker.Pick) -> Void)?
        var commandDown = false

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            let js = "Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0)"
            webView.evaluateJavaScript(js) { [weak self] value, _ in
                guard let h = (value as? NSNumber).map({ CGFloat($0.doubleValue) }), h > 0 else { return }
                DispatchQueue.main.async { self?.onHeight(ceil(h * webView.pageZoom)) }
            }
        }
        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                     decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            if action.navigationType == .linkActivated, let url = action.request.url,
               url.scheme == "https" || url.scheme == "http" {
                DispatchQueue.main.async { if !ChatLinks.openExternal(url) { NSWorkspace.shared.open(url) } }
            }
            decisionHandler(action.navigationType == .other ? .allow : .cancel)
        }
    }
}
