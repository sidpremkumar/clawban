import AppKit
import SwiftUI

/// Rex's own app icon (read from the installed Rex.app bundle), for buttons that open a pane in Rex.
/// Falls back to a clean terminal SF Symbol when Rex.app isn't installed in a standard Applications location.
struct RexLogo: View {
    var size: CGFloat = 15

    private static let icon: NSImage? = {
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: RexClient.rexAppBundleID) {
            return NSWorkspace.shared.icon(forFile: url.path)
        }
        for path in [
            "/Applications/Rex.app",
            NSHomeDirectory() + "/Applications/Rex.app",
            NSHomeDirectory() + "/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app",
        ] where FileManager.default.fileExists(atPath: path) {
            return NSWorkspace.shared.icon(forFile: path)
        }
        return nil
    }()

    static func sizedIcon(_ size: CGFloat) -> NSImage? {
        guard let base = Self.icon, let copy = base.copy() as? NSImage else { return nil }
        copy.size = NSSize(width: size, height: size)
        return copy
    }

    var body: some View {
        if let icon = Self.sizedIcon(size) {
            Image(nsImage: icon).resizable().interpolation(.high).frame(width: size, height: size)
        } else {
            Image(systemName: "terminal.fill").font(.system(size: max(size - 2, 9)))
        }
    }
}

/// Runtime-aware icon helper rendering `RexLogo` for `.rex` and `T3Logo` for `.t3`.
struct AgentRuntimeLogo: View {
    var runtime: AgentRuntimeKind
    var size: CGFloat = 15

    var body: some View {
        switch runtime {
        case .rex: RexLogo(size: size)
        case .t3: T3Logo(size: size)
        }
    }
}

/// The label of every button that leaves for the agent's app: its icon, then what opens.
struct AgentOpenLabel: View {
    var runtime: AgentRuntimeKind
    /// "Open in T3" / "Open in Rex" when nil.
    var text: String?

    var body: some View {
        HStack(spacing: 5) {
            AgentRuntimeLogo(runtime: runtime, size: 14)
            Text(text ?? AgentOpener.openLabel(for: runtime))
        }
        .lineLimit(1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(text ?? AgentOpener.openLabel(for: runtime))
    }
}

/// The same for a menu item.
struct AgentOpenMenuLabel: View {
    var runtime: AgentRuntimeKind
    var text: String?

    var body: some View {
        Label {
            Text(text ?? AgentOpener.openLabel(for: runtime))
        } icon: {
            if let icon = runtime == .rex ? RexLogo.sizedIcon(16) : T3Logo.image(16) {
                Image(nsImage: icon)
            } else {
                Image(systemName: runtime == .rex ? "terminal" : "arrow.up.forward.app")
            }
        }
    }
}

/// The icon alone, for headers and rows where the app's icon says it: looks the same in the sidebar, on cards and in
/// the captain panel.
struct AgentOpenIconButton: View {
    var runtime: AgentRuntimeKind
    var help: String?
    var action: () -> Void
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        Button(action: action) { AgentRuntimeLogo(runtime: runtime, size: 14).opacity(isEnabled ? 1 : 0.35) }
            .buttonStyle(CompactIconButtonStyle())
            .help(help ?? AgentOpener.openLabel(for: runtime))
            .accessibilityLabel(help ?? AgentOpener.openLabel(for: runtime))
    }
}
