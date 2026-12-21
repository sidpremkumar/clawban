import AppKit
import SwiftUI
import XCTest
@testable import Clawban

@MainActor
final class MateChatComposerTests: XCTestCase {
    private let board = UUID()
    private func card(_ title: String, ident: String? = nil, prs: [PullRequestRef] = [], branch: String? = nil,
                      on b: UUID? = nil) -> Card {
        var c = Card(boardID: b ?? board, columnID: UUID(), title: title,
                     linear: ident.map { CardLinear(issueID: "i-\($0)", identifier: $0, url: "https://linear.app/x") })
        if !prs.isEmpty || branch != nil { c.agent = CardAgent(threadID: "t-\(title)", branch: branch, pullRequests: prs) }
        return c
    }

    func testTokenFindsTheAtWordBeforeTheCursor() {
        XCTAssertEqual(CardMentions.token(in: "look at @PLA-1", cursor: 14)?.query, "PLA-1")
        XCTAssertEqual(CardMentions.token(in: "look at @PLA-1", cursor: 14)?.range, NSRange(location: 8, length: 6))
        XCTAssertEqual(CardMentions.token(in: "@fix the exp", cursor: 12)?.query, "fix the exp", "Titles have spaces")
        XCTAssertNil(CardMentions.token(in: "mail me@example.com", cursor: 19), "An email isn't a mention")
        XCTAssertNil(CardMentions.token(in: "hi @x\nnext line", cursor: 15), "Not across a line break")
        XCTAssertEqual(CardMentions.token(in: "@", cursor: 1)?.query, "")
    }

    func testSearchByIdentifierTitlePRAndBranch() {
        let pr = PullRequestRef(number: 25120, url: "https://github.com/o/r/pull/25120", state: "open")
        let a = card("Fix the export", ident: "PLA-12", prs: [pr], branch: "sid/export-fix")
        let b = card("Planner rewrite", ident: "PLA-99")
        let other = card("Fix login", on: UUID())
        let all = [b, other, a]
        let search = { (q: String) in CardMentions.search(all, query: q, boardID: self.board, details: { _ in nil }).map(\.card.id) }
        XCTAssertEqual(search("pla-12"), [a.id])
        XCTAssertEqual(Set(search("PLA")), [a.id, b.id], "Same board, by identifier")
        XCTAssertEqual(search("fix"), [a.id, other.id], "This board first")
        XCTAssertEqual(search("export fix"), [a.id], "Words in any order")
        XCTAssertEqual(search("#25120"), [a.id])
        XCTAssertEqual(search("25120"), [a.id])
        XCTAssertEqual(search("pull/25120"), [a.id])
        XCTAssertEqual(search("export-fix"), [a.id], "Branch")
        XCTAssertEqual(Set(search("")), [a.id, b.id])
        XCTAssertEqual(search("nothing like it"), [])
    }

    func testEmptyQueryOrdersByColumnAndCarriesTheStatus() {
        let cols = [BoardColumn(name: "Triage", role: .backlog), BoardColumn(name: "To Do", role: .todo),
                    BoardColumn(name: "Done", role: .done)]
        func inCol(_ i: Int, _ t: String) -> Card { var c = card(t); c.columnID = cols[i].id; return c }
        let done = inCol(2, "Shipped"), triage = inCol(0, "Fresh"), todo = inCol(1, "Next")
        let lookup = { (c: Card) in cols.firstIndex { $0.id == c.columnID }.map { ($0, cols[$0]) } }
        let r = CardMentions.search([done, todo, triage], query: "", boardID: board, details: { _ in nil }, column: lookup)
        XCTAssertEqual(r.map(\.card.id), [triage.id, todo.id, done.id])
        XCTAssertEqual(r.map { $0.column?.name }, ["Triage", "To Do", "Done"])
    }

    func testSearchMatchesThePRsTitleFromGitHub() {
        let pr = PullRequestRef(number: 7, url: "u7", state: "open")
        let a = card("Cleanup", prs: [pr])
        let d = PRDetails(url: "u7", number: 7, title: "Speed up the importer", state: "open", isDraft: false,
                          review: .none, checks: .passing)
        let hit = CardMentions.search([a], query: "importer", boardID: board, details: { $0 == "u7" ? d : nil })
        XCTAssertEqual(hit.first?.card.id, a.id)
        XCTAssertEqual(hit.first?.detail, "PR #7 Speed up the importer")
    }

