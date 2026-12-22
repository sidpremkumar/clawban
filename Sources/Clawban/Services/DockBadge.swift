import AppKit
import Foundation
import Observation

/// Keeps the macOS Dock icon badge (`NSApp.dockTile.badgeLabel`) in sync with the number of items waiting on the user
/// in The Bridge (`Bridge.items(in:)`).
///
/// Tracks the same narrow `AppStore` signals as `BridgeSidebarRow`, so unrelated card edits don't trigger recalculation,
/// and lives at the app level so the badge stays current even when the main window is closed or the sidebar is hidden.
@MainActor
final class DockBadge {
    static let enabledKey = "clawban.dockBadgeEnabled"

    private let store: AppStore
    private let defaults: UserDefaults
    private let apply: @MainActor (String?) -> Void

    private var running = false
    private var hasApplied = false
    private var lastApplied: String?
    private var lastEnabled = true
    private var trackingToken: UInt64 = 0
    private var defaultsObserver: NSObjectProtocol?

    init(
        store: AppStore,
        defaults: UserDefaults = .standard,
        apply: @escaping @MainActor (String?) -> Void = { NSApp?.dockTile.badgeLabel = $0 }
    ) {
        self.store = store
        self.defaults = defaults
        self.apply = apply
    }

    /// Formats the Dock tile badge text for a Bridge item count, or `nil` when empty or disabled.
    static func badgeLabel(for count: Int, enabled: Bool = true) -> String? {
        guard enabled, count > 0 else { return nil }
        return "\(count)"
    }

    /// Whether the user has enabled the Dock icon badge (defaults to `true`).
    var isEnabled: Bool {
        defaults.object(forKey: Self.enabledKey) as? Bool ?? true
    }

    /// Begins observing the store and preference, syncing the Dock badge immediately. Safe to call more than once.
    func start() {
        guard !running else { return }
        running = true
        lastEnabled = isEnabled
        defaultsObserver = NotificationCenter.default.addObserver(
            forName: UserDefaults.didChangeNotification,
            object: defaults,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                guard let self, self.running else { return }
                let enabled = self.isEnabled
                guard enabled != self.lastEnabled else { return }
                self.refresh()
            }
        }
        refresh()
    }

    /// Stops observing the store and preference, optionally clearing the Dock icon badge.
    func stop(clearBadge: Bool = false) {
        guard running else { return }
        running = false
        trackingToken &+= 1
        if let observer = defaultsObserver {
            NotificationCenter.default.removeObserver(observer)
            defaultsObserver = nil
        }
        if clearBadge {
            applyIfNeeded(nil)
        }
    }

    /// Recomputes the Bridge item count, re-arms narrow store observation, and updates the Dock badge if it changed.
    func refresh() {
        guard running else { return }
        trackingToken &+= 1
        let token = trackingToken
        let enabled = isEnabled
        lastEnabled = enabled
        let count: Int
        if enabled {
            count = withObservationTracking {
                Bridge.items(in: store).count
            } onChange: { [weak self] in
                Task { @MainActor [weak self] in
                    guard let self, self.running, self.trackingToken == token else { return }
                    self.refresh()
                }
            }
        } else {
            count = 0
        }
        applyIfNeeded(Self.badgeLabel(for: count, enabled: enabled))
    }

    private func applyIfNeeded(_ label: String?) {
        guard !hasApplied || label != lastApplied else { return }
        hasApplied = true
        lastApplied = label
        apply(label)
    }
}
