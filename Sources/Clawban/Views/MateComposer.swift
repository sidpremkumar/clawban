import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// The captain chat's text field: an NSTextView so Return sends, Shift+Return adds a line, Cmd+Shift+Return steers,
/// IME composition is left alone, and pasted or dropped files become attachments.
struct ComposerTextView: NSViewRepresentable {
    @Binding var text: String
    @Binding var height: CGFloat
    var focusRequest: Int
    var onSubmit: () -> Void
    /// Called on ⌘⇧Return when set (steers the active chat turn instead of queueing).
    var onSteer: (() -> Void)? = nil
    var onImages: ([ComposerImage]) -> Void
    var onFocusChange: (Bool) -> Void
    var fontSize: CGFloat = 12.5
    var maximumHeight: CGFloat = ComposerTextView.maxHeight
    /// Called with the text and the cursor (UTF-16 offset) whenever either changes.
    var onCursorChange: ((String, Int) -> Void)? = nil
    /// Arrow keys, Return, Tab and Escape go here first; return true to swallow the key (e.g. for a popup list).
    var onKey: ((ComposerKey) -> Bool)? = nil
    /// Put the cursor here when the request's id changes (after setting `text`).
    var cursorRequest: CursorRequest? = nil
    /// Called when an attachable drag enters or leaves the text view, so an outer drop highlight stays steady.
    var onDragTargeted: ((Bool) -> Void)? = nil

    static let minHeight: CGFloat = 20
    static let maxHeight: CGFloat = 140

    enum ComposerKey { case up, down, submit, tab, escape }

    struct CursorRequest: Equatable {
        var id = UUID()
        var location: Int
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.drawsBackground = false
        // Turned on only once the text is taller than the field (`recalcHeight`).
        scroll.hasVerticalScroller = false
        scroll.autohidesScrollers = true
        scroll.borderType = .noBorder

        let tv = ComposerNSTextView()
        tv.delegate = context.coordinator
        tv.coordinator = context.coordinator
        tv.isRichText = false
        tv.importsGraphics = false
        tv.allowsUndo = true
        tv.drawsBackground = false
        let size = fontSize * context.environment.uiTextScale
        context.coordinator.lastFontSize = size
        tv.font = .systemFont(ofSize: size)
        let textNSColor = Theme.palette.textColor.nsColor
        let accentNSColor = Theme.palette.accentColor.nsColor
        tv.textColor = textNSColor
        tv.insertionPointColor = accentNSColor
        tv.textContainerInset = NSSize(width: 0, height: 1)
        tv.textContainer?.lineFragmentPadding = 4
        tv.isAutomaticQuoteSubstitutionEnabled = false
        tv.isAutomaticDashSubstitutionEnabled = false
        tv.isVerticallyResizable = true
        tv.isHorizontallyResizable = false
        tv.autoresizingMask = [.width]
        tv.textContainer?.widthTracksTextView = true
        tv.registerForDraggedTypes([.fileURL, .png, .tiff])
        tv.pillFont = .systemFont(ofSize: size)
        tv.textStorage?.setAttributedString(ComposerPills.attributed(from: text, font: tv.pillFont, color: textNSColor, accent: accentNSColor))
        tv.setCachedMarkdown(text)
        tv.restyle()
        context.coordinator.lastThemeRevision = Theme.revision
        scroll.documentView = tv
        DispatchQueue.main.async {
            tv.window?.makeFirstResponder(tv)
            context.coordinator.recalcHeight(tv)
        }
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        context.coordinator.parent = self
        guard let tv = scroll.documentView as? ComposerNSTextView else { return }
        let rev = Theme.revision
        let themeChanged = context.coordinator.lastThemeRevision != rev
        let textNSColor = Theme.palette.textColor.nsColor
        let accentNSColor = Theme.palette.accentColor.nsColor
        if themeChanged {
            context.coordinator.lastThemeRevision = rev
            tv.textColor = textNSColor
            tv.insertionPointColor = accentNSColor
        }
        // ⌘+ / ⌘− changed the text size.
        let size = fontSize * context.environment.uiTextScale
        let sizeChanged = context.coordinator.lastFontSize != size
        if sizeChanged {
            context.coordinator.lastFontSize = size
            tv.font = .systemFont(ofSize: size)
            tv.pillFont = .systemFont(ofSize: size)
        }
        let restyled = themeChanged || sizeChanged
        if !tv.hasMarkedText(), (tv.markdown != text || restyled) {
            let selection = tv.selectedRange()
            tv.textStorage?.setAttributedString(ComposerPills.attributed(from: text, font: tv.pillFont, color: textNSColor, accent: accentNSColor))
            tv.setCachedMarkdown(text)
            tv.typingAttributes = ComposerPills.baseAttributes(font: tv.pillFont, color: textNSColor)
            tv.restyle()
            if restyled, selection.location <= (tv.textStorage?.length ?? 0) {
                tv.setSelectedRange(selection)
            }
            context.coordinator.recalcHeight(tv)
        }
        if let req = cursorRequest, context.coordinator.lastCursorRequest != req.id {
            context.coordinator.lastCursorRequest = req.id
            let loc = ComposerPills.viewOffset(in: tv.attributedString(), plain: max(req.location, 0))
            tv.setSelectedRange(NSRange(location: loc, length: 0))
        }
        if context.coordinator.lastFocusRequest != focusRequest {
            context.coordinator.lastFocusRequest = focusRequest
            DispatchQueue.main.async { tv.window?.makeFirstResponder(tv) }
        }
    }

