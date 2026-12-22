import SwiftUI
import UserNotifications

@main
struct ClawbanApp: App {
    @State private var store: AppStore
    @State private var linear: LinearSync
    @State private var agents: AgentMonitor
    @State private var api: LocalAPIServer
    @State private var dueToday: DueTodayAutomation
    @State private var dockBadge: DockBadge
    @State private var themes = ThemeStore.shared
    @AppStorage(RuntimeRegistry.rexEnabledKey) private var rexEnabled = false
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @Environment(\.openWindow) private var openWindow

    /// `-second-copy`: run beside another Clawban on throwaway data (see `SingleCopyLock`).
    static let isSecondCopy = ProcessInfo.processInfo.arguments.contains("-second-copy")
    static let isDemoRex = ProcessInfo.processInfo.arguments.contains("-demo-rex")
    static let isDemo = ProcessInfo.processInfo.arguments.contains("-demo") || isDemoRex
    /// `-demo -demo-big`: demo data plus four boards of ~60 cards, for profiling scrolling.
    static let isDemoBig = isDemo && ProcessInfo.processInfo.arguments.contains("-demo-big")
    /// Unit tests run inside the app (TEST_HOST); don't start the network server or sync there.
    static let isTesting = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil

    init() {
        // First, so a hang while the store loads is caught too. Not in unit tests (they hold main on purpose).
        if !Self.isTesting {
            HangWatchdog.shared.start()
            HangDiagnostics.shared.start()
            HangWatchdog.mark("launch: loading the store")
        }
        let store: AppStore
        if Self.isDemoRex {
            // Standalone Rex UI demo without touching real store.json, UserDefaults, Linear, T3, or Rex daemon:
            // `open Clawban.app --args -demo-rex`.
            let url = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-demo-rex.json")
            try? FileManager.default.removeItem(at: url)
            store = AppStore(fileURL: url)
            DemoData.loadRex(into: store)
            DemoWindowSnapshot.startIfRequested(store: store)
        } else if Self.isDemo {
            // UI work without touching real data, Linear or T3: `open Clawban.app --args -demo`.
            let url = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-demo.json")
            try? FileManager.default.removeItem(at: url)
            store = AppStore(fileURL: url)
            DemoData.load(into: store)
            // `-demo-review`: the first board is a PR review board over this repo's PRs (needs `gh` signed in).
            if ProcessInfo.processInfo.arguments.contains("-demo-review"), let id = store.data.boards.first?.id {
                store.setReviewBoard(id, enabled: true)
                store.updateReview(id) {
                    $0.queries = ["repo:sidpremkumar/clawban sort:updated-desc"]
                    $0.pinned = []; $0.showsOwn = true
                }
            }
            DemoAutoScroll.startIfRequested()
            DemoPanelToggle.startIfRequested(store: store)
            DemoLanding.startIfRequested(store: store)
            DemoAgentChurn.startIfRequested(store: store)
            DemoFactory.startIfRequested(store: store)
            DemoHang.startIfRequested()
            DemoHandsOffProof.startIfRequested(store: store)
            DemoWindowSnapshot.startIfRequested(store: store)
        } else if Self.isSecondCopy {
            // A dev build next to the running app: its own throwaway data, never the real store file.
            let url = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-second-copy.json")
            store = AppStore(fileURL: url)
        } else {
            // One running copy per store file: a second would overwrite the first's saves.
            if !Self.isTesting { SingleCopyLock.exitIfAnotherCopyIsRunning() }
            store = AppStore()
        }
        _store = State(initialValue: store)
        let linear = LinearSync(store: store)
        let tokenStore: ScopedTokenStore = Self.isDemo || Self.isTesting
            ? ScopedTokenStore(directory: FileManager.default.temporaryDirectory.appendingPathComponent("clawban-demo-tokens", isDirectory: true))
            : ScopedTokenStore()
        let rexRuntime = RexRuntime(tokenStore: tokenStore)
        let runtimes = RuntimeRegistry(runtimes: [T3Runtime(), rexRuntime], rexEnabledChecker: {
            Self.isDemoRex || RuntimeRegistry.rexEnabled()
        })
        let agents = AgentMonitor(store: store, runtimes: runtimes)
        if !Self.isDemo, !Self.isTesting, !Self.isSecondCopy {
            agents.loadOutbox(from: AppStore.defaultFileURL().deletingLastPathComponent().appendingPathComponent("outbox.json"))
        }
        if Self.isDemo, !Self.isDemoRex, ProcessInfo.processInfo.arguments.contains("-demo-obligations") {
            DemoData.seedObligations(into: agents)
        }
        if Self.isDemo, !Self.isDemoRex {
            DemoData.seedContextPressure(into: agents, store: store)
        }
        _linear = State(initialValue: linear)
        _agents = State(initialValue: agents)
        let dueToday = DueTodayAutomation(store: store, linear: linear)
        _dueToday = State(initialValue: dueToday)
        let dockBadge = DockBadge(store: store)
        _dockBadge = State(initialValue: dockBadge)
        let router = ToolRouter(store: store, linear: linear, agents: agents)
        router.dueToday = dueToday
        let api: LocalAPIServer
        if Self.isDemo && ProcessInfo.processInfo.arguments.contains("-demo-mcp") {
            let demoConfig = FileManager.default.temporaryDirectory
                .appendingPathComponent("clawban-demo-mcp", isDirectory: true)
                .appendingPathComponent("mcp.json")
            api = LocalAPIServer(router: router, tokenStore: tokenStore, configURL: demoConfig, preferredPort: 0)
        } else {
            api = LocalAPIServer(router: router, tokenStore: tokenStore)
        }
        _api = State(initialValue: api)
        AgentOpener.rexFocusHandler = { sessionID, blockID in
            if Self.isDemoRex { return nil }
            guard RuntimeRegistry.rexEnabled() else { return "Rex runtime is not enabled." }
            return await rexRuntime.rexClient.focus(sessionID: sessionID, blockID: blockID)
        }
        MateSession.defaultRexRuntime = { [weak agents] in agents?.rexRuntime }
        Navigator.store = store
        // Settings → Diagnostics → "Log performance timings" (off by default).
        if !Self.isTesting { PerfTimings.configure(enabled: UserDefaults.standard.bool(forKey: PerfTimings.enabledKey) || CommandLine.arguments.contains("-perf-timings")) }
        // Start at launch even if the main window isn't shown (e.g. launched in the background by the MCP bridge).
        AppDelegate.onLaunch = { Self.startServices(linear: linear, agents: agents, api: api, dueToday: dueToday, dockBadge: dockBadge) }
        // On the delegate rather than the main window's view, so quitting with the window closed (menu bar only)
        // still saves. Not under unit tests: the test host must never write the store on its way out.
        if !Self.isTesting {
            AppDelegate.onTerminate = {
                dockBadge.stop(clearBadge: true)
                store.saveNow()
                agents.flushOutboxSync()
                agents.stopRexEventStream()
                api.stop()
            }
        }
    }

