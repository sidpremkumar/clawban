import SQLite3
import XCTest
@testable import Clawban

final class T3DatabaseTests: XCTestCase {
    private func makeDB(_ path: String, value: String) {
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(path, &db), SQLITE_OK)
        sqlite3_exec(db, "CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('\(value)');", nil, nil, nil)
        sqlite3_close(db)
    }

    private func read(_ path: String) -> String? {
        guard let lease = T3Database.acquire(path) else { return nil }
        defer { lease.release() }
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(lease.db, "SELECT v FROM t", -1, &stmt, nil) == SQLITE_OK else { return nil }
        defer { sqlite3_finalize(stmt) }
        guard sqlite3_step(stmt) == SQLITE_ROW else { return nil }
        return sqlite3_column_text(stmt, 0).map { String(cString: $0) }
    }

    func testReusesTheConnectionAndReopensWhenTheFileIsReplaced() throws {
        let path = NSTemporaryDirectory() + "t3db-\(UUID().uuidString).sqlite"
        defer { try? FileManager.default.removeItem(atPath: path) }
        XCTAssertNil(read(path), "missing database reads nil")
        makeDB(path, value: "one")
        let before = T3Database.shared.opens
        XCTAssertEqual(read(path), "one")
        XCTAssertEqual(read(path), "one")
        XCTAssertEqual(T3Database.shared.opens, before + 1, "second read reuses the open connection")

        try FileManager.default.removeItem(atPath: path)
        makeDB(path, value: "two")
        XCTAssertEqual(read(path), "two", "a replaced file is reopened")
        XCTAssertEqual(T3Database.shared.opens, before + 2)
    }

    func testParallelReadsAreSerialized() async {
        let path = NSTemporaryDirectory() + "t3db-\(UUID().uuidString).sqlite"
        defer { try? FileManager.default.removeItem(atPath: path) }
        makeDB(path, value: "x")
        let results = await withTaskGroup(of: String?.self) { group in
            for _ in 0..<20 { group.addTask { self.read(path) } }
            return await group.reduce(into: [String?]()) { $0.append($1) }
        }
        XCTAssertEqual(results.compactMap { $0 }.count, 20)
    }
}
