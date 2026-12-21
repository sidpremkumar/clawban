import AppKit
import XCTest
@testable import Clawban

/// What the chat reads from a video file before it's played: its still, shape and length.
@MainActor
final class ChatVideoInfoTests: XCTestCase {
    private var repoRoot: URL {
        URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    }

    func testReadsPosterShapeAndLengthOfARealVideo() async throws {
        let url = repoRoot.appendingPathComponent("docs/getting-started.mp4")
        try XCTSkipUnless(FileManager.default.fileExists(atPath: url.path), "docs/getting-started.mp4 isn't here")

        let loaded = await ChatVideoInfoCache.shared.info(for: url)
        let info = try XCTUnwrap(loaded)
        XCTAssertTrue(info.playable)
        XCTAssertNotNil(info.poster)
        XCTAssertGreaterThan(info.aspect, 0.5)
        XCTAssertGreaterThan(info.duration ?? 0, 1)
        XCTAssertGreaterThan(info.fileSize ?? 0, 0)
    }

    func testAMissingFileHasNoInfo() async {
        let info = await ChatVideoInfoCache.shared.info(for: URL(fileURLWithPath: "/tmp/definitely-not-here-\(UUID().uuidString).mp4"))
        XCTAssertNil(info)
    }

    func testAFileThatIsNotAVideoIsNotPlayable() async throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("not-a-video-\(UUID().uuidString).mp4")
        try Data("not really a video".utf8).write(to: url)
        defer { try? FileManager.default.removeItem(at: url) }
        let loaded = await ChatVideoInfoCache.shared.info(for: url)
        let info = try XCTUnwrap(loaded)
        XCTAssertFalse(info.playable)
        XCTAssertNil(info.poster)
    }
}
