import XCTest
@testable import Clawban

final class PerfLogFileTests: XCTestCase {
    func testLineHasOnlyLabelsAndNumbers() {
        let line = PerfLogFile.line(at: Date(timeIntervalSince1970: 0), event: "switch",
                                    fields: [("cpu_ms", 123.456), ("idle_ms", 150), ("frame_ms", -1)], cards: 42)
        XCTAssertEqual(line, "1970-01-01T00:00:00.000Z switch cpu_ms=123.5 idle_ms=150.0 frame_ms=-1.0 cards=42")
        let drag = PerfLogFile.line(at: Date(timeIntervalSince1970: 0), event: "panel.drag",
                                    fields: [("fps", 59.94)], cards: nil)
        XCTAssertEqual(drag, "1970-01-01T00:00:00.000Z panel.drag fps=59.9")
    }

    func testCreatesDirectoryAndKeepsUnderLimit() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("perf-log-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("Logs/perf.log")
        let file = PerfLogFile(url: url, maxBytes: 1_000)
        for i in 0..<200 { file.append("line \(i) " + String(repeating: "x", count: 20)) }

        let text = try String(contentsOf: url, encoding: .utf8)
        XCTAssertLessThanOrEqual(text.utf8.count, 1_000)
        XCTAssertTrue(text.hasSuffix("line 199 " + String(repeating: "x", count: 20) + "\n"))
        // Trimmed at a line start: every line is whole.
        for line in text.split(separator: "\n") { XCTAssertTrue(line.hasPrefix("line "), String(line)) }
    }
}