    @MainActor
    final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: ComposerTextView
        var lastFocusRequest = 0
        var lastCursorRequest: UUID?
        var lastThemeRevision = -1
        var lastFontSize: CGFloat = 0

        init(_ parent: ComposerTextView) {
            self.parent = parent
            lastFocusRequest = parent.focusRequest
        }

        func textDidChange(_ note: Notification) {
            guard let tv = note.object as? NSTextView else { return }
            resetTypingAttributes(tv)
            let composerTV = tv as? ComposerNSTextView
            composerTV?.invalidateMarkdownCache()
            composerTV?.restyle()
            let md = composerTV?.markdown ?? tv.string
            parent.text = md
            recalcHeight(tv)
            reportCursor(tv, markdown: md)
        }

        func textViewDidChangeSelection(_ note: Notification) {
            guard let tv = note.object as? NSTextView, !tv.hasMarkedText() else { return }
            resetTypingAttributes(tv)
            reportCursor(tv)
        }

        /// Text typed next to a pill must not inherit the attachment.
        private func resetTypingAttributes(_ tv: NSTextView) {
            guard let c = tv as? ComposerNSTextView else { return }
            tv.typingAttributes = ComposerPills.baseAttributes(font: c.pillFont, color: Theme.palette.textColor.nsColor)
        }

        /// The draft is markdown, so the cursor goes out as a markdown offset too.
        private func reportCursor(_ tv: NSTextView, markdown: String? = nil) {
            let md = markdown ?? (tv as? ComposerNSTextView)?.markdown ?? tv.string
            parent.onCursorChange?(md, ComposerPills.plainOffset(in: tv.attributedString(), at: tv.selectedRange().location))
        }

        func textDidBeginEditing(_ notification: Notification) { parent.onFocusChange(true) }
        func textDidEndEditing(_ notification: Notification) { parent.onFocusChange(false) }

        func textView(_ tv: NSTextView, doCommandBy selector: Selector) -> Bool {
            if tv.hasMarkedText() { return false }
            if let onKey = parent.onKey {
                let key: ComposerKey? = switch selector {
                case #selector(NSResponder.moveUp(_:)): .up
                case #selector(NSResponder.moveDown(_:)): .down
                case #selector(NSResponder.insertTab(_:)): .tab
                case #selector(NSResponder.cancelOperation(_:)): .escape
                default: nil
                }
                if let key, onKey(key) { return true }
            }
            guard selector == #selector(NSResponder.insertNewline(_:)) else { return false }
            // An IME candidate being confirmed never reaches here, but be safe.
            let flags = NSApp.currentEvent?.modifierFlags ?? []
            if flags.intersection([.command, .shift, .option, .control]) == [.command, .shift],
               let onSteer = parent.onSteer {
                onSteer()
                return true
            }
            if flags.contains(.shift) || flags.contains(.option) {
                // ``` + Shift+Return opens a code block; on a list line it continues the list.
                if let edit = ComposerMarkdown.smartNewline(in: tv.string, cursor: tv.selectedRange().location),
                   tv.shouldChangeText(in: edit.range, replacementString: edit.replacement) {
                    tv.replaceCharacters(in: edit.range, with: edit.replacement)
                    tv.didChangeText()
                    tv.setSelectedRange(NSRange(location: edit.cursor, length: 0))
                    return true
                }
                tv.insertNewlineIgnoringFieldEditor(nil)
                return true
            }
            if let onKey = parent.onKey, onKey(.submit) { return true }
            parent.onSubmit()
            return true
        }

