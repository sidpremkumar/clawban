import AppKit
import SwiftUI
import XCTest
@testable import Clawban

/// Block-level markdown in captain chat messages.
final class MarkdownRichTests: XCTestCase {
    func testPlainTextIsOneParagraph() {
        XCTAssertEqual(RichMarkdown.parse("Hello there, **all** good."), [.paragraph("Hello there, **all** good.")])
        XCTAssertEqual(RichMarkdown.parse("line one\nline two"), [.paragraph("line one\nline two")])
        XCTAssertEqual(RichMarkdown.parse(""), [])
    }

    func testParagraphsSplitOnBlankLines() {
        XCTAssertEqual(RichMarkdown.parse("a\n\n\nb"), [.paragraph("a"), .paragraph("b")])
    }

    func testHeadings() {
        XCTAssertEqual(RichMarkdown.parse("# One\n## Two ##\n### Three\n#### Four\nbody\n#hashtag"), [
            .heading(level: 1, text: "One"),
            .heading(level: 2, text: "Two"),
            .heading(level: 3, text: "Three"),
            .heading(level: 4, text: "Four"),
            .paragraph("body\n#hashtag"),
        ])
    }

    func testNestedBullets() {
        let text = """
        - top
          - child
            - grandchild
          * child two
        + back to top
        """
        XCTAssertEqual(RichMarkdown.parse(text), [.list([
            RichListItem(level: 0, marker: .bullet, text: "top"),
            RichListItem(level: 1, marker: .bullet, text: "child"),
            RichListItem(level: 2, marker: .bullet, text: "grandchild"),
            RichListItem(level: 1, marker: .bullet, text: "child two"),
            RichListItem(level: 0, marker: .bullet, text: "back to top"),
        ])])
    }

    func testTabIndentNests() {
        XCTAssertEqual(RichMarkdown.parse("- a\n\t- b"), [.list([
            RichListItem(level: 0, marker: .bullet, text: "a"),
            RichListItem(level: 1, marker: .bullet, text: "b"),
        ])])
    }

    func testNumberedList() {
        XCTAssertEqual(RichMarkdown.parse("1. one\n2) two\n10. ten"), [.list([
            RichListItem(level: 0, marker: .number(1), text: "one"),
            RichListItem(level: 0, marker: .number(2), text: "two"),
            RichListItem(level: 0, marker: .number(10), text: "ten"),
        ])])
    }

    func testContinuationLinesFoldIntoItem() {
        let text = """
        - first item
        wraps here
        - second
          indented more

          after a blank, indented

        not indented ends the list
        """
        XCTAssertEqual(RichMarkdown.parse(text), [
            .list([
                RichListItem(level: 0, marker: .bullet, text: "first item\nwraps here"),
                RichListItem(level: 0, marker: .bullet, text: "second\nindented more\n\nafter a blank, indented"),
            ]),
            .paragraph("not indented ends the list"),
        ])
    }

    func testBlankLineBetweenItemsKeepsOneList() {
        XCTAssertEqual(RichMarkdown.parse("- a\n\n- b"), [.list([
            RichListItem(level: 0, marker: .bullet, text: "a"),
            RichListItem(level: 0, marker: .bullet, text: "b"),
        ])])
    }

    func testFencedCode() {
        let text = """
        Run this:
        ```swift
        let x = 1
          if x > 0 { print("- not a list") }

        # not a heading
        ```
        done
        """
        XCTAssertEqual(RichMarkdown.parse(text), [
            .paragraph("Run this:"),
            .code(language: "swift", code: "let x = 1\n  if x > 0 { print(\"- not a list\") }\n\n# not a heading"),
            .paragraph("done"),
        ])
    }

    func testUnclosedFenceIsStillCode() {
        XCTAssertEqual(RichMarkdown.parse("Here:\n```\nmake test\n| a | b |"),
                       [.paragraph("Here:"), .code(language: nil, code: "make test\n| a | b |")])
        XCTAssertEqual(RichMarkdown.parse("```"), [.code(language: nil, code: "")])
    }

