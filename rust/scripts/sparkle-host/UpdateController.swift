// The updater of the last Swift release (v0.1.509), kept only so that update-lab.sh can test the handover from it. Installed
// Swift copies run exactly this, so the code below stays as it shipped. The paths it names are of that release.

import CoreGraphics
import Foundation
import Observation
import Sparkle

/// Self-update through Sparkle. Release builds (`scripts/publish-update.sh`) check the appcast of their track
/// (`UpdateTrack`: stable releases, or beta builds when opted in) every 30 minutes, download in the background and
/// offer to install; a local build never updates itself, so one installed with `scripts/install.sh` isn't replaced by
/// an older published release.
///
/// With "automatically download and install" on (`SUAutomaticallyUpdate`, the checkbox in Sparkle's update alert),
/// Sparkle downloads an update and holds it until the app quits. Clawban stays open for days, so the update never
/// lands, and later releases aren't fetched while one waits. Sparkle hands us a block that installs it right away;
/// Clawban runs it once the Mac has been idle for `WaitingUpdate.idleLimit`, or when "Restart to Update" is clicked.
///
/// Keep a single `SPUStandardUpdaterController` for the lifetime of the process: while a session or staged update is
/// active, Sparkle retains the updater through its driver and holds `Autoupdate`'s single XPC connection. Dropping and
/// recreating the controller leaks that connection, so a second controller's "Install and Relaunch" fails with
/// `Rejecting multiple XPC connections for installer`.
struct WaitingUpdate {
    /// How long the Mac must go without keyboard or mouse input before a waiting update installs and relaunches.
    static let idleLimit: TimeInterval = 10 * 60

    static func shouldInstall(idleFor seconds: TimeInterval) -> Bool { seconds >= idleLimit }

    /// Seconds since the last keyboard, mouse or trackpad event in this login session.
    static func systemIdleSeconds() -> TimeInterval {
        guard let anyInput = CGEventType(rawValue: ~0) else { return 0 }
        return CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: anyInput)
    }
}

/// Pure decision for `UpdateController.tick` and background checks.
enum UpdateTickAction: Equatable {
    case none
    case installWaiting
    case checkInBackground

    /// Sparkle's `checkForUpdatesInBackground()` rejects calls whenever `sessionInProgress` is true—even when
    /// `canCheckForUpdates` is true (e.g. an update alert is already open).
    static func canCheckInBackground(canCheck: Bool, sessionInProgress: Bool, hasWaitingUpdate: Bool) -> Bool {
        !hasWaitingUpdate && canCheck && !sessionInProgress
    }

    static func decide(
        hasWaitingUpdate: Bool,
        idleSeconds: TimeInterval,
        automaticChecks: Bool,
        canCheck: Bool,
        sessionInProgress: Bool,
        sinceLastCheck: TimeInterval,
        checkInterval: TimeInterval = UpdateController.checkInterval
    ) -> UpdateTickAction {
        if hasWaitingUpdate {
            return WaitingUpdate.shouldInstall(idleFor: idleSeconds) ? .installWaiting : .none
        }
        guard automaticChecks,
              sinceLastCheck >= checkInterval,
              canCheckInBackground(canCheck: canCheck, sessionInProgress: sessionInProgress, hasWaitingUpdate: false)
        else { return .none }
        return .checkInBackground
    }
}

/// Which builds this copy updates to. Stable (the default): releases, i.e. builds promoted by a PR labelled `release`,
/// read from `SUFeedURL` (the appcast on the latest GitHub release). Beta: every build merged to main, read from the
/// appcast on the rolling `beta-feed` release (`ClawbanBetaFeedURL`). See docs/releasing.md.
enum UpdateTrack {
    static let betaDefaultsKey = "ClawbanBetaUpdates"

    static var isBeta: Bool { UserDefaults.standard.bool(forKey: betaDefaultsKey) }

    /// The feed Sparkle should read: the beta feed for beta, nil (Sparkle's `SUFeedURL`) for stable or when the build
    /// has no beta feed.
    static func feedURL(beta: Bool, info: [String: Any]?) -> String? {
        guard beta, let url = info?["ClawbanBetaFeedURL"] as? String, !url.isEmpty else { return nil }
        return url
    }
}

@Observable
@MainActor
final class UpdateController: NSObject {
    static let shared = UpdateController()

    /// False for local builds and tests: the menu item and Settings row say so instead.
    let enabled: Bool
    /// Mirrors `SPUUpdater.canCheckForUpdates` (false mid-check or while a downloaded update is waiting to install).
    private(set) var canCheck = false
    /// Version of a downloaded update waiting to install (e.g. "0.1.132"), nil when none is waiting.
    private(set) var waitingVersion: String?
    /// Whether Sparkle checks on its own every 30 minutes.
    var automaticChecks: Bool {
        get { access(keyPath: \.automaticChecks); return controller?.updater.automaticallyChecksForUpdates ?? false }
        set {
            withMutation(keyPath: \.automaticChecks) { controller?.updater.automaticallyChecksForUpdates = newValue }
        }
    }
    /// Opted in to beta builds (every merge to main) instead of releases only. Off by default. Turning it on checks
    /// right away; turning it off keeps the current build until a release passes it (Sparkle never downgrades).
    var betaUpdates: Bool {
        get { access(keyPath: \.betaUpdates); return UpdateTrack.isBeta }
        set {
            withMutation(keyPath: \.betaUpdates) { UserDefaults.standard.set(newValue, forKey: UpdateTrack.betaDefaultsKey) }
            checkForUpdatesInBackgroundIfIdle()
        }
    }

