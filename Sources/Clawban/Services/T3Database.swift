import Foundation
import SQLite3

/// One shared read-only connection to T3's state database, so a poll that reads many threads opens the file once
/// instead of once per read. Access is serialized by a lock (readers run in parallel detached tasks). The
/// connection is closed after `idleClose` seconds without use, and reopened when the file is replaced (inode
/// changes), missing, or the path differs. Never writes.
final class T3Database: @unchecked Sendable {
    static let shared = T3Database()
    static let idleClose: TimeInterval = 3
    /// Safe chunk size for SQL `IN (?, ?, ...)` binds, well below SQLite's variable limit.
    static let inClauseChunkSize = 400

    /// Exclusive access to the open connection until `release()`. Always pair with `defer { lease.release() }`.
    struct Lease {
        let db: OpaquePointer?
        fileprivate let owner: T3Database
        func release() { owner.release() }

        /// Returns a cached, reset prepared statement for `sql` (only valid while holding this lease; do NOT finalize).
        func preparedStatement(_ sql: String) -> OpaquePointer? {
            owner.preparedStatementLocked(sql)
        }
    }

    private let lock = NSLock()
    private var handle: OpaquePointer?
    private var openPath: String?
    private var openInode: UInt64 = 0
    private var generation = 0
    private var closeWorkItem: DispatchWorkItem?
    private var stmtCache: [String: OpaquePointer] = [:]
    private(set) var opens = 0

    /// A leased connection to `path`, or nil when it can't be opened (missing, unreadable).
    static func acquire(_ path: String = T3Client.stateDBPath) -> Lease? { shared.acquire(path) }

    func acquire(_ path: String) -> Lease? {
        lock.lock()
        closeWorkItem?.cancel()
        closeWorkItem = nil
        var st = stat()
        let inode: UInt64? = stat(path, &st) == 0 ? UInt64(st.st_ino) : nil
        if handle != nil, openPath != path || inode != openInode { closeLocked() }
        if handle == nil {
            var db: OpaquePointer?
            guard let inode, sqlite3_open_v2(path, &db, SQLITE_OPEN_READONLY | SQLITE_OPEN_FULLMUTEX, nil) == SQLITE_OK else {
                sqlite3_close(db)
                lock.unlock()
                return nil
            }
            sqlite3_busy_timeout(db, 1000)
            handle = db
            openPath = path
            openInode = inode
            opens += 1
        }
        generation += 1
        return Lease(db: handle, owner: self)
    }

    private func preparedStatementLocked(_ sql: String) -> OpaquePointer? {
        guard let db = handle else { return nil }
        if let cached = stmtCache[sql] {
            sqlite3_reset(cached)
            sqlite3_clear_bindings(cached)
            return cached
        }
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return nil }
        stmtCache[sql] = stmt
        return stmt
    }

    private func release() {
        let gen = generation
        closeWorkItem?.cancel()
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.lock.lock()
            defer { self.lock.unlock() }
            if self.generation == gen {
                self.closeWorkItem = nil
                self.closeLocked()
            }
        }
        closeWorkItem = item
        lock.unlock()
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + Self.idleClose, execute: item)
    }

    private func closeLocked() {
        for (_, stmt) in stmtCache { sqlite3_finalize(stmt) }
        stmtCache.removeAll(keepingCapacity: true)
        sqlite3_close(handle)
        handle = nil
        openPath = nil
    }
}
