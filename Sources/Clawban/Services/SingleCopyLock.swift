import AppKit
import Darwin

/// Only one running Clawban may own `store.json`.
///
/// Every copy of the app (the release in /Applications, a dev build, a build of another branch) shares the one
/// store file and the one MCP bridge. Two running at once overwrote each other's saves, which lost missions, and
/// the captain's tools could reach the copy you weren't looking at. The first copy takes an exclusive `flock` on
/// `store.lock` next to the store; a second one finds it held and says so instead of opening the same data.
///
/// The OS drops the lock when the owner exits or crashes, so there is never a stale lock to clean up.
enum SingleCopyLock {
    /// Kept open for the life of the process: closing the descriptor releases the lock.
    private static var held: Int32?

    /// True when this process now owns the lock (or already did). False when another process holds it, or when
    /// the lock file can't be opened at all (then it's better to refuse than to risk two writers).
    static func acquire(at url: URL) -> Bool {
        if held != nil { return true }
        let fd = open(url.path, O_CREAT | O_RDWR, 0o600)
        guard fd >= 0 else { return false }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else {
            close(fd)
            return false
        }
        held = fd
        // Handy when looking at the file: who owns it.
        let note = "\(getpid())\n"
        ftruncate(fd, 0)
        _ = note.withCString { write(fd, $0, strlen($0)) }
        return true
    }

    /// For tests: let go, so the same process can take the lock again.
    static func releaseForTesting() {
        if let fd = held { close(fd) }
        held = nil
    }

    /// Where the lock lives: beside the app's store file.
    @MainActor
    static func defaultLockURL() -> URL {
        AppStore.defaultFileURL().deletingLastPathComponent().appendingPathComponent("store.lock")
    }

    /// Called at launch with the real store. When another copy owns it: say so, bring that copy forward and quit.
    @MainActor
    static func exitIfAnotherCopyIsRunning() {
        if acquire(at: defaultLockURL()) { return }
        let me = ProcessInfo.processInfo.processIdentifier
        let others = NSWorkspace.shared.runningApplications.filter {
            $0.bundleIdentifier == Bundle.main.bundleIdentifier && $0.processIdentifier != me
        }
        let alert = NSAlert()
        alert.messageText = "Clawban is already running"
        alert.informativeText = "Two copies would overwrite each other's boards and missions, so this one is quitting."
            + (others.isEmpty ? "" : " Switching to the other one.")
            + "\n\nTo run a dev build next to it, launch it with -second-copy: it then uses throwaway data."
        alert.addButton(withTitle: "OK")
        alert.runModal()
        others.first?.activate()
        exit(0)
    }
}