    private static var servicesStarted = false

    /// Sync, agent polling and the local MCP API. Safe to call more than once.
    static func startServices(linear: LinearSync, agents: AgentMonitor, api: LocalAPIServer,
                              dueToday: DueTodayAutomation, dockBadge: DockBadge) {
        if !isTesting {
            ThemeStore.shared.start()
            dockBadge.start()
        }
        if isDemo && ProcessInfo.processInfo.arguments.contains("-demo-mcp") {
            if !servicesStarted {
                servicesStarted = true
                api.start()
            }
            return
        }
        guard !isDemo, !isTesting, !servicesStarted else { return }
        servicesStarted = true
        linear.start()
        agents.start()
        dueToday.start()
        api.start()
    }

    var body: some Scene {
        Window("Clawban", id: "main") {
            UIZoomContainer {
              ContentView()
                .environment(store)
                .environment(linear)
                .environment(agents)
                .environment(api)
                .environment(dueToday)
                .environment(themes)
            }
                .frame(minWidth: 900, minHeight: 560)
                .preferredColorScheme(themes.colorScheme)
                .tint(themes.palette.accent)
                .task { Self.startServices(linear: linear, agents: agents, api: api, dueToday: dueToday, dockBadge: dockBadge) }
        }
        .handlesExternalEvents(matching: [DeepLink.scheme])
        .defaultSize(width: 1280, height: 800)
        // Unit tests run inside the app: no main window popping up on the machine running them.
        .defaultLaunchBehavior(Self.isTesting ? .suppressed : .automatic)
        .commands {
            UIZoomCommands()
            ThemeCommands(themes: themes)
            CommandGroup(after: .appInfo) {
                Button("Check for Updates…") { UpdateController.shared.checkForUpdates() }
                    .disabled(!UpdateController.shared.enabled || !UpdateController.shared.canCheck)
                if let version = UpdateController.shared.waitingVersion {
                    Button("Restart to Update to \(version)") { UpdateController.shared.installWaitingUpdate() }
                }
            }
            CommandGroup(replacing: .sidebar) {
                Button("Toggle Sidebar") { NotificationCenter.default.post(name: .toggleSidebar, object: nil) }
                    .keyboardShortcut("b", modifiers: [.command])
            }
            CommandGroup(replacing: .help) {
                Button("Getting Started") {
                    openWindow(id: "main")
                    GettingStarted.request()
                }
            }
            CommandGroup(after: .newItem) {
                Button("New Board…") { NotificationCenter.default.post(name: .newBoard, object: nil) }
                    .keyboardShortcut("n", modifiers: [.command, .shift])
                Button((Self.isDemoRex || rexEnabled) ? "New Agent Session or Board…" : "New T3 Session or Board…") { NotificationCenter.default.post(name: .newTask, object: nil) }
                    .keyboardShortcut("n", modifiers: [.command])
                Button((Self.isDemoRex || rexEnabled) ? "Import Agent Session…" : "Import T3 Session…") { NotificationCenter.default.post(name: .importT3Session, object: nil) }
                    .keyboardShortcut("t", modifiers: [.command, .shift])
                Button("New Card") { NotificationCenter.default.post(name: .newCard, object: nil) }
                    .keyboardShortcut("n", modifiers: [.command, .option])
                Button("Import Linear Issue…") { NotificationCenter.default.post(name: .importLinearIssue, object: nil) }
                    .keyboardShortcut("i", modifiers: [.command, .shift])
            }
            CommandMenu("Board") {
                Button("Back") { NotificationCenter.default.post(name: .navigateBack, object: nil) }
                    .keyboardShortcut("[", modifiers: [.command])
                Button("Forward") { NotificationCenter.default.post(name: .navigateForward, object: nil) }
                    .keyboardShortcut("]", modifiers: [.command])
                Divider()
                Button("The Bridge") {
                    openWindow(id: "main")
                    NotificationCenter.default.post(name: .showBridge, object: nil)
                }
                .keyboardShortcut("b", modifiers: [.command, .shift])
                Button("Find Agent…") { AgentSearchRequest.show { openWindow(id: "main") } }
                    .keyboardShortcut("k", modifiers: [.command])
                Divider()
                Button("Sync with Linear") { Task { await linear.syncAll() } }
                    .keyboardShortcut("r", modifiers: [.command])
                    .disabled(!linear.isConfigured)
                Button("Board Settings…") { NotificationCenter.default.post(name: .editBoard, object: nil) }
                    .keyboardShortcut(",", modifiers: [.command, .shift])
            }
        }

        Settings {
            SettingsView()
                .environment(store)
                .environment(linear)
                .environment(agents)
                .environment(api)
                .environment(dueToday)
                .environment(themes)
                .preferredColorScheme(themes.colorScheme)
                .tint(themes.palette.accent)
        }

        MenuBarExtra(isInserted: .constant(!Self.isTesting)) {
            MenuBarView()
                .environment(store)
                .environment(agents)
                .environment(themes)
                .preferredColorScheme(themes.colorScheme)
                .tint(themes.palette.accent)
        } label: {
            let waiting = store.needingUserCount
            Image(systemName: waiting > 0 ? "rectangle.3.group.bubble.fill" : "rectangle.3.group")
            if waiting > 0 { Text("\(waiting)") }
        }
        .menuBarExtraStyle(.window)
    }
}

