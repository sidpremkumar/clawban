import AppKit
import SwiftUI

/// T3 Code's own app icon (read from the installed app), for buttons that open a thread in T3. Falls back to a
/// symbol when T3 Code isn't installed.
struct T3Logo: View {
    var size: CGFloat = 15

    private static let icon: NSImage? = {
        for folder in ["/Applications/", NSHomeDirectory() + "/Applications/"] {
            for name in ["T3 Code (Beta).app", "T3 Code.app", "T3 Code (Nightly).app"]
            where FileManager.default.fileExists(atPath: folder + name) {
                return NSWorkspace.shared.icon(forFile: folder + name)
            }
        }
        return nil
    }()

    /// Sized itself, since menus ignore a view's frame and draw the image at its own size.
    @MainActor static func image(_ size: CGFloat) -> NSImage? {
        guard let copy = icon?.copy() as? NSImage else { return nil }
        copy.size = NSSize(width: size, height: size)
        return copy
    }

    var body: some View {
        if let icon = Self.icon {
            Image(nsImage: icon).resizable().interpolation(.high).frame(width: size, height: size)
        } else {
            Image(systemName: "arrow.up.forward.app").uiFont(size: max(size - 2, 9))
        }
    }
}