    /// Single process-lifetime Sparkle controller (immutable so a second instance can never collide on `Autoupdate` XPC).
    @ObservationIgnored private let controller: SPUStandardUpdaterController?
    @ObservationIgnored private let delegateProxy: UpdaterDelegateProxy?
    @ObservationIgnored private var observation: NSKeyValueObservation?
    @ObservationIgnored private var watchdog: Timer?
    @ObservationIgnored private var lastBackgroundCheck = Date()
    @ObservationIgnored private var installWaiting: (() -> Void)?
    nonisolated static let checkInterval: TimeInterval = 30 * 60

    override init() {
        let flag = (Bundle.main.object(forInfoDictionaryKey: "ClawbanUpdatesEnabled") as? String) == "YES"
        let isEnabled = flag && ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil
        enabled = isEnabled
        if isEnabled {
            let proxy = UpdaterDelegateProxy()
            let controller = SPUStandardUpdaterController(startingUpdater: false, updaterDelegate: proxy, userDriverDelegate: nil)
            controller.updater.updateCheckInterval = Self.checkInterval
            self.delegateProxy = proxy
            self.controller = controller
        } else {
            self.delegateProxy = nil
            self.controller = nil
        }
        super.init()
        guard let controller else { return }
        delegateProxy?.owner = self
        observation = controller.updater.observe(\.canCheckForUpdates, options: [.initial, .new]) { [weak self] updater, _ in
            let value = updater.canCheckForUpdates
            Task { @MainActor [weak self] in self?.canCheck = value }
        }
        controller.startUpdater()
        let timer = Timer(timeInterval: 60, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in self?.tick() }
        }
        RunLoop.main.add(timer, forMode: .common)
        watchdog = timer
    }

    /// Once a minute: install a waiting update once the Mac is idle, and make sure a background check has run in the
    /// last 30 minutes even if Sparkle's own timer was lost (e.g. across sleep).
    func tick(now: Date = Date(), idleSeconds: TimeInterval = WaitingUpdate.systemIdleSeconds()) {
        guard let controller else { return }
        let updater = controller.updater
        switch UpdateTickAction.decide(
            hasWaitingUpdate: installWaiting != nil,
            idleSeconds: idleSeconds,
            automaticChecks: automaticChecks,
            canCheck: updater.canCheckForUpdates,
            sessionInProgress: updater.sessionInProgress,
            sinceLastCheck: now.timeIntervalSince(lastBackgroundCheck)
        ) {
        case .none:
            break
        case .installWaiting:
            installWaitingUpdate()
        case .checkInBackground:
            lastBackgroundCheck = now
            updater.checkForUpdatesInBackground()
        }
    }

    /// "0.1.42 (202612141530)".
    var versionLabel: String {
        let info = Bundle.main.infoDictionary
        return "\(info?["CFBundleShortVersionString"] as? String ?? "?") (\(info?["CFBundleVersion"] as? String ?? "?"))"
    }

    func checkForUpdates() {
        guard let controller, controller.updater.canCheckForUpdates else { return }
        controller.checkForUpdates(nil)
    }

    private func checkForUpdatesInBackgroundIfIdle() {
        guard let updater = controller?.updater,
              UpdateTickAction.canCheckInBackground(
                  canCheck: updater.canCheckForUpdates,
                  sessionInProgress: updater.sessionInProgress,
                  hasWaitingUpdate: installWaiting != nil
              ) else { return }
        lastBackgroundCheck = Date()
        updater.checkForUpdatesInBackground()
    }

    /// Quits, installs the waiting update and relaunches. No-op when nothing is waiting.
    func installWaitingUpdate() {
        guard let install = installWaiting else { return }
        installWaiting = nil
        waitingVersion = nil
        install()
    }

    fileprivate func updateIsWaiting(version: String, install: @escaping () -> Void) {
        installWaiting = install
        waitingVersion = version
    }

    fileprivate func updateCycleFinished() {
        lastBackgroundCheck = Date()
        installWaiting = nil
        waitingVersion = nil
    }
}

private final class UpdaterDelegateProxy: NSObject, SPUUpdaterDelegate {
    weak var owner: UpdateController?

    /// Beta copies read the beta feed; stable ones fall back to `SUFeedURL`. Asked before every check.
    func feedURLString(for updater: SPUUpdater) -> String? {
        UpdateTrack.feedURL(beta: UpdateTrack.isBeta, info: Bundle.main.infoDictionary)
    }

    /// Sparkle downloaded an update and will install it when the app quits. Keep the block that installs it now.
    func updater(_ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem,
                 immediateInstallationBlock immediateInstallHandler: @escaping () -> Void) -> Bool {
        let version = item.displayVersionString
        MainActor.assumeIsolated { owner?.updateIsWaiting(version: version, install: immediateInstallHandler) }
        return true
    }

    func updater(_ updater: SPUUpdater, didFinishUpdateCycleFor updateCheck: SPUUpdateCheck, error: Error?) {
        MainActor.assumeIsolated { owner?.updateCycleFinished() }
    }
}