    func testQuote() {
        XCTAssertEqual(RichMarkdown.parse("> quoted **text**\n>second line\nafter"),
                       [.quote("quoted **text**\nsecond line"), .paragraph("after")])
    }

    func testRules() {
        XCTAssertEqual(RichMarkdown.parse("above\n\n---\nbelow\n***\n* * *"),
                       [.paragraph("above"), .rule, .paragraph("below"), .rule, .rule])
    }

    func testBoldLineIsNotAList() {
        XCTAssertEqual(RichMarkdown.parse("**Bold:**\n*it*"), [.paragraph("**Bold:**\n*it*")])
    }

    func testRealisticMessage() {
        let text = """
        The proposal is in the agent's thread.

        **Two things need attention now:**
        - The lab is up and idle. Do you want it torn down?
        - The findings expire on 2026-12-21.

        The proposed cycle
        1. Read a findings register.
        2. Run on the VM, one area at a time:
           - re-check every open finding;
           - review code changed since the last run;
        3. Results: one file.
        """
        XCTAssertEqual(RichMarkdown.parse(text), [
            .paragraph("The proposal is in the agent's thread."),
            .paragraph("**Two things need attention now:**"),
            .list([
                RichListItem(level: 0, marker: .bullet, text: "The lab is up and idle. Do you want it torn down?"),
                RichListItem(level: 0, marker: .bullet, text: "The findings expire on 2026-12-21."),
            ]),
            .paragraph("The proposed cycle"),
            .list([
                RichListItem(level: 0, marker: .number(1), text: "Read a findings register."),
                RichListItem(level: 0, marker: .number(2), text: "Run on the VM, one area at a time:"),
                RichListItem(level: 1, marker: .bullet, text: "re-check every open finding;"),
                RichListItem(level: 1, marker: .bullet, text: "review code changed since the last run;"),
                RichListItem(level: 0, marker: .number(3), text: "Results: one file."),
            ]),
        ])
    }

    func testStreamingPrefixesNeverCrash() {
        let text = "# T\n- a\n  1) b\n```py\nx = 1\n```\n> q\n---\n**x**\n![Shot](/tmp/a.png)\n<img src=\"/tmp/b.png\" alt=\"B\">"
        for n in 0...text.count {
            _ = RichMarkdown.parse(String(text.prefix(n)))
        }
    }

    func testStandaloneAndAdjacentLocalImages() {
        let text = """
        **1. Shipping Yard**:

        ![Shipping Yard](/tmp/yard-shots/yard.png)

        Caption line
        ![Board toolbar](/tmp/yard-shots/board-toolbar.png)
        After line
        """
        XCTAssertEqual(RichMarkdown.parse(text), [
            .paragraph("**1. Shipping Yard**:"),
            .image(RichImage(alt: "Shipping Yard", source: .local(URL(fileURLWithPath: "/tmp/yard-shots/yard.png")))),
            .paragraph("Caption line"),
            .image(RichImage(alt: "Board toolbar", source: .local(URL(fileURLWithPath: "/tmp/yard-shots/board-toolbar.png")))),
            .paragraph("After line"),
        ])
    }

    func testLocalPathVariantsSpacesParensQuotesAndFileURL() {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        let samples: [(String, String, String)] = [
            ("![Shot](file:///tmp/my%20shot.png)", "Shot", "/tmp/my shot.png"),
            ("![Home](~/Desktop/shot.webp)", "Home", "\(home)/Desktop/shot.webp"),
            ("![Angle](</tmp/with spaces/shot.png> \"Caption\")", "Angle", "/tmp/with spaces/shot.png"),
            ("![Parens](/tmp/Tanner's Shots/Screenshot (1).png)", "Parens", "/tmp/Tanner's Shots/Screenshot (1).png"),
            ("![Encoded](/tmp/my%20folder/pic.jpeg)", "Encoded", "/tmp/my folder/pic.jpeg"),
            ("![Titled](/tmp/a.png 'My title')", "Titled", "/tmp/a.png"),
            ("![SVG](/tmp/diagram.svg)", "SVG", "/tmp/diagram.svg"),
        ]
        for (md, alt, expectedPath) in samples {
            XCTAssertEqual(
                RichMarkdown.parse(md),
                [.image(RichImage(alt: alt, source: .local(URL(fileURLWithPath: expectedPath))))],
                md
            )
        }
    }