        func recalcHeight(_ tv: NSTextView) {
            guard let lm = tv.layoutManager, let tc = tv.textContainer else { return }
            lm.ensureLayout(for: tc)
            // Whole points: a field a fraction shorter than its text showed a scroller, which narrowed the text,
            // which rewrapped it, so the scroller came and went as you typed.
            let h = ceil(lm.usedRect(for: tc).height + tv.textContainerInset.height * 2)
            let overflows = h > parent.maximumHeight
            if let scroll = tv.enclosingScrollView, scroll.hasVerticalScroller != overflows {
                scroll.hasVerticalScroller = overflows
            }
            let clamped = min(max(h, ComposerTextView.minHeight), parent.maximumHeight)
            if abs(clamped - parent.height) > 0.5 {
                DispatchQueue.main.async { self.parent.height = clamped }
            }
        }

        func images(from pb: NSPasteboard) -> Bool {
            guard MateAttachments.canRead(pb) else { return false }
            let imgs = MateAttachments.save(from: pb)
            guard !imgs.isEmpty else { return false }
            parent.onImages(imgs)
            return true
        }

        func setDragTargeted(_ targeted: Bool) {
            parent.onDragTargeted?(targeted)
        }

        func handleSteerShortcut() -> Bool {
            guard let onSteer = parent.onSteer else { return false }
            onSteer()
            return true
        }
    }
}

final class ComposerNSTextView: NSTextView {
    weak var coordinator: ComposerTextView.Coordinator?
    var pillFont: NSFont = .systemFont(ofSize: 12.5)

    /// Fonts and colours for bullets, `code` and fenced blocks; the text itself is untouched.
    /// Base colour comes from the theme, never `textColor`: that reads the first character's colour, which is the
    /// accent when the draft starts with a list marker, and everything then turned blue.
    func restyle() {
        guard !hasMarkedText(), let storage = textStorage else { return }
        ComposerMarkdown.style(storage, font: pillFont, color: Theme.palette.textColor.nsColor,
                               accent: Theme.palette.accentColor.nsColor)
        let ranges = ComposerMarkdown.codeBlockRanges(in: storage)
        cachedCodeBlockRanges = ranges
        // A code block's box spans lines the edit didn't touch.
        if !ranges.isEmpty || hadCodeBlocks { needsDisplay = true }
        hadCodeBlocks = !ranges.isEmpty
    }
    private var hadCodeBlocks = false
    private var cachedCodeBlockRanges: [NSRange] = []
    private var cachedMarkdown: String?

    func invalidateMarkdownCache() { cachedMarkdown = nil }
    func setCachedMarkdown(_ value: String) { cachedMarkdown = value }

    /// The box behind a code block: darker than the field in dark themes, a light grey wash in light ones.
    private var codeBlockFill: NSColor {
        let text = (textColor ?? .white).usingColorSpace(.deviceRGB)
        let darkTheme = (text?.brightnessComponent ?? 1) > 0.5
        return darkTheme ? NSColor.black.withAlphaComponent(0.42) : NSColor.black.withAlphaComponent(0.06)
    }

    /// One rounded box per fenced block, drawn under the text.
    override func draw(_ dirtyRect: NSRect) {
        if !cachedCodeBlockRanges.isEmpty, let lm = layoutManager, let tc = textContainer {
            let origin = textContainerOrigin
            let padding = tc.lineFragmentPadding
            let fill = codeBlockFill
            for chars in cachedCodeBlockRanges {
                let glyphs = lm.glyphRange(forCharacterRange: chars, actualCharacterRange: nil)
                var box = NSRect.null
                lm.enumerateLineFragments(forGlyphRange: glyphs) { rect, used, _, _, _ in
                    // The line's own height, without the spacing above the opening fence or below the closing one.
                    box = box.union(NSRect(x: rect.minX, y: used.minY, width: rect.width, height: used.height))
                }
                guard !box.isNull else { continue }
                box = box.offsetBy(dx: origin.x, dy: origin.y)
                box.origin.x += padding
                box.size.width -= padding * 2
                box = box.insetBy(dx: 0, dy: -4)
                guard box.intersects(dirtyRect) else { continue }
                fill.setFill()
                NSBezierPath(roundedRect: box, xRadius: DS.Radius.md, yRadius: DS.Radius.md).fill()
            }
        }
        super.draw(dirtyRect)
    }

    /// What the draft is: the text with each pill written back as its markdown link.
    var markdown: String {
        if let cachedMarkdown { return cachedMarkdown }
        let computed = ComposerPills.markdown(from: attributedString())
        cachedMarkdown = computed
        return computed
    }

    /// Copy and cut carry the markdown, not an attachment.
    override func writeSelection(to pboard: NSPasteboard, types: [NSPasteboard.PasteboardType]) -> Bool {
        let sel = selectedRange()
        guard sel.length > 0 else { return false }
        pboard.clearContents()
        return pboard.setString(ComposerPills.markdown(from: attributedString().attributedSubstring(from: sel)), forType: .string)
    }