/// Handles clawban:// URLs at the app level, so a link works when the main window is closed or the app
/// isn't running yet (SwiftUI's onOpenURL needs a window to deliver to).
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, UNUserNotificationCenterDelegate {
    static var onLaunch: (() -> Void)?
    static var onTerminate: (() -> Void)?

    /// Under unit tests the app stays in the background: no Dock icon, no menu bar, never the active app.
    func applicationWillFinishLaunching(_ notification: Notification) {
        guard ClawbanApp.isTesting else { return }
        NSApp.setActivationPolicy(.accessory)
        // The main window is suppressed, so a test closing its own window would leave none, and SwiftUI would quit
        // the app mid-run. An invisible window stays open for the whole run instead.
        let keepAlive = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1, height: 1), styleMask: .borderless,
                                 backing: .buffered, defer: false)
        keepAlive.isReleasedWhenClosed = false
        keepAlive.alphaValue = 0
        keepAlive.ignoresMouseEvents = true
        keepAlive.collectionBehavior = [.transient, .ignoresCycle]
        keepAlive.orderFrontRegardless()
        Self.testKeepAlive = keepAlive
    }

    private static var testKeepAlive: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        UNUserNotificationCenter.current().delegate = self
        Self.onLaunch?()
    }

    /// Clicking a Clawban notification opens what it's about in Clawban, with a bar that says why you're there.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                            withCompletionHandler completionHandler: @escaping () -> Void) {
        let content = response.notification.request.content
        let tap = NotificationTap(userInfo: content.userInfo, title: content.title)
        completionHandler()
        // Rex input notifications jump straight to the waiting Rex pane.
        if let rexSession = tap.rexSession, let rexBlock = tap.rexBlock {
            Task { @MainActor in
                if let warning = await AgentOpener.openRex(sessionID: rexSession, blockID: rexBlock), !warning.isEmpty {
                    Navigator.store?.notice = warning
                }
            }
            return
        }
        Task { @MainActor in Navigator.land(tap) }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                            withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner, .list, .sound])
    }

    func applicationWillTerminate(_ notification: Notification) {
        Self.onTerminate?()
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        for url in urls { Navigator.handle(url) }
    }
}