    func testRemoteLinkedAndHTMLImages() {
        let url1 = URL(string: "https://github.com/user-attachments/assets/abc-123")!
        let url2 = URL(string: "https://github.com/org/repo/blob/clawban-assets/pr-1/shot.png?raw=true")!
        let md = """
        [![Badge](\(url1.absoluteString))](https://github.com/org/repo)

        <img width="400" alt="Before &amp; After" src="\(url2.absoluteString)">

        <img src="/tmp/local.png" alt="Local">
        """
        XCTAssertEqual(RichMarkdown.parse(md), [
            .image(RichImage(alt: "Badge", source: .remote(url1))),
            .image(RichImage(alt: "Before & After", source: .remote(url2))),
            .image(RichImage(alt: "Local", source: .local(URL(fileURLWithPath: "/tmp/local.png")))),
        ])
    }

    func testMultipleImagesOnOneLineAndInlineWithText() {
        let md = "Before ![a](/tmp/a.png) middle ![b](/tmp/b.png) after"
        XCTAssertEqual(RichMarkdown.parse(md), [
            .paragraph("Before"),
            .image(RichImage(alt: "a", source: .local(URL(fileURLWithPath: "/tmp/a.png")))),
            .paragraph("middle"),
            .image(RichImage(alt: "b", source: .local(URL(fileURLWithPath: "/tmp/b.png")))),
            .paragraph("after"),
        ])
    }

    func testNonImagesCodeSpansAndFencesStayText() {
        let nonImages = [
            "![Audio](/tmp/voice.mp3)",
            "![Doc](/tmp/spec.pdf)",
            "![NoExt](/tmp/somefile)",
            "[Audio](/tmp/voice.mp3) and [Page](https://example.com/watch)",
            "Inline code `![Clip](/tmp/demo.mp4)` and `[Clip](/tmp/demo.mp4)` stay literal.",
            "Inline `<video src=\"/tmp/demo.mp4\">` stays literal.",
            "![Relative clip](./demo.mp4)",
            "![Relative](./shot.png)",
            "![Placeholder](...)",
            "![Context](t3-context://v1/image/abc)",
            "Inline code `![Shot](/tmp/a.png)` and ``![Shot](/tmp/b.png)`` stays literal.",
            #"Escaped \![Shot](/tmp/a.png) stays literal."#,
            "Inline `<img src=\"/tmp/a.png\">` stays literal.",
        ]
        for s in nonImages {
            XCTAssertEqual(RichMarkdown.parse(s), [.paragraph(s)], s)
        }

        let fenced = "```md\n![Shot](/tmp/a.png)\n```"
        XCTAssertEqual(RichMarkdown.parse(fenced), [.code(language: "md", code: "![Shot](/tmp/a.png)")])
    }

    // MARK: Videos

    func testVideoImageSyntaxBecomesAPlayer() {
        let remote = URL(string: "https://example.com/demo.mp4")!
        XCTAssertEqual(RichMarkdown.parse("![Explainer](/Users/me/video.mp4)"), [
            .video(RichVideo(alt: "Explainer", source: .local(URL(fileURLWithPath: "/Users/me/video.mp4")))),
        ])
        XCTAssertEqual(RichMarkdown.parse("![Clip](file:///tmp/demo.MOV)"), [
            .video(RichVideo(alt: "Clip", source: .local(URL(fileURLWithPath: "/tmp/demo.MOV")))),
        ])
        XCTAssertEqual(RichMarkdown.parse("![RemoteVideo](https://example.com/demo.mp4)"), [
            .video(RichVideo(alt: "RemoteVideo", source: .remote(remote))),
        ])
        XCTAssertEqual(RichMarkdown.parse("Before ![a](/tmp/a.png) and ![b](/tmp/b.m4v) after"), [
            .paragraph("Before"),
            .image(RichImage(alt: "a", source: .local(URL(fileURLWithPath: "/tmp/a.png")))),
            .paragraph("and"),
            .video(RichVideo(alt: "b", source: .local(URL(fileURLWithPath: "/tmp/b.m4v")))),
            .paragraph("after"),
        ])
    }