    func testCommandClickedCardGoesAtTheCursorWithSpaces() {
        let c = card("Export", ident: "PLA-3")
        let ref = CardMentions.reference(for: c)
        // Mid-word neighbours get a space on each side; the cursor lands after the trailing space.
        let mid = CardMentions.insert(c, into: "lookat this", at: 4)
        XCTAssertEqual(mid.text, "look \(ref) at this")
        XCTAssertEqual(mid.cursor, ("look \(ref) " as NSString).length)
        // Next to existing spaces, no doubles.
        XCTAssertEqual(CardMentions.insert(c, into: "see  now", at: 4).text, "see \(ref) now")
        // No cursor yet, or a stale one past the end: appended.
        XCTAssertEqual(CardMentions.insert(c, into: "hi", at: nil).text, "hi \(ref) ")
        XCTAssertEqual(CardMentions.insert(c, into: "hi", at: 99).text, "hi \(ref) ")
        XCTAssertEqual(CardMentions.insert(c, into: "", at: 0).text, "\(ref) ")
    }

    func testInsertWritesACardLinkTheMateCanResolve() {
        let c = card("Fix [the] export", ident: "PLA-12")
        XCTAssertEqual(CardMentions.reference(for: c), "[PLA-12 Fix (the) export](clawban://card/\(c.id.uuidString))")
        let result = CardMentions.insert(c, into: "see @pla and more", replacing: NSRange(location: 4, length: 4))
        XCTAssertTrue(result.text.hasPrefix("see [PLA-12 Fix (the) export](clawban://card/"), result.text)
        XCTAssertTrue(result.text.hasSuffix(") and more"), result.text)
        XCTAssertEqual(result.cursor, ("see " + CardMentions.reference(for: c) + " " as NSString).length)
    }

