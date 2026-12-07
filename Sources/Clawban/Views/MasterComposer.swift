import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// The master chat's text field: an NSTextView so Return sends, Shift+Return adds a line, IME composition is
/// left alone, and pasted or dropped images become attachments.
struct ComposerTextView: NSViewRepresentable {
    @Binding var text: String
    @Binding var height: CGFloat
    var focusRequest: Int
    var onSubmit: () -> Void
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
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.borderType = .noBorder

        let tv = ComposerNSTextView()
        tv.delegate = context.coordinator
        tv.coordinator = context.coordinator
        tv.isRichText = false
        tv.importsGraphics = false
        tv.allowsUndo = true
        tv.drawsBackground = false
        tv.font = .systemFont(ofSize: fontSize)
        tv.textColor = NSColor(white: 1, alpha: 0.92)
        tv.insertionPointColor = NSColor(white: 1, alpha: 0.92)
        tv.textContainerInset = NSSize(width: 0, height: 1)
        tv.textContainer?.lineFragmentPadding = 4
        tv.isAutomaticQuoteSubstitutionEnabled = false
        tv.isAutomaticDashSubstitutionEnabled = false
        tv.isVerticallyResizable = true
        tv.isHorizontallyResizable = false
        tv.autoresizingMask = [.width]
        tv.textContainer?.widthTracksTextView = true
        tv.registerForDraggedTypes([.fileURL, .png, .tiff])
        tv.string = text
        scroll.documentView = tv
        DispatchQueue.main.async { tv.window?.makeFirstResponder(tv) }
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        context.coordinator.parent = self
        guard let tv = scroll.documentView as? ComposerNSTextView else { return }
        if tv.string != text, !tv.hasMarkedText() {
            tv.string = text
            context.coordinator.recalcHeight(tv)
        }
        if let req = cursorRequest, context.coordinator.lastCursorRequest != req.id {
            context.coordinator.lastCursorRequest = req.id
            let loc = min(max(req.location, 0), (tv.string as NSString).length)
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

        init(_ parent: ComposerTextView) {
            self.parent = parent
            lastFocusRequest = parent.focusRequest
        }

        func textDidChange(_ note: Notification) {
            guard let tv = note.object as? NSTextView else { return }
            parent.text = tv.string
            recalcHeight(tv)
            parent.onCursorChange?(tv.string, tv.selectedRange().location)
        }

        func textViewDidChangeSelection(_ note: Notification) {
            guard let tv = note.object as? NSTextView, !tv.hasMarkedText() else { return }
            parent.onCursorChange?(tv.string, tv.selectedRange().location)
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
            if flags.contains(.shift) || flags.contains(.option) {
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
            let h = lm.usedRect(for: tc).height + tv.textContainerInset.height * 2
            let clamped = min(max(h, ComposerTextView.minHeight), parent.maximumHeight)
            if abs(clamped - parent.height) > 0.5 {
                DispatchQueue.main.async { self.parent.height = clamped }
            }
        }

        func images(from pb: NSPasteboard) -> Bool {
            guard MasterAttachments.canRead(pb) else { return false }
            let imgs = MasterAttachments.save(from: pb)
            guard !imgs.isEmpty else { return false }
            parent.onImages(imgs)
            return true
        }
    }
}

final class ComposerNSTextView: NSTextView {
    weak var coordinator: ComposerTextView.Coordinator?

    override func paste(_ sender: Any?) {
        if let c = coordinator, MainActor.assumeIsolated({ c.images(from: .general) }) { return }
        pasteAsPlainText(sender)
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        MasterAttachments.canRead(sender.draggingPasteboard) ? .copy : super.draggingEntered(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        MasterAttachments.canRead(sender.draggingPasteboard) ? .copy : super.draggingUpdated(sender)
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        if let c = coordinator, MainActor.assumeIsolated({ c.images(from: sender.draggingPasteboard) }) { return true }
        return super.performDragOperation(sender)
    }
}

/// A removable thumbnail in the composer.
struct ComposerThumbnail: View {
    var image: ComposerImage
    var onRemove: () -> Void
    var onOpen: () -> Void
    @State private var hover = false

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Group {
                if let img = Thumbnails.image(for: image.url, maxPixel: 160) {
                    Image(nsImage: img).resizable().scaledToFill()
                } else {
                    Image(systemName: "photo").foregroundStyle(Theme.textFaint)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .frame(width: 52, height: 52)
            .clipShape(RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Theme.hairlineStrong, lineWidth: 0.75))
            .onTapGesture(perform: onOpen)
            Button(action: onRemove) {
                Image(systemName: "xmark.circle.fill")
                    .font(.system(size: 14))
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(.white, Color.black.opacity(0.75))
            }
            .buttonStyle(.plain)
            .offset(x: 5, y: -5)
            .opacity(hover ? 1 : 0.85)
            .help("Remove image")
        }
        .onHover { hover = $0 }
    }
}