    func testLinkToAVideoKeepsItsTextAndAddsAPlayerAfterIt() {
        let md = "▶ Watch: [captain-patch.mp4](/tmp/clips/captain-patch.mp4), 69 MB."
        XCTAssertEqual(RichMarkdown.parse(md), [
            .paragraph(md),
            .video(RichVideo(alt: "captain-patch.mp4", source: .local(URL(fileURLWithPath: "/tmp/clips/captain-patch.mp4")))),
        ])
        // The same video linked twice is one player; a link to a web page with no video file is just a link.
        let twice = "[one](/tmp/a.mp4) then [two](/tmp/a.mp4) and [docs](https://example.com/docs)"
        XCTAssertEqual(RichMarkdown.parse(twice), [
            .paragraph(twice),
            .video(RichVideo(alt: "one", source: .local(URL(fileURLWithPath: "/tmp/a.mp4")))),
        ])
        XCTAssertEqual(RichMarkdown.parse("[demo](https://example.com/media/demo.webm?x=1)"), [
            .paragraph("[demo](https://example.com/media/demo.webm?x=1)"),
            .video(RichVideo(alt: "demo", source: .remote(URL(string: "https://example.com/media/demo.webm?x=1")!))),
        ])
    }

    func testListItemsAndHTMLVideoTags() {
        XCTAssertEqual(RichMarkdown.splitMedia(in: #"<video src="/tmp/v.mp4" controls></video>"#), [
            .video(RichVideo(alt: "", source: .local(URL(fileURLWithPath: "/tmp/v.mp4")))),
        ])
        XCTAssertEqual(RichMarkdown.splitMedia(in: #"Cut: <video src="https://example.com/v.mov" title="Cut"/> done"#), [
            .text("Cut:"),
            .video(RichVideo(alt: "Cut", source: .remote(URL(string: "https://example.com/v.mov")!))),
            .text("done"),
        ])
        XCTAssertEqual(RichMarkdown.splitMedia(in: "see [it](~/Movies/it.mp4)"), [
            .text("see [it](~/Movies/it.mp4)"),
            .video(RichVideo(alt: "it", source: .local(URL(fileURLWithPath: (("~/Movies/it.mp4") as NSString).expandingTildeInPath)))),
        ])
    }

    func testVideoFileDetection() {
        XCTAssertNotNil(RichMarkdown.videoSource(from: "/tmp/a.mp4"))
        XCTAssertNotNil(RichMarkdown.videoSource(from: "/tmp/a.mpg"))        // a movie type outside the common list
        XCTAssertNotNil(RichMarkdown.videoSource(from: "</tmp/My Clip.mov> \"title\""))
        XCTAssertNil(RichMarkdown.videoSource(from: "/tmp/a.png"))
        XCTAssertNil(RichMarkdown.videoSource(from: "/tmp/a.mp3"))
        XCTAssertNil(RichMarkdown.videoSource(from: "https://example.com/a.mpg"))   // remote: the common types only
        XCTAssertNil(RichMarkdown.videoSource(from: "relative/a.mp4"))
        XCTAssertNil(RichMarkdown.imageSource(from: "/tmp/a.mp4"))
    }

    func testClockLabel() {
        XCTAssertEqual(ChatVideoView.clock(42), "0:42")
        XCTAssertEqual(ChatVideoView.clock(102), "1:42")
        XCTAssertEqual(ChatVideoView.clock(3723), "1:02:03")
    }