    override func paste(_ sender: Any?) {
        if let c = coordinator, MainActor.assumeIsolated({ c.images(from: .general) }) { return }
        pasteAsPlainText(sender)
    }

    /// A plain-text NSTextView only reads string types, so with just an image on the clipboard (a screenshot, an
    /// image copied from a browser, a file copied in Finder) Edit ▸ Paste is greyed out and ⌘V does nothing.
    override var readablePasteboardTypes: [NSPasteboard.PasteboardType] {
        super.readablePasteboardTypes + [.png, .tiff, .fileURL]
    }

    /// True for Return or numpad Enter with ⌘⇧ (and no ⌥/⌃), allowing extra hardware flags like `.numericPad`.
    static func isSteerShortcut(_ event: NSEvent) -> Bool {
        guard event.type == .keyDown else { return false }
        guard event.modifierFlags.intersection([.command, .shift, .option, .control]) == [.command, .shift] else {
            return false
        }
        if event.keyCode == 36 || event.keyCode == 76 { return true }
        return event.charactersIgnoringModifiers == "\r" || event.charactersIgnoringModifiers == "\u{03}"
    }

    /// ⌘V with an image on the clipboard attaches it, without waiting on the menu's validation.
    /// ⌘⇧Return steers the active chat turn instead of queueing.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if window?.firstResponder === self, event.type == .keyDown {
            let mods = event.modifierFlags.intersection([.command, .shift, .option, .control])
            if mods == .command,
               event.charactersIgnoringModifiers?.lowercased() == "v",
               let c = coordinator, MateAttachments.canRead(.general),
               MainActor.assumeIsolated({ c.images(from: .general) }) {
                return true
            }
            if !hasMarkedText(),
               Self.isSteerShortcut(event),
               let c = coordinator,
               MainActor.assumeIsolated({ c.handleSteerShortcut() }) {
                return true
            }
        }
        return super.performKeyEquivalent(with: event)
    }

    override func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool {
        if item.action == #selector(NSText.paste(_:)), MateAttachments.canRead(.general) { return true }
        return super.validateUserInterfaceItem(item)
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        if MateAttachments.canRead(sender.draggingPasteboard) {
            if let c = coordinator { MainActor.assumeIsolated { c.setDragTargeted(true) } }
            return .copy
        }
        return super.draggingEntered(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        MateAttachments.canRead(sender.draggingPasteboard) ? .copy : super.draggingUpdated(sender)
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        if let c = coordinator { MainActor.assumeIsolated { c.setDragTargeted(false) } }
        super.draggingExited(sender)
    }

    override func draggingEnded(_ sender: NSDraggingInfo) {
        if let c = coordinator { MainActor.assumeIsolated { c.setDragTargeted(false) } }
        super.draggingEnded(sender)
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        if let c = coordinator { MainActor.assumeIsolated { c.setDragTargeted(false) } }
        if let c = coordinator, MainActor.assumeIsolated({ c.images(from: sender.draggingPasteboard) }) { return true }
        return super.performDragOperation(sender)
    }
}

/// A removable thumbnail in the composer: the picture for an image, the file icon for anything else.
struct ComposerThumbnail: View {
    var image: ComposerImage
    var onRemove: () -> Void
    var onOpen: () -> Void
    @State private var hover = false

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Group {
                if MateAttachments.isImageFile(image.url), let img = Thumbnails.image(for: image.url, maxPixel: 160) {
                    Image(nsImage: img).resizable().scaledToFill()
                } else if MateAttachments.isImageFile(image.url) {
                    Image(systemName: "photo").foregroundStyle(Theme.textFaint)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    // Any other file: its Finder icon, with the name under it.
                    VStack(spacing: 2) {
                        Image(nsImage: NSWorkspace.shared.icon(forFile: image.url.path)).resizable().frame(width: 28, height: 28)
                        Text(MateAttachments.displayName(for: image.url)).dsFont(.micro).lineLimit(1).truncationMode(.middle)
                            .foregroundStyle(Theme.textDim).padding(.horizontal, 3)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .frame(width: 52, height: 52)
            .clipShape(RoundedRectangle(cornerRadius: DS.Radius.md))
            .overlay(RoundedRectangle(cornerRadius: DS.Radius.md).strokeBorder(Theme.hairlineStrong, lineWidth: 1))
            .onTapGesture(perform: onOpen)
            .help(MateAttachments.displayName(for: image.url))
            Button(action: onRemove) {
                Image(systemName: "xmark.circle.fill")
                    .dsFont(.title)
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(.white, Color.black.opacity(0.75))
            }
            .buttonStyle(.plain)
            .offset(x: 5, y: -5)
            .opacity(hover ? 1 : 0.85)
            .help("Remove file")
        }
        .onHover { hover = $0 }
    }
}