extension Notification.Name {
    static let newBoard = Notification.Name("clawban.newBoard")
    static let newCard = Notification.Name("clawban.newCard")
    /// Open the selected board's New T3 Session composer, which can also make a board (⌘N). With no board, New Board.
    static let newTask = Notification.Name("clawban.newTask")
    static let importLinearIssue = Notification.Name("clawban.importLinearIssue")
    /// Open "Link Linear Ticket…" for the card whose id is the notification's object.
    static let linkLinearIssue = Notification.Name("clawban.linkLinearIssue")
    /// Open "PR Labels…" for the card whose id is the notification's object.
    static let editCardPRLabels = Notification.Name("clawban.editCardPRLabels")
    static let switchCardThread = Notification.Name("clawban.switchCardThread")
    /// Open the selected board's Import T3 Session sheet (⇧⌘T).
    static let importT3Session = Notification.Name("clawban.importT3Session")
    static let editBoard = Notification.Name("clawban.editBoard")
    static let demoSweepWorktrees = Notification.Name("clawban.demoSweepWorktrees")
    /// Show the Bridge in the main window, or go back to the board under it (⇧⌘B).
    static let showBridge = Notification.Name("clawban.showBridge")
    /// Toggle the ⌘K agent search in the main window.
    static let findAgent = Notification.Name("clawban.findAgent")
    /// Open the Getting Started tour (Help → Getting Started).
    static let showGettingStarted = Notification.Name("clawban.showGettingStarted")
}