    func testMatePanelIsOpenPerBoard() {
        let store = AppStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("p-\(UUID()).json"))
        let one = store.addBoard(Board(name: "One", columns: Board.personalColumns()))
        let two = store.addBoard(Board(name: "Two", columns: Board.personalColumns()))
        store.selectedBoardID = one.id
        store.matePanelOpen = true
        XCTAssertTrue(store.matePanelOpen)
        store.selectedBoardID = two.id
        XCTAssertFalse(store.matePanelOpen, "Another board's captain stays closed")
        store.selectedBoardID = one.id
        XCTAssertTrue(store.matePanelOpen, "And is still open when you come back")
        store.matePanelOpen = false
        XCTAssertFalse(store.matePanelOpen)
    }

    func testPastedImageDataBecomesAnAttachment() throws {
        let rep = try XCTUnwrap(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 4, pixelsHigh: 4, bitsPerSample: 8,
                                                 samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                                 colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
        let png = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
        for type in [NSPasteboard.PasteboardType.png, .tiff] {
            let pb = NSPasteboard(name: NSPasteboard.Name("clawban-test-\(UUID())"))
            pb.clearContents()
            pb.setData(type == .png ? png : try XCTUnwrap(rep.tiffRepresentation), forType: type)
            XCTAssertTrue(MateAttachments.canRead(pb), "\(type)")
            let saved = MateAttachments.save(from: pb)
            XCTAssertEqual(saved.count, 1, "\(type)")
            saved.forEach(MateAttachments.discard)
        }
    }

    func testDisplayNameStripsCopyPrefixOnly() {
        XCTAssertEqual(MateAttachments.displayName(for: URL(fileURLWithPath: "/tmp/A1B2C3D4-demo.mp4")), "demo.mp4")
        XCTAssertEqual(MateAttachments.displayName(for: URL(fileURLWithPath: "/tmp/image-20261217T101010Z-A1B2C3D4.png")),
                       "image-20261217T101010Z-A1B2C3D4.png")
        XCTAssertEqual(MateAttachments.displayName(for: URL(fileURLWithPath: "/tmp/notes.pdf")), "notes.pdf")
    }

    func testLoadDroppedFilesMediaAndRawImage() async throws {
        let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("clawban-drop-\(UUID())", isDirectory: true)
        try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmp) }

        let rep = try XCTUnwrap(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 4, pixelsHigh: 4, bitsPerSample: 8,
                                                 samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                                 colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
        let png = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
        let pngFile = tmp.appendingPathComponent("shot.png")
        let videoFile = tmp.appendingPathComponent("demo.mp4")
        try png.write(to: pngFile)
        try Data("fake-mp4".utf8).write(to: videoFile)

        let subdir = tmp.appendingPathComponent("folder", isDirectory: true)
        try FileManager.default.createDirectory(at: subdir, withIntermediateDirectories: true)

        var attached: [ComposerImage] = []
        defer { attached.forEach(MateAttachments.discard) }

        let fileProviders = [
            NSItemProvider(object: pngFile as NSURL),
            NSItemProvider(object: videoFile as NSURL),
            NSItemProvider(object: subdir as NSURL),
        ]
        XCTAssertTrue(MateAttachments.loadDropped(fileProviders) { attached.append($0) })

        let rawProvider = NSItemProvider()
        rawProvider.registerDataRepresentation(forTypeIdentifier: "public.png", visibility: .all) { completion in
            completion(png, nil)
            return nil
        }
        XCTAssertTrue(MateAttachments.loadDropped([rawProvider]) { attached.append($0) })

        // Wait up to 2s for async NSItemProvider loads to deliver on MainActor.
        let deadline = Date().addingTimeInterval(2)
        while attached.count < 3, Date() < deadline {
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertEqual(attached.count, 3, "Image file, video file, and raw image attach; directory is skipped")
        let names = Set(attached.map { MateAttachments.displayName(for: $0.url) })
        XCTAssertTrue(names.contains("shot.png"), "\(names)")
        XCTAssertTrue(names.contains("demo.mp4"), "\(names)")
        XCTAssertTrue(attached.allSatisfy { FileManager.default.fileExists(atPath: $0.url.path) })

        // Plain text isn't an attachment drop.
        let textProvider = NSItemProvider(object: "just words" as NSString)
        XCTAssertFalse(MateAttachments.loadDropped([textProvider]) { _ in XCTFail("Should not attach plain text") })
    }

    private func keyEvent(chars: String, keyCode: UInt16, modifiers: NSEvent.ModifierFlags) throws -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown,
            location: .zero,
            modifierFlags: modifiers,
            timestamp: 0,
            windowNumber: 0,
            context: nil,
            characters: chars,
            charactersIgnoringModifiers: chars,
            isARepeat: false,
            keyCode: keyCode
        ))
    }

    func testSteerShortcutMatchesCmdShiftReturnAndKeypadEnterOnly() throws {
        XCTAssertTrue(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "\r", keyCode: 36, modifiers: [.command, .shift])))
        XCTAssertTrue(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "\u{03}", keyCode: 76, modifiers: [.command, .shift, .numericPad])))
        XCTAssertFalse(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "\r", keyCode: 36, modifiers: [])))
        XCTAssertFalse(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "\r", keyCode: 36, modifiers: [.shift])))
        XCTAssertFalse(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "\r", keyCode: 36, modifiers: [.command])))
        XCTAssertFalse(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "\r", keyCode: 36, modifiers: [.command, .shift, .option])))
        XCTAssertFalse(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "\r", keyCode: 36, modifiers: [.command, .shift, .control])))
        XCTAssertFalse(ComposerNSTextView.isSteerShortcut(try keyEvent(chars: "a", keyCode: 0, modifiers: [.command, .shift])))
    }

    func testComposerPerformKeyEquivalentSteersWhenFocused() throws {
        var steers = 0
        var submits = 0
        var text = "pivot to sqlite"
        var height: CGFloat = ComposerTextView.minHeight
        let view = ComposerTextView(
            text: Binding(get: { text }, set: { text = $0 }),
            height: Binding(get: { height }, set: { height = $0 }),
            focusRequest: 0,
            onSubmit: { submits += 1 },
            onSteer: { steers += 1 },
            onImages: { _ in },
            onFocusChange: { _ in }
        )
        let coordinator = view.makeCoordinator()
        let tv = ComposerNSTextView(frame: NSRect(x: 0, y: 0, width: 200, height: 40))
        tv.delegate = coordinator
        tv.coordinator = coordinator

        let window = NSWindow.forTest(NSRect(x: 0, y: 0, width: 300, height: 100))
        window.contentView?.addSubview(tv)
        defer { window.close() }
        XCTAssertTrue(window.makeFirstResponder(tv))

        let event = try keyEvent(chars: "\r", keyCode: 36, modifiers: [.command, .shift])
        XCTAssertTrue(tv.performKeyEquivalent(with: event))
        XCTAssertEqual(steers, 1)
        XCTAssertEqual(submits, 0)

        // Active IME composition is never interrupted.
        tv.setMarkedText("ni", selectedRange: NSRange(location: 2, length: 0), replacementRange: NSRange(location: 0, length: 0))
        XCTAssertFalse(tv.performKeyEquivalent(with: event))
        XCTAssertEqual(steers, 1)
        tv.unmarkText()

        // Without onSteer (e.g. QuickTaskSheet), the shortcut is ignored.
        coordinator.parent.onSteer = nil
        XCTAssertFalse(tv.performKeyEquivalent(with: event))
        XCTAssertEqual(steers, 1)
    }

    func testMateChatSendSteerRoutesToSteerSenderAndHandlesFailure() async {
        final class Log: @unchecked Sendable {
            var events: [String] = []
        }
        let log = Log()
        let chat = MateChat(threadID: "th-steer-1")
        chat.t3Sender = { threadID, msg in log.events.append("queue:\(threadID):\(msg)") }
        chat.t3SteerSender = { threadID, msg in log.events.append("steer:\(threadID):\(msg)") }

        let queuedOK = await chat.send("first", images: [])
        let steeredOK = await chat.send("actually do B", images: [], steer: true)
        XCTAssertTrue(queuedOK)
        XCTAssertTrue(steeredOK)
        XCTAssertEqual(log.events, ["queue:th-steer-1:first", "steer:th-steer-1:actually do B"])
        XCTAssertNil(chat.error)
        XCTAssertEqual(chat.queue.count, 2)
        XCTAssertTrue(chat.queue.allSatisfy(\.delivered))

        chat.t3SteerSender = { _, _ in throw T3Error(message: "T3 isn't running.") }
        let failed = await chat.send("nope", images: [], steer: true)
        XCTAssertFalse(failed)
        XCTAssertEqual(chat.error, "T3 isn't running.")
        XCTAssertEqual(chat.queue.count, 2, "Failed steer is dropped from optimistic queue")
    }
}