    func testImagesInTableCellsAndListsSplitCleanly() {
        let pieces = RichMarkdown.splitMedia(in: "![Before](/tmp/before.png)")
        XCTAssertEqual(pieces, [.image(RichImage(alt: "Before", source: .local(URL(fileURLWithPath: "/tmp/before.png"))))])
    }
}

@MainActor
final class ChatMarkdownImageTests: XCTestCase {
    private var dir: URL!
    private var window: NSWindow!

    override func setUpWithError() throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("chat-img-\(UUID())")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    }

    override func tearDown() {
        window?.orderOut(nil)
        window?.contentView = nil
        window = nil
        try? FileManager.default.removeItem(at: dir)
        super.tearDown()
    }

    private func writePNG(to url: URL, width: Int, height: Int, color: NSColor) throws {
        guard let rep = NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: width,
            pixelsHigh: height,
            bitsPerSample: 8,
            samplesPerPixel: 4,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: .deviceRGB,
            bytesPerRow: 0,
            bitsPerPixel: 0
        ) else { throw XCTSkip("couldn't create bitmap rep") }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        color.setFill()
        NSBezierPath.fill(NSRect(x: 0, y: 0, width: width, height: height))
        NSGraphicsContext.restoreGraphicsState()
        guard let png = rep.representation(using: .png, properties: [:]) else {
            throw XCTSkip("couldn't encode png")
        }
        try png.write(to: url)
    }

    func testLocalImageCacheDecodesPNGSVGAndRefreshesOnModification() async throws {
        let pngURL = dir.appendingPathComponent("shot.png")
        try writePNG(to: pngURL, width: 64, height: 32, color: .systemBlue)

        let first = await ChatLocalImageCache.shared.load(pngURL, maxPixel: 512)
        XCTAssertNotNil(first)
        XCTAssertEqual(first?.size.width, 64)
        XCTAssertEqual(first?.size.height, 32)
        XCTAssertNotNil(ChatLocalImageCache.shared.cached(pngURL, maxPixel: 512))

        // Overwrite with a different size and bump mtime: cache reloads the new image.
        try writePNG(to: pngURL, width: 120, height: 40, color: .systemRed)
        try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(5)], ofItemAtPath: pngURL.path)
        let updated = await ChatLocalImageCache.shared.load(pngURL, maxPixel: 512)
        XCTAssertEqual(updated?.size.width, 120)
        XCTAssertEqual(updated?.size.height, 40)

        // SVG fallback (ImageIO returns nil for thumbnail, NSImage decodes it).
        let svgURL = dir.appendingPathComponent("icon.svg")
        try #"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20"><rect width="30" height="20" fill="green"/></svg>"#
            .write(to: svgURL, atomically: true, encoding: .utf8)
        let svg = await ChatLocalImageCache.shared.load(svgURL, maxPixel: 512)
        XCTAssertNotNil(svg)

        // Missing file returns nil.
        let missing = await ChatLocalImageCache.shared.load(dir.appendingPathComponent("missing.png"), maxPixel: 512)
        XCTAssertNil(missing)
    }

    func testMarkdownMessageWithLocalImagesAndTableLaysOutCleanly() throws {
        let aURL = dir.appendingPathComponent("a.png")
        let bURL = dir.appendingPathComponent("b.png")
        try writePNG(to: aURL, width: 160, height: 100, color: .systemTeal)
        try writePNG(to: bURL, width: 160, height: 100, color: .systemOrange)

        let md = """
        Here is the shot:

        ![Shot A](\(aURL.path))

        | Before | After |
        |---|---|
        | ![A](\(aURL.path)) | ![B](\(bURL.path)) |
        """
        let host = NSHostingView(rootView: MarkdownMessageText(text: md).frame(width: 440))
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 480, height: 600),
                          styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        XCTAssertGreaterThan(host.fittingSize.height, 80)
    }
}