@MainActor
final class ComposerPillsTests: XCTestCase {
    private let font = NSFont.systemFont(ofSize: 12.5)
    private let id1 = "A09DB16F-8F55-4C9D-88A1-AA9B7951F35A"
    private let id2 = "B09DB16F-8F55-4C9D-88A1-AA9B7951F35B"

    private func attr(_ s: String) -> NSAttributedString { ComposerPills.attributed(from: s, font: font, color: .white) }

    func testRoundTripWithTextAroundAndTwoMentions() {
        let md = "regarding [PLA-1 One](clawban://card/\(id1)) and [PLA-2 Two](clawban://card/\(id2)) please"
        let a = attr(md)
        XCTAssertEqual(a.length, "regarding ".count + 1 + " and ".count + 1 + " please".count)
        XCTAssertEqual(ComposerPills.markdown(from: a), md)
    }

    func testNonCardLinkStaysText() {
        let md = "see [docs](https://example.com) and [x](clawban://board/\(id1))"
        let a = attr(md)
        XCTAssertEqual(a.length, (md as NSString).length)
        XCTAssertEqual(ComposerPills.markdown(from: a), md)
    }

    func testOffsetsMapBetweenViewAndMarkdown() {
        let link = "[PLA-1 One](clawban://card/\(id1))"
        let md = "a \(link) b"
        let a = attr(md)
        XCTAssertEqual(ComposerPills.plainOffset(in: a, at: 3), 2 + (link as NSString).length)
        XCTAssertEqual(ComposerPills.viewOffset(in: a, plain: 2 + (link as NSString).length), 3)
        XCTAssertEqual(ComposerPills.viewOffset(in: a, plain: (md as NSString).length), a.length)
    }
}
